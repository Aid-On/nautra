// SPDX-License-Identifier: Apache-2.0
package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"time"
	"unsafe"
)

// The helper, and the program of a run with it, may be started before there is
// a run, in the guest that the runs of an image go on from. It then waits for
// the host on this port of the guest.
const port = 900

const vsock, host, anyone = 40, 2, 0xffffffff

// How long a program may take until it waits for its input.
const mostToWait = 2 * time.Minute

type waited struct {
	program
	Env [][2]string `json:"env"`
}

// leaveWaiting starts the helper that waits, and ends once it does.
func leaveWaiting(what []string) error {
	said, say, err := os.Pipe()
	if err != nil {
		return err
	}
	self, err := os.Executable()
	if err != nil {
		return err
	}
	cmd := exec.Command(self, append([]string{"waiting"}, what...)...)
	cmd.ExtraFiles = []*os.File{say}
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	if err := cmd.Start(); err != nil {
		return err
	}
	say.Close()
	why, err := io.ReadAll(said)
	if err == nil && string(why) != "waiting" {
		err = errors.New(strings.TrimSpace(string(why)))
	}
	return err
}

func wait(what []string) int {
	say := os.NewFile(3, "said")
	syscall.CloseOnExec(3)
	from, program, err := ready(what)
	if err != nil {
		fmt.Fprintln(say, err)
		return 1
	}
	say.WriteString("waiting")
	say.Close()
	conn, err := from.accept()
	if err != nil {
		return 125
	}
	link.Connect(conn, conn)
	c, err := configured()
	if err != nil {
		link.Send(Stderr, 0, []byte("nautra-guest: "+err.Error()+"\n"))
		link.Send(Exit, 125, nil)
		return 125
	}
	if program == nil {
		r := begin(c.program, c.Env, c.Stdin)
		program = &r
	} else {
		drawAgain()
	}
	return finish(*program)
}

func ready(what []string) (*listener, *running, error) {
	if err := prepare(); err != nil {
		return nil, nil, err
	}
	from, err := listenToHost()
	if err != nil || len(what) == 0 {
		return from, nil, err
	}
	var w waited
	if err := json.Unmarshal([]byte(what[0]), &w); err != nil {
		return nil, nil, err
	}
	r := begin(w.program, drawsAgain(w.Env), true)
	if r.code != 0 {
		return nil, nil, errors.New(r.why)
	}
	for begun := time.Now(); !waitsForInput(r.stdin); time.Sleep(5 * time.Millisecond) {
		var ended syscall.WaitStatus
		if pid, _ := syscall.Wait4(r.cmd.Process.Pid, &ended, syscall.WNOHANG, nil); pid != 0 {
			return nil, nil, errors.New("it ended before it waited for its input")
		}
		if time.Since(begun) > mostToWait {
			return nil, nil, fmt.Errorf("it did not wait for its input within %v", mostToWait)
		}
	}
	draws = whoDraws()
	return from, &r, nil
}

// waitsForInput says whether a program reads from the pipe that is its
// standard input, which nothing was written to. The kernel says which call
// each thread is in, and with what.
func waitsForInput(stdin os.FileInfo) bool {
	calls, _ := filepath.Glob("/proc/[0-9]*/task/[0-9]*/syscall")
	for _, at := range calls {
		call, err := os.ReadFile(at)
		if err != nil || !strings.HasPrefix(string(call), fmt.Sprintf("%d 0x0 ", syscall.SYS_READ)) {
			continue
		}
		reads, err := os.Stat(filepath.Join(filepath.Dir(at), "fd/0"))
		if err == nil && os.SameFile(reads, stdin) {
			return true
		}
	}
	return false
}

type listener struct{ fd int }

// The address of a socket between a guest and its host. The syscall package
// has no such address, so the calls that take one are made here.
type address16 struct {
	family, _ uint16
	port, cid uint32
	_         [4]byte
}

func listenToHost() (*listener, error) {
	fd, err := syscall.Socket(vsock, syscall.SOCK_STREAM|syscall.SOCK_CLOEXEC, 0)
	if err != nil {
		return nil, fmt.Errorf("a port for the host: %w", err)
	}
	at := address16{family: vsock, port: port, cid: anyone}
	if _, _, e := syscall.Syscall(syscall.SYS_BIND, uintptr(fd), uintptr(unsafe.Pointer(&at)), unsafe.Sizeof(at)); e != 0 {
		return nil, fmt.Errorf("a port for the host: %w", e)
	}
	return &listener{fd}, syscall.Listen(fd, 1)
}

// accept gives the first connection the host makes, and takes no other.
func (l *listener) accept() (*os.File, error) {
	defer syscall.Close(l.fd)
	for {
		var from address16
		size := uint32(unsafe.Sizeof(from))
		fd, _, e := syscall.Syscall6(syscall.SYS_ACCEPT4, uintptr(l.fd), uintptr(unsafe.Pointer(&from)), uintptr(unsafe.Pointer(&size)), syscall.SOCK_CLOEXEC, 0, 0)
		switch {
		case e == syscall.EINTR:
		case e != 0:
			return nil, e
		case from.cid == host:
			return os.NewFile(fd, "host"), nil
		default:
			syscall.Close(int(fd))
		}
	}
}

// What a program drew at random before it waited is the same in each run that
// goes on with it. The kernel gives new numbers, and so does a library that
// asks it later; the generators below were seeded when they were imported, so
// Python is given a handler for a signal nothing else uses, and gets the
// signal before its input.
const again = 63

const hooks = "/.nautra"

const customize = `import os, signal, sys

def again(*_):
    for name in ("random", "numpy.random"):
        if name in sys.modules:
            sys.modules[name].seed()

signal.signal(63, again)
here = os.path.dirname(__file__)
sys.path[:] = [at for at in sys.path if at != here]
kept = [at for at in os.environ.pop("PYTHONPATH", "").split(":") if at not in ("", here)]
if kept:
    os.environ["PYTHONPATH"] = ":".join(kept)
own = sys.modules.pop("sitecustomize")
try:
    import sitecustomize
except ImportError:
    sys.modules["sitecustomize"] = own
`

func drawsAgain(env [][2]string) [][2]string {
	rootDir.Mkdir(hooks[1:], 0o755)
	if err := rootDir.WriteFile(hooks[1:]+"/sitecustomize.py", []byte(customize), 0o644); err != nil {
		return env
	}
	at := hooks
	for _, e := range env {
		if e[0] == "PYTHONPATH" && e[1] != "" {
			at = hooks + ":" + e[1]
		}
	}
	return append(env, [2]string{"PYTHONPATH", at})
}

var draws []int

func drawAgain() {
	for _, pid := range draws {
		syscall.Kill(pid, again)
	}
}

// whoDraws finds the processes that handle the signal. One that does not
// would be ended by it.
func whoDraws() (pids []int) {
	all, _ := filepath.Glob("/proc/[0-9]*/status")
	for _, at := range all {
		status, _ := os.ReadFile(at)
		_, after, found := strings.Cut(string(status), "SigCgt:")
		caught, err := strconv.ParseUint(strings.TrimSpace(strings.SplitN(after, "\n", 2)[0]), 16, 64)
		if found && err == nil && caught&(1<<(again-1)) != 0 {
			pid, _ := strconv.Atoi(filepath.Base(filepath.Dir(at)))
			pids = append(pids, pid)
		}
	}
	return pids
}
