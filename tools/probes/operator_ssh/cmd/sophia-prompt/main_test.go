package main

import (
	"bytes"
	"encoding/binary"
	"io"
	"net"
	"os"
	"os/exec"
	"strings"
	"syscall"
	"testing"
	"time"

	"golang.org/x/sys/unix"
	"sophia.local/operator-ssh/internal/relay"
)

const child = "SOPHIA_PROMPT_TEST_CHILD"

// The tests run the real main in a child that owns a private PTY.
func TestMain(m *testing.M) {
	if limit := os.Getenv(child); limit != "" {
		if d, err := time.ParseDuration(limit); err == nil {
			requestLimit, answerLimit = d, d
		}
		main()
		os.Exit(0)
	}
	os.Exit(m.Run())
}

type trial struct {
	t             *testing.T
	master, slave *os.File
	device        *net.UnixConn
	cmd           *exec.Cmd
	before        unix.Termios
	stdin, stderr bytes.Buffer
	screen        string
}

func terminalPair(t *testing.T) (*os.File, *os.File) {
	t.Helper()
	fd, err := unix.Open("/dev/ptmx", unix.O_RDWR|unix.O_NOCTTY|unix.O_CLOEXEC|unix.O_NONBLOCK, 0)
	if err != nil {
		t.Fatal(err)
	}
	master := os.NewFile(uintptr(fd), "master")
	t.Cleanup(func() { master.Close() })
	if err := unix.IoctlSetPointerInt(fd, unix.TIOCSPTLCK, 0); err != nil {
		t.Fatal(err)
	}
	peer, _, errno := unix.Syscall(unix.SYS_IOCTL, uintptr(fd), unix.TIOCGPTPEER, unix.O_RDWR|unix.O_NOCTTY|unix.O_CLOEXEC)
	if errno != 0 {
		t.Fatal(errno)
	}
	slave := os.NewFile(peer, "slave")
	t.Cleanup(func() { slave.Close() })
	return master, slave
}

func modes(t *testing.T, tty *os.File) unix.Termios {
	t.Helper()
	got, err := unix.IoctlGetTermios(int(tty.Fd()), unix.TCGETS)
	if err != nil {
		t.Fatal(err)
	}
	return *got
}

func start(t *testing.T, limit string, attr *syscall.SysProcAttr, wrapper ...string) *trial {
	t.Helper()
	p := &trial{t: t}
	p.master, p.slave = terminalPair(t)
	// An unusual but valid setting shows that restore is not just a reset.
	odd := modes(t, p.slave)
	odd.Lflag &^= unix.ECHOK
	odd.Iflag |= unix.ISTRIP | unix.IXON
	if err := unix.IoctlSetTermios(int(p.slave.Fd()), unix.TCSETS, &odd); err != nil {
		t.Fatal(err)
	}
	p.before = modes(t, p.slave)
	fds, err := syscall.Socketpair(syscall.AF_UNIX, syscall.SOCK_STREAM|syscall.SOCK_CLOEXEC, 0)
	if err != nil {
		t.Fatal(err)
	}
	if p.device, err = relay.Conn(fds[0]); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { p.device.Close() })
	p.device.SetDeadline(time.Now().Add(10 * time.Second))
	far := os.NewFile(uintptr(fds[1]), "far")
	defer far.Close()
	command := append(wrapper, os.Args[0], "3")
	p.cmd = exec.Command(command[0], command[1:]...)
	p.cmd.Env = []string{child + "=" + limit}
	p.cmd.ExtraFiles = []*os.File{far, p.slave}
	p.stdin.WriteString("from-stdin\n")
	p.cmd.Stdin, p.cmd.Stderr = &p.stdin, &p.stderr
	p.cmd.SysProcAttr = attr
	if err := p.cmd.Start(); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { p.cmd.Process.Kill(); p.cmd.Wait() })
	return p
}

func owned() *syscall.SysProcAttr {
	return &syscall.SysProcAttr{Setsid: true, Setctty: true, Ctty: 4}
}

func packet() []byte {
	return append([]byte{'P'}, bytes.Repeat([]byte{0xa7}, 32)...)
}

func (p *trial) send(data []byte) {
	p.t.Helper()
	if _, err := p.device.Write(data); err != nil {
		p.t.Fatal(err)
	}
}

func (p *trial) enter(text string) {
	p.t.Helper()
	if _, err := p.master.WriteString(text); err != nil {
		p.t.Fatal(err)
	}
}

func (p *trial) see(want string) {
	p.t.Helper()
	p.master.SetReadDeadline(time.Now().Add(5 * time.Second))
	var b [256]byte
	for !strings.Contains(p.screen, want) {
		n, err := p.master.Read(b[:])
		if err != nil {
			p.t.Fatalf("missing %q: %v", want, err)
		}
		p.screen += string(b[:n])
	}
}

