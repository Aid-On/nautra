// SPDX-License-Identifier: Apache-2.0
package main

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"os/exec"
	"runtime"
	"strconv"
	"strings"
	"syscall"
)

type program struct {
	Args    []string `json:"args"`
	User    string   `json:"user"`
	Workdir string   `json:"workdir"`
}

// begin starts a program in the image, as the user and in the directory it
// names. Nothing is started when it gives a code, and then says why.
//
// It is for a goroutine of its own. The thread it runs on gets a root of its
// own, the image's, which the program it starts has too and no other thread;
// since the thread stays locked to it, it ends with the goroutine.
func (p program) begin(cmd *exec.Cmd) (int, string) {
	runtime.LockOSThread()
	if len(p.Args) == 0 {
		return 125, "no program to start"
	}
	if err := errors.Join(syscall.Unshare(syscall.CLONE_FS), syscall.Chroot(root), os.Chdir("/")); err != nil {
		return 125, err.Error()
	}
	dir := p.Workdir
	if dir == "" {
		dir = "/"
	}
	if err := errors.Join(os.MkdirAll(dir, 0o755), os.Chdir(dir)); err != nil {
		return 125, fmt.Sprintf("its directory %s: %v", dir, err)
	}
	who, err := lookUp(p.User)
	if err != nil {
		return 125, err.Error()
	}
	search, home := "", ""
	for _, e := range cmd.Env {
		if at, ok := strings.CutPrefix(e, "PATH="); ok {
			search = at
		}
		if at, ok := strings.CutPrefix(e, "HOME="); ok {
			home = at
		}
	}
	if home == "" {
		cmd.Env = append(cmd.Env, "HOME="+who.home)
	}
	groups := []uint32{}
	for _, g := range who.groups {
		groups = append(groups, uint32(g))
	}
	cmd.SysProcAttr = &syscall.SysProcAttr{Credential: &syscall.Credential{Uid: uint32(who.uid), Gid: uint32(who.gid), Groups: groups}}
	os.Setenv("PATH", search)
	at, err := exec.LookPath(p.Args[0])
	if err == nil || errors.Is(err, exec.ErrDot) {
		cmd.Path, cmd.Args = at, p.Args
		err = cmd.Start()
	}
	if errors.Is(err, exec.ErrNotFound) || errors.Is(err, fs.ErrNotExist) {
		return 127, p.Args[0] + ": not found in the image"
	}
	if err != nil {
		return 126, fmt.Sprintf("%s: %v", p.Args[0], err)
	}
	return 0, ""
}

type identity struct {
	uid, gid int
	groups   []int
	home     string
}

func lookUp(user string) (identity, error) {
	user, group, named := strings.Cut(user, ":")
	if user == "" {
		user = "0"
	}
	who := identity{uid: -1, home: "/"}
	name := ""
	if n, err := strconv.Atoi(user); err == nil {
		who.uid = n
	}
	for _, f := range records("/etc/passwd", 6) {
		uid, uidErr := strconv.Atoi(f[2])
		gid, gidErr := strconv.Atoi(f[3])
		if uidErr == nil && gidErr == nil && (f[0] == user || uid == who.uid) {
			name, who = f[0], identity{uid: uid, gid: gid, home: f[5]}
			break
		}
	}
	if who.uid < 0 {
		return who, fmt.Errorf("the image names the user %q, and has none called that", user)
	}
	found := !named
	if n, err := strconv.Atoi(group); named && err == nil {
		who.gid, found = n, true
	}
	for _, f := range records("/etc/group", 4) {
		gid, err := strconv.Atoi(f[2])
		if err != nil {
			continue
		}
		if named && !found && f[0] == group {
			who.gid, found = gid, true
		}
		for _, member := range strings.Split(f[3], ",") {
			if !named && name != "" && member == name {
				who.groups = append(who.groups, gid)
			}
		}
	}
	if !found {
		return who, fmt.Errorf("the image names the group %q, and has none called that", group)
	}
	who.groups = append(who.groups, who.gid)
	return who, nil
}

func records(file string, fields int) [][]string {
	b, _ := os.ReadFile(file)
	found := [][]string{}
	for _, line := range strings.Split(string(b), "\n") {
		if f := strings.Split(line, ":"); len(f) >= fields {
			found = append(found, f)
		}
	}
	return found
}
