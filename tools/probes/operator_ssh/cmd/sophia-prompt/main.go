// The trusted local prompt behind the VERIFIER_FD of sophia-device. It asks
// once, on its own controlling terminal, for the exact request the device
// checked. The answer goes only to that stream. It never decides anything.
//
//	sophia-prompt VERIFIER_FD
//
// The caller connects both ends and starts this as the leader of a session
// that owns a dedicated terminal. Standard input is never read.
package main

import (
	"bytes"
	"encoding/binary"
	"errors"
	"os"
	"os/signal"
	"strconv"
	"syscall"
	"time"

	"golang.org/x/sys/unix"
	"sophia.local/operator-ssh/internal/relay"
)

const (
	header    = 32 + 2
	maxSecret = 512
)

var (
	refused = errors.New("prompt refused")
	// The device lives this long. Session allows 30 seconds for an answer.
	requestLimit = 420 * time.Second
	answerLimit  = 30 * time.Second
)

func wait(until time.Time, fds ...unix.PollFd) ([]unix.PollFd, error) {
	for {
		left := time.Until(until)
		if left <= 0 {
			return nil, refused
		}
		n, err := unix.Poll(fds, int(left.Milliseconds())+1)
		if n > 0 && err == nil {
			return fds, nil
		}
		if err != nil && err != unix.EINTR {
			return nil, refused
		}
	}
}

func terminal() (int, error) {
	tty, err := unix.Open("/dev/tty", unix.O_RDWR|unix.O_NOCTTY|unix.O_NONBLOCK|unix.O_CLOEXEC, 0)
	if err != nil {
		return -1, refused
	}
	// A shell or another job in this session could compete for the input.
	leader, err := unix.Getsid(0)
	group, groupErr := unix.IoctlGetInt(tty, unix.TIOCGPGRP)
	if err != nil || groupErr != nil || leader != os.Getpid() || group != os.Getpid() {
		unix.Close(tty)
		return -1, refused
	}
	return tty, nil
}

func request(sock int, until time.Time) (binding [32]byte, err error) {
	var packet [33]byte
	for have := 0; have < len(packet); {
		if _, err := wait(until, unix.PollFd{Fd: int32(sock), Events: unix.POLLIN}); err != nil {
			return binding, err
		}
		n, err := unix.Read(sock, packet[have:])
		if err == unix.EINTR || err == unix.EAGAIN {
			continue
		}
		if err != nil || n == 0 {
			return binding, refused
		}
		have += n
	}
	copy(binding[:], packet[1:])
	if packet[0] != 'P' || binding == [32]byte{} {
		return binding, refused
	}
	return binding, nil
}

// ask reads one line into secret, which has room for the newline. The
// terminal is restored and its unread input dropped before this returns.
func ask(sock, tty int, until time.Time, secret []byte) (n int, err error) {
	before, err := unix.IoctlGetTermios(tty, unix.TCGETS)
	if err != nil {
		return 0, refused
	}
	defer func() {
		if unix.IoctlSetTermios(tty, unix.TCSETSF, before) != nil {
			n, err = 0, refused
		}
	}()
	quiet := *before
	// Without IXON a stopped terminal cannot hold up the restore.
	quiet.Iflag &^= unix.IXON | unix.ISTRIP | unix.IUCLC | unix.INLCR | unix.IGNCR
	quiet.Iflag |= unix.ICRNL
	quiet.Lflag &^= unix.ECHO | unix.ECHOE | unix.ECHOK | unix.ECHONL
	quiet.Lflag |= unix.ICANON | unix.ISIG
	if unix.IoctlSetTermios(tty, unix.TCSETS, &quiet) != nil {
		return 0, refused
	}
	// TCSETS can succeed in part. Never ask with echo on.
	now, err := unix.IoctlGetTermios(tty, unix.TCGETS)
	if err != nil || now.Lflag != quiet.Lflag || now.Iflag != quiet.Iflag ||
		unix.IoctlSetInt(tty, unix.TCFLSH, unix.TCIFLUSH) != nil {
		return 0, refused
	}
	text := []byte("\r\nSophia remote sign-in\r\nPassword (hidden, Enter alone cancels): ")
	if n, err := unix.Write(tty, text); err != nil || n != len(text) {
		return 0, refused
	}
	for {
		fds, err := wait(until, unix.PollFd{Fd: int32(sock), Events: unix.POLLIN}, unix.PollFd{Fd: int32(tty), Events: unix.POLLIN})
		// Loss wins over a finished line. The device sends nothing more.
		if err != nil || fds[0].Revents != 0 {
			return 0, refused
		}
		n, err := unix.Read(tty, secret)
		if err == unix.EINTR || err == unix.EAGAIN {
			continue
		}
		if err != nil || n < 2 || secret[n-1] != '\n' || bytes.IndexByte(secret[:n], 0) >= 0 {
			return 0, refused
		}
		return n - 1, nil
	}
}

func run(args []string) error {
	if os.Getuid() == 0 || os.Geteuid() != os.Getuid() || unix.Prctl(unix.PR_SET_DUMPABLE, 0, 0, 0, 0) != nil ||
		unix.Setrlimit(unix.RLIMIT_CORE, &unix.Rlimit{}) != nil || len(args) != 1 {
		return refused
	}
	fd, err := strconv.Atoi(args[0])
	if err != nil || fd < 3 {
		return refused
	}
	conn, err := relay.Conn(fd)
	if err != nil {
		return err
	}
	defer conn.Close()
	file, err := conn.File()
	if err != nil {
		return err
	}
	defer file.Close()
	sock := int(file.Fd())
	if err := unix.SetNonblock(sock, true); err != nil {
		return err
	}
	// A signal ends the stream, so it takes the same path as losing the device.
	signals := make(chan os.Signal, 1)
	signal.Notify(signals, unix.SIGHUP, unix.SIGINT, unix.SIGQUIT, unix.SIGTERM,
		unix.SIGABRT, unix.SIGALRM, unix.SIGUSR1, unix.SIGUSR2)
	// Otherwise the restore fails if the terminal gets another foreground group.
	signal.Ignore(unix.SIGTTOU)
	go func() {
		<-signals
		unix.Shutdown(sock, syscall.SHUT_RDWR)
	}()
	tty, err := terminal()
	if err != nil {
		return err
	}
	defer unix.Close(tty)
	binding, err := request(sock, time.Now().Add(requestLimit))
	if err != nil {
		return err
	}
	var reply [header + maxSecret + 1]byte
	defer clear(reply[:])
	n, err := ask(sock, tty, time.Now().Add(answerLimit), reply[header:])
	if err == nil {
		copy(reply[:], binding[:])
		binary.LittleEndian.PutUint16(reply[32:], uint16(n))
		var sent int
		if sent, err = unix.Write(sock, reply[:header+n]); sent != header+n {
			err = refused
		}
	}
	if err != nil {
		unix.Write(tty, []byte("\r\nCancelled. Stop typing.\r\n"))
		return refused
	}
	unix.Write(tty, []byte("\r\nSent for checking.\r\n"))
	return nil
}

func main() {
	if run(os.Args[1:]) != nil {
		os.Stderr.WriteString("sophia-prompt refused\n")
		os.Exit(1)
	}
}