func (p *trial) prompted() {
	p.t.Helper()
	p.send(packet())
	p.see("cancels): ")
	if modes(p.t, p.slave).Lflag&unix.ECHO != 0 {
		p.t.Fatal("asked with echo on")
	}
}

// ended checks the exit, the restored terminal and that no typed text is
// left on the screen, in the input queue or in the diagnostics.
func (p *trial) ended(ok bool, typed ...string) {
	p.t.Helper()
	done := make(chan error, 1)
	go func() { done <- p.cmd.Wait() }()
	select {
	case err := <-done:
		if (err == nil) != ok {
			p.t.Fatal("unexpected exit", err)
		}
	case <-time.After(2 * time.Second):
		p.t.Fatal("prompt outlived its request")
	}
	if modes(p.t, p.slave) != p.before {
		p.t.Fatal("terminal not restored")
	}
	if n, err := unix.IoctlGetInt(int(p.slave.Fd()), unix.TIOCINQ); err != nil || n != 0 {
		p.t.Fatal("input left behind", n, err)
	}
	p.master.SetReadDeadline(time.Now().Add(50 * time.Millisecond))
	rest, _ := io.ReadAll(p.master)
	p.screen += string(rest)
	want := "sophia-prompt refused\n"
	if ok {
		want = ""
	}
	if p.stderr.String() != want {
		p.t.Fatalf("unexpected diagnostics %q", p.stderr.String())
	}
	for _, text := range typed {
		if strings.Contains(p.screen, text) {
			p.t.Fatal("typed text was shown")
		}
	}
}

func (p *trial) unanswered() {
	p.t.Helper()
	if got, _ := io.ReadAll(p.device); len(got) != 0 {
		p.t.Fatalf("sent %d bytes", len(got))
	}
}

func TestAnswer(t *testing.T) {
	for name, c := range map[string]struct{ typed, want string }{
		"plain":   {"synthetic-word\n", "synthetic-word"},
		"return":  {"synthetic-word\r", "synthetic-word"},
		"erased":  {"synthetic-wort\x7fd\n", "synthetic-word"},
		"utf-8":   {"synthétic\n", "synthétic"},
		"longest": {strings.Repeat("s", maxSecret) + "\n", strings.Repeat("s", maxSecret)},
	} {
		t.Run(name, func(t *testing.T) {
			p := start(t, "10s", owned())
			p.prompted()
			p.enter(c.typed)
			got, err := io.ReadAll(p.device)
			want := binary.LittleEndian.AppendUint16(packet()[1:], uint16(len(c.want)))
			if err != nil || !bytes.Equal(got, append(want, c.want...)) {
				t.Fatal("wrong response", len(got), err)
			}
			p.see("Sent for checking.")
			p.ended(true, c.want)
		})
	}
}

// The device's own exchange accepts the answer and forwards it unchanged.
func TestDeviceExchange(t *testing.T) {
	p := start(t, "10s", owned())
	var sent bytes.Buffer
	result := make(chan error, 1)
	go func() {
		result <- relay.Answer(struct {
			io.Reader
			io.Writer
		}{bytes.NewReader(packet()), &sent}, p.device, [32]byte(packet()[1:]))
	}()
	p.see("cancels): ")
	p.enter("synthetic-word\n")
	if err := <-result; err != nil || !bytes.HasSuffix(sent.Bytes(), []byte("\x0e\x00synthetic-word")) ||
		!bytes.HasPrefix(sent.Bytes(), packet()[1:]) {
		t.Fatal("device refused the answer", err)
	}
	p.ended(true, "synthetic-word")
}

// Text typed before the request must not answer it.
func TestEarlyTyping(t *testing.T) {
	p := start(t, "10s", owned())
	p.enter("too-early\n")
	p.see("too-early")
	p.prompted()
	p.enter("synthetic-word\n")
	got, err := io.ReadAll(p.device)
	if err != nil || string(got[min(header, len(got)):]) != "synthetic-word" {
		t.Fatal("wrong response", len(got), err)
	}
	p.ended(true, "synthetic-word")
}

