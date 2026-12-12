// SPDX-License-Identifier: Apache-2.0
package main

import (
	"archive/tar"
	"bufio"
	"compress/gzip"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path"
	"path/filepath"
	"strings"
	"syscall"
	"time"
)

func unpack(layers []string) error {
	files := []*os.File{}
	for _, l := range layers {
		f, err := os.Open(l)
		if err != nil {
			return err
		}
		files = append(files, f)
	}
	syscall.Umask(0)
	if err := errors.Join(os.Mkdir(root, 0o755), syscall.Chroot(root), os.Chdir("/")); err != nil {
		return err
	}
	for i, f := range files {
		if err := layer(f); err != nil {
			return fmt.Errorf("layer %d of %d: %w", i+1, len(files), err)
		}
	}
	syscall.Sync()
	return nil
}

func layer(f io.Reader) error {
	b := bufio.NewReaderSize(f, 1<<20)
	from := io.Reader(b)
	head, _ := b.Peek(4)
	if string(head) == "\x28\xb5\x2f\xfd" {
		return errors.New("compressed with zstd, and was to be decompressed before it got here")
	}
	if strings.HasPrefix(string(head), "\x1f\x8b") {
		z, err := gzip.NewReader(b)
		if err != nil {
			return err
		}
		from = z
	}
	return entries(tar.NewReader(from))
}

func entries(t *tar.Reader) error {
	here := map[string]bool{}
	times := map[string]time.Time{}
	for {
		h, err := t.Next()
		if err == io.EOF {
			break
		}
		if err != nil {
			return err
		}
		p := path.Clean("/" + h.Name)
		dir, name := path.Split(p)
		if name == ".wh..wh..opq" {
			if err := emptied(path.Clean(dir), here); err != nil {
				return err
			}
			continue
		}
		if strings.HasPrefix(name, ".wh..wh.") {
			continue
		}
		if gone, ok := strings.CutPrefix(name, ".wh."); ok {
			if gone == "" || gone == "." || gone == ".." {
				return fmt.Errorf("%s removes what is not a file", p)
			}
			if err := os.RemoveAll(dir + gone); err != nil {
				return err
			}
			continue
		}
		if err := place(t, h, p); err != nil {
			return fmt.Errorf("%s: %w", p, err)
		}
		for q := p; q != "/"; q = path.Dir(q) {
			here[q] = true
		}
		if h.Typeflag == tar.TypeDir {
			times[p] = h.ModTime
		}
	}
	for p, at := range times {
		os.Chtimes(p, at, at)
	}
	return nil
}

func emptied(dir string, here map[string]bool) error {
	return filepath.WalkDir(dir, func(p string, d fs.DirEntry, err error) error {
		if errors.Is(err, fs.ErrNotExist) {
			return nil
		}
		if err != nil || p == dir || here[p] {
			return err
		}
		if err := os.RemoveAll(p); err != nil {
			return err
		}
		if d.IsDir() {
			return filepath.SkipDir
		}
		return nil
	})
}

func place(t *tar.Reader, h *tar.Header, p string) error {
	if h.Typeflag == tar.TypeXGlobalHeader {
		return nil
	}
	if err := os.MkdirAll(path.Dir(p), 0o755); err != nil {
		return err
	}
	if was, err := os.Lstat(p); err == nil && p != "/" && !(was.IsDir() && h.Typeflag == tar.TypeDir) {
		if err := os.RemoveAll(p); err != nil {
			return err
		}
	}
	mode := uint32(h.Mode & 0o7777)
	var err error
	switch h.Typeflag {
	case tar.TypeDir:
		if err = os.Mkdir(p, 0o755); errors.Is(err, fs.ErrExist) {
			err = nil
		}
	case tar.TypeReg:
		var f *os.File
		if f, err = os.OpenFile(p, os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0o600); err == nil {
			_, err = io.Copy(f, t)
			err = errors.Join(err, f.Close())
		}
	case tar.TypeSymlink:
		if err = os.Symlink(h.Linkname, p); err == nil {
			err = os.Lchown(p, h.Uid, h.Gid)
		}
		return err
	case tar.TypeLink:
		return os.Link(path.Clean("/"+h.Linkname), p)
	case tar.TypeChar:
		err = syscall.Mknod(p, syscall.S_IFCHR|mode, device(h))
	case tar.TypeBlock:
		err = syscall.Mknod(p, syscall.S_IFBLK|mode, device(h))
	case tar.TypeFifo:
		err = syscall.Mkfifo(p, mode)
	default:
		return fmt.Errorf("an entry of kind %q is not known", h.Typeflag)
	}
	if err != nil {
		return err
	}
	if err := os.Lchown(p, h.Uid, h.Gid); err != nil {
		return err
	}
	for k, v := range h.PAXRecords {
		if name, ok := strings.CutPrefix(k, "SCHILY.xattr."); ok {
			syscall.Setxattr(p, name, []byte(v), 0)
		}
	}
	if err := syscall.Chmod(p, mode); err != nil {
		return err
	}
	return os.Chtimes(p, h.ModTime, h.ModTime)
}

func device(h *tar.Header) int {
	major, minor := uint64(h.Devmajor), uint64(h.Devminor)
	return int(minor&0xff | (major&0xfff)<<8 | (minor&^0xff)<<12 | (major&^0xfff)<<32)
}
