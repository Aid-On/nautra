// SPDX-License-Identifier: Apache-2.0
package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"os/exec"
	"strconv"
	"strings"
	"syscall"
)

type program struct {
	Args    []string `json:"args"`
	User    string   `json:"user"`
	Workdir string   `json:"workdir"`
}

func start(text string) int {
	var p program
	if err := json.Unmarshal([]byte(text), &p); err != nil || len(p.Args) == 0 {
		return refuse(125, "no program to start")
	}
	if err := syscall.Chroot(root); err != nil {
		return refuse(125, "%v", err)
	}
	dir := p.Workdir
	if dir == "" {
		dir = "/"
	}
	if err := errors.Join(os.MkdirAll(dir, 0o755), os.Chdir(dir)); err != nil {
		return refuse(125, "its directory %s: %v", dir, err)
	}
	who, err := lookUp(p.User)
	if err != nil {
		return refuse(125, "%v", err)
	}
	if os.Getenv("HOME") == "" {
		os.Setenv("HOME", who.home)
	}
	if err := errors.Join(syscall.Setgroups(who.groups), syscall.Setgid(who.gid), syscall.Setuid(who.uid)); err != nil {
		return refuse(125, "becoming %s: %v", p.User, err)
	}
	at, err := exec.LookPath(p.Args[0])
	if err == nil || errors.Is(err, exec.ErrDot) {
		err = syscall.Exec(at, p.Args, os.Environ())
	}
	if errors.Is(err, exec.ErrNotFound) || errors.Is(err, fs.ErrNotExist) {
		return refuse(127, "%s: not found in the image", p.Args[0])
	}
	return refuse(126, "%s: %v", p.Args[0], err)
}

func refuse(code int, format string, args ...any) int {
	fmt.Fprintf(os.Stderr, "nautra: "+format+"\n", args...)
	return code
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