func TestCancelled(t *testing.T) {
	const partial = "synthetic-part"
	for name, act := range map[string]func(*trial){
		"device lost":      func(p *trial) { p.device.Close() },
		"device half shut": func(p *trial) { p.device.CloseWrite() },
		"second request":   func(p *trial) { p.send(packet()) },
		"interrupt key":    func(p *trial) { p.enter("\x03") },
		"quit key":         func(p *trial) { p.enter("\x1c") },
		"end of input":     func(p *trial) { p.enter("\x04\x04") },
		"nul":              func(p *trial) { p.enter("\x00\n") },
		"too long":         func(p *trial) { p.enter(strings.Repeat("s", maxSecret) + "\n") },
		"hangup":           func(p *trial) { p.cmd.Process.Signal(unix.SIGHUP) },
		"terminate":        func(p *trial) { p.cmd.Process.Signal(unix.SIGTERM) },
		"user signal":      func(p *trial) { p.cmd.Process.Signal(unix.SIGUSR1) },
	} {
		t.Run(name, func(t *testing.T) {
			p := start(t, "10s", owned())
			p.prompted()
			p.enter(partial)
			act(p)
			p.ended(false, partial)
			p.see("Cancelled.")
			if name != "device lost" {
				p.unanswered()
			}
		})
	}
	t.Run("empty line", func(t *testing.T) {
		p := start(t, "10s", owned())
		p.prompted()
		p.enter("\n")
		p.ended(false)
		p.unanswered()
	})
	t.Run("timeout", func(t *testing.T) {
		p := start(t, "500ms", owned())
		p.prompted()
		p.enter(partial)
		p.ended(false, partial)
		p.unanswered()
	})
	t.Run("suspend key", func(t *testing.T) {
		p := start(t, "10s", owned())
		p.prompted()
		p.enter(partial + "\x1a")
		p.cmd.Process.Signal(unix.SIGTSTP)
		time.Sleep(100 * time.Millisecond)
		p.device.Close()
		p.ended(false, partial)
	})
	// Both are ready at the first poll after the child continues.
	t.Run("lost with a finished line", func(t *testing.T) {
		p := start(t, "10s", owned())
		p.prompted()
		p.cmd.Process.Signal(unix.SIGSTOP)
		var status unix.WaitStatus
		if _, err := unix.Wait4(p.cmd.Process.Pid, &status, unix.WUNTRACED, nil); err != nil || !status.Stopped() {
			t.Fatal("did not stop", err)
		}
		p.enter("synthetic-word\n")
		p.device.CloseWrite()
		p.cmd.Process.Signal(unix.SIGCONT)
		p.ended(false, "synthetic-word")
		p.unanswered()
	})
}

// Nothing is asked, and the terminal is not touched, without a whole request.
func TestNoRequest(t *testing.T) {
	for name, act := range map[string]func(*trial){
		"lost":         func(p *trial) { p.device.CloseWrite() },
		"partial":      func(p *trial) { p.send(packet()[:32]); p.device.CloseWrite() },
		"wrong tag":    func(p *trial) { p.send(append([]byte{'Q'}, packet()[1:]...)) },
		"zero binding": func(p *trial) { p.send(append([]byte{'P'}, make([]byte, 32)...)) },
		"timeout":      func(p *trial) {},
		"interrupt": func(p *trial) {
			time.Sleep(200 * time.Millisecond)
			p.cmd.Process.Signal(unix.SIGINT)
		},
	} {
		t.Run(name, func(t *testing.T) {
			limit := "10s"
			if name == "timeout" {
				limit = "300ms"
			}
			p := start(t, limit, owned())
			act(p)
			if name == "interrupt" {
				// The signal may land before Notify. It still must not ask.
				p.cmd.Wait()
			} else {
				p.ended(false)
			}
			p.unanswered()
			if strings.Contains(p.screen, "Password") || modes(t, p.slave) != p.before {
				t.Fatal("touched the terminal")
			}
		})
	}
}

// Standard input holds a line in every trial. It is never an answer.
func TestNoFallback(t *testing.T) {
	for name, c := range map[string]struct {
		attr    *syscall.SysProcAttr
		wrapper []string
	}{
		"no controlling terminal": {&syscall.SysProcAttr{Setsid: true}, nil},
		// The shell leads the session, so its child shares the terminal.
		"not the session leader": {owned(), []string{"/bin/sh", "-c", `"$0" "$@"; exit $?`}},
	} {
		t.Run(name, func(t *testing.T) {
			p := start(t, "10s", c.attr, c.wrapper...)
			p.device.Write(packet())
			p.ended(false)
			p.unanswered()
			if p.screen != "" {
				t.Fatal("wrote to an unowned terminal")
			}
		})
	}
}

func TestArguments(t *testing.T) {
	null, err := os.Open("/dev/null")
	if err != nil {
		t.Fatal(err)
	}
	defer null.Close()
	for _, args := range [][]string{{}, {"0"}, {"2"}, {"-1"}, {"x"}, {"3"}, {"99"}, {"3", "4"}} {
		cmd := exec.Command(os.Args[0], args...)
		cmd.Env = []string{child + "=1s"}
		cmd.ExtraFiles = []*os.File{null}
		cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
		if out, err := cmd.CombinedOutput(); err == nil || string(out) != "sophia-prompt refused\n" {
			t.Errorf("%q: %v %q", args, err, out)
		}
	}
}
