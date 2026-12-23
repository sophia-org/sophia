// Command scripting watches Sophia and runs one permitted action over its
// 9P2000.L files. It is the Go counterpart of ../sophia_script.py and prints
// the same records.
//
//	scripting watch [-events N]
//	scripting list
//	scripting run [-owner policy|session] NAME
//
// Output is one JSON record per line. Exit status is 0 when the request
// settled, 1 when Sophia refused it, and 2 for a local, transport or uncertain
// failure.
package main

import (
	"bytes"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"net"
	"os"
	"reflect"
	"sort"
	"strconv"
	"strings"
	"time"

	"github.com/hugelgupf/p9/linux"
	"github.com/hugelgupf/p9/p9"
)

const (
	snapshotBytes      = 1024 * 1024
	eventBytes         = 1024 * 1024
	catalogBytes       = 39432
	recordBytes        = 512
	replyTime          = 5 * time.Second
	snapshotTime       = 3 * time.Second
	observeTime        = time.Second
	gapsWithoutAnEvent = 5
	adminAPI           = "v1 api admin read=api,info,commands,status write=ctl\n"
	inspectionAPI      = `sophia_wm_inspection_v1
schema=1
authority=host_read_only
u64=decimal_json_string
snapshot_bytes=1048576
event_records=64
event_bytes=1048576
events=owner_reports_not_physical_completion
gap=ESTALE_resnapshot
`
)

var (
	// errLost means that events are gone. Only a new snapshot can resume the watch.
	errLost     = errors.New("events keep getting lost")
	errReplaced = errors.New("the inspected session was replaced")
)

type object = map[string]any

// refused means that Sophia answered, and the answer was no.
type refused struct{ reason string }

func (r refused) Error() string { return r.reason }

// peer is one connection. It never reconnects: a lost connection may mean that
// access was revoked.
type peer struct {
	conn net.Conn
	root p9.File
}

func connect(variable, permission string) (*peer, error) {
	path := os.Getenv(variable)
	if path == "" {
		return nil, fmt.Errorf("%s is not set; the session must grant %s", variable, permission)
	}
	conn, err := net.DialTimeout("unix", path, replyTime)
	if err != nil {
		return nil, err
	}
	p := &peer{conn: conn}
	p.bound()
	client, err := p9.NewClient(conn)
	if err != nil {
		return nil, err
	}
	p.root, err = client.Attach("")
	return p, err
}

func connectInspection() (*peer, error) {
	inspection, err := connect("SOPHIA_WM_INSPECT_SOCKET", "inspection")
	if err != nil {
		return nil, err
	}
	api, err := inspection.read("api", recordBytes)
	if err == nil && string(api) != inspectionAPI {
		err = errors.New("not a version 1 inspection export")
	}
	return inspection, err
}

func (p *peer) bound() { _ = p.conn.SetDeadline(time.Now().Add(replyTime)) }

func (p *peer) open(name string, mode p9.OpenFlags) (p9.File, error) {
	p.bound()
	_, file, err := p.root.Walk([]string{name})
	if err != nil {
		return nil, err
	}
	if _, _, err = file.Open(mode); err != nil {
		_ = file.Close()
		return nil, err
	}
	return file, nil
}

func (p *peer) read(name string, limit int) ([]byte, error) {
	file, err := p.open(name, p9.ReadOnly)
	if err != nil {
		return nil, err
	}
	defer file.Close()
	var data []byte
	buffer := make([]byte, 32*1024)
	for {
		p.bound()
		n, err := file.ReadAt(buffer, int64(len(data)))
		data = append(data, buffer[:n]...)
		if len(data) > limit {
			return nil, fmt.Errorf("%s exceeds its bound", name)
		}
		if errors.Is(err, io.EOF) || err == nil && n == 0 {
			return data, nil
		}
		if err != nil {
			return nil, err
		}
	}
}

func emit(kind string, fields object) {
	record := object{"type": kind}
	for key, value := range fields {
		record[key] = value
	}
	line, err := json.Marshal(record)
	if err == nil {
		_, err = os.Stdout.Write(append(line, '\n'))
	}
	if err != nil {
		os.Exit(2)
	}
}

func decode(data []byte) (object, error) {
	var value object
	if err := json.Unmarshal(data, &value); err != nil {
		return nil, err
	}
	if value["schema"] != float64(1) {
		return nil, errors.New("unsupported inspection schema")
	}
	return value, nil
}

func number(record object, key string) (uint64, error) {
	text, ok := record[key].(string)
	if !ok {
		return 0, fmt.Errorf("missing %s", key)
	}
	return strconv.ParseUint(text, 10, 64)
}

// freshSnapshot opens a new snapshot. It can be briefly unavailable after a loss.
func freshSnapshot(inspection *peer) (object, error) {
	deadline := time.Now().Add(snapshotTime)
	for {
		data, err := inspection.read("snapshot", snapshotBytes)
		if err == nil {
			return decode(data)
		}
		waiting := errors.Is(err, linux.EAGAIN) || errors.Is(err, linux.ESTALE)
		if !waiting || time.Now().After(deadline) {
			return nil, err
		}
		time.Sleep(10 * time.Millisecond)
	}
}

// follow hands over the events after a snapshot until the callback stops it.
// It returns errLost if some are gone.
func follow(inspection *peer, snapshot object, event func(object) bool) error {
	offset, err := number(snapshot, "event_offset")
	if err != nil {
		return err
	}
	sequence, err := number(snapshot, "sequence")
	if err != nil {
		return err
	}
	events, err := inspection.open("events", p9.ReadOnly)
	if errors.Is(err, linux.ESTALE) {
		return errLost
	}
	if err != nil {
		return err
	}
	defer func() {
		inspection.bound()
		_ = events.Close()
	}()
	var pending []byte
	buffer := make([]byte, 32*1024)
	for {
		// A read at the end waits for the next event.
		_ = inspection.conn.SetDeadline(time.Time{})
		n, err := events.ReadAt(buffer, int64(offset))
		if errors.Is(err, linux.ESTALE) {
			return errLost
		}
		if err != nil {
			return err
		}
		offset += uint64(n)
		pending = append(pending, buffer[:n]...)
		for {
			end := bytes.IndexByte(pending, '\n')
			if end < 0 {
				break
			}
			record, err := decode(pending[:end])
			if err != nil {
				return err
			}
			pending = pending[end+1:]
			if record["generation"] != snapshot["generation"] {
				return errReplaced
			}
			if record["loss_generation"] != snapshot["loss_generation"] {
				return errLost
			}
			sequence++
			if found, err := number(record, "sequence"); err != nil || found != sequence {
				return errors.New("event sequence is not contiguous")
			}
			if !event(record) {
				return nil
			}
		}
		if len(pending) > eventBytes {
			return errors.New("event record exceeds its bound")
		}
	}
}

func watch(inspection *peer, limit int) error {
	seen, gaps := 0, 0
	var generation any
	for {
		snapshot, err := freshSnapshot(inspection)
		if err != nil {
			return err
		}
		if generation != nil && generation != snapshot["generation"] {
			return errReplaced
		}
		generation = snapshot["generation"]
		sequence := snapshot["sequence"]
		emit("snapshot", snapshot)
		if limit == 0 {
			return nil
		}
		err = follow(inspection, snapshot, func(event object) bool {
			sequence = event["sequence"]
			emit("event", event)
			gaps = 0
			seen++
			return seen != limit
		})
		if err == nil {
			return nil
		}
		gaps++
		if !errors.Is(err, errLost) || gaps > gapsWithoutAnEvent {
			return err
		}
		// Lost events cannot be recovered. Say so, then start from a new snapshot.
		emit("gap", object{"last_sequence": sequence})
	}
}

// fields splits one `v1 KIND ...` record into its space-separated fields.
func fields(line []byte, kind string, count int) ([]string, error) {
	text, found := strings.CutPrefix(string(line), "v1 "+kind+" ")
	text, ended := strings.CutSuffix(text, "\n")
	parts := strings.SplitN(text, " ", count)
	if len(line) > recordBytes || !found || !ended || len(parts) != count {
		return nil, fmt.Errorf("malformed %s record", kind)
	}
	return parts, nil
}

func counted(value string) (string, error) {
	length, name, found := strings.Cut(value, ":")
	if !found || length != strconv.Itoa(len(name)) {
		return "", errors.New("malformed counted text")
	}
	return name, nil
}

type command struct{ owner, name string }

type catalog struct {
	connection, generation string
	wait                   time.Duration
	commands               []command
}

// discover reads this connection's identity, deadline and permitted commands.
func discover(control *peer) (*catalog, error) {
	api, err := control.read("api", recordBytes)
	if err != nil {
		return nil, err
	}
	if string(api) != adminAPI {
		return nil, errors.New("not a version 1 admin export")
	}
	data, err := control.read("info", recordBytes)
	if err != nil {
		return nil, err
	}
	info, err := fields(data, "info", 6)
	if err != nil {
		return nil, err
	}
	commandTime, err := strconv.Atoi(info[3])
	if err != nil {
		return nil, err
	}
	frameTime, err := strconv.Atoi(info[4])
	if err != nil {
		return nil, err
	}
	data, err = control.read("commands", catalogBytes)
	if err != nil {
		return nil, err
	}
	lines := bytes.SplitAfter(data, []byte("\n"))
	header, err := fields(lines[0], "catalog", 2)
	if err != nil {
		return nil, err
	}
	result := &catalog{
		connection: info[2],
		generation: header[0],
		wait:       time.Duration(commandTime+frameTime) * time.Millisecond,
	}
	// SplitAfter leaves an empty last element after the final newline.
	for _, line := range lines[1 : len(lines)-1] {
		row, err := fields(line, "command", 2)
		if err != nil {
			return nil, err
		}
		name, err := counted(row[1])
		if err != nil {
			return nil, err
		}
		result.commands = append(result.commands, command{row[0], name})
	}
	if len(lines[len(lines)-1]) != 0 || header[1] != strconv.Itoa(len(result.commands)) {
		return nil, errors.New("incomplete catalog")
	}
	return result, nil
}

// settles reports whether this owner may report this kind of success.
func settles(c command, outcome string) bool {
	if c.owner == "policy" {
		return outcome == "committed"
	}
	return outcome == "completed" || c.name == "reload-profile" && outcome == "unchanged"
}

// invoke submits one request and waits for its outcome. It never submits it again.
func invoke(control *peer, ctl p9.File, c *catalog, request int, chosen command) (string, string, error) {
	line := fmt.Sprintf("v1 invoke %s %d %s %s %d:%s\n",
		c.connection, request, c.generation, chosen.owner, len(chosen.name), chosen.name)
	identity := []string{c.connection, strconv.Itoa(request), c.generation}
	control.bound()
	n, err := ctl.WriteAt([]byte(line), 0)
	var answer linux.Errno
	if errors.As(err, &answer) {
		return "", "", refused{"request not accepted: " + err.Error()}
	}
	if err != nil {
		return "", "", err
	}
	if n != len(line) {
		return "", "", errors.New("short write")
	}
	deadline := time.Now().Add(c.wait)
	for time.Now().Before(deadline) {
		status, err := control.read("status", recordBytes)
		if err != nil {
			return "", "", err
		}
		if bytes.HasPrefix(status, []byte("v1 outcome ")) {
			found, err := fields(status, "outcome", 5)
			if err != nil {
				return "", "", err
			}
			if !reflect.DeepEqual(found[:3], identity) {
				return "", "", errors.New("outcome belongs to another request")
			}
			switch found[3] {
			case "committed", "completed", "unchanged":
				if !settles(chosen, found[3]) {
					return "", "", fmt.Errorf("%s cannot settle a command as %s", chosen.owner, found[3])
				}
			case "rejected", "stale", "denied", "unavailable", "overloaded", "timed-out", "indeterminate":
			default:
				return "", "", errors.New("unknown outcome")
			}
			detail, err := counted(found[4])
			return found[3], detail, err
		}
		found, err := fields(status, "pending", 3)
		if err != nil {
			return "", "", err
		}
		if !reflect.DeepEqual(found, identity) {
			return "", "", errors.New("status belongs to another request")
		}
		time.Sleep(5 * time.Millisecond)
	}
	return "", "", errors.New("no outcome before the deadline")
}

// observe reports what differs now. Nothing here proves that the action caused it.
func observe(inspection *peer, before object) error {
	deadline := time.Now().Add(observeTime)
	for {
		after, err := freshSnapshot(inspection)
		if err != nil {
			return err
		}
		newer := after["sequence"] != before["sequence"]
		if !newer && time.Now().Before(deadline) {
			time.Sleep(10 * time.Millisecond)
			continue
		}
		old, _ := before["snapshot"].(object)
		current, ok := after["snapshot"].(object)
		if !ok {
			return errors.New("malformed snapshot")
		}
		changed := []string{}
		for key, value := range current {
			if !reflect.DeepEqual(value, old[key]) {
				changed = append(changed, key)
			}
		}
		sort.Strings(changed)
		emit("observation", object{
			"newer": newer, "before_sequence": before["sequence"],
			"after_sequence": after["sequence"], "changed": changed,
		})
		return nil
	}
}

func run(inspection, control *peer, name, owner string) (int, error) {
	before, err := freshSnapshot(inspection)
	if err != nil {
		return 2, err
	}
	c, err := discover(control)
	if err != nil {
		return 2, err
	}
	var matches []command
	for _, offered := range c.commands {
		if offered.name == name && (owner == "" || owner == offered.owner) {
			matches = append(matches, offered)
		}
	}
	if len(matches) == 0 {
		return 1, refused{"command is not offered"}
	}
	if len(matches) > 1 {
		return 2, errors.New("both owners offer this name; choose one with -owner")
	}
	ctl, err := control.open("ctl", p9.WriteOnly)
	if err != nil {
		return 2, err
	}
	// From here the request may have run, so any failure leaves it uncertain.
	outcome, detail, err := invoke(control, ctl, c, 1, matches[0])
	if errors.As(err, new(refused)) {
		return 1, err
	}
	if err != nil {
		emit("uncertain", object{"command": name, "reason": err.Error()})
		return 2, nil
	}
	emit("outcome", object{"command": name, "outcome": outcome, "detail": detail})
	switch outcome {
	case "committed", "completed", "unchanged":
	case "rejected", "stale", "denied", "unavailable", "overloaded", "timed-out":
		return 1, nil
	default:
		return 2, nil
	}
	if err := observe(inspection, before); err != nil {
		// The outcome above stands. Only the look afterwards failed.
		emit("observation_unavailable", object{"reason": err.Error()})
	}
	return 0, nil
}

func script(arguments []string) (int, error) {
	usage := errors.New("usage: scripting watch [-events N] | list | run [-owner OWNER] NAME")
	if len(arguments) == 0 {
		return 2, usage
	}
	options := flag.NewFlagSet(arguments[0], flag.ExitOnError)
	events := options.Int("events", -1, "stop after N events")
	owner := options.String("owner", "", "policy or session")
	_ = options.Parse(arguments[1:])
	switch {
	case arguments[0] == "list" && options.NArg() == 0:
		control, err := connect("SOPHIA_CONTROL_SOCKET", "control")
		if err != nil {
			return 2, err
		}
		c, err := discover(control)
		if err != nil {
			return 2, err
		}
		for _, offered := range c.commands {
			emit("command", object{"owner": offered.owner, "name": offered.name})
		}
		return 0, nil
	case arguments[0] == "watch" && options.NArg() == 0:
		inspection, err := connectInspection()
		if err == nil {
			err = watch(inspection, *events)
		}
		if err != nil {
			return 2, err
		}
		return 0, nil
	case arguments[0] == "run" && options.NArg() == 1:
		inspection, err := connectInspection()
		if err != nil {
			return 2, err
		}
		control, err := connect("SOPHIA_CONTROL_SOCKET", "control")
		if err != nil {
			return 2, err
		}
		return run(inspection, control, options.Arg(0), *owner)
	}
	return 2, usage
}

func main() {
	code, err := script(os.Args[1:])
	if err != nil {
		kind := "failed"
		if code == 1 {
			kind = "refused"
		}
		emit(kind, object{"reason": err.Error()})
	}
	os.Exit(code)
}
