// Linux amd64 only. The trusted parent never opens worker paths after staging.
package main

import (
	"encoding/json"
	"io"
	"os"
	"os/exec"
	"path"
	"runtime"
	"strings"
	"syscall"
	"unsafe"
)

func must(e error) {
	if e != nil {
		panic(e)
	}
}

type File struct {
	Text       string
	Executable bool
}
type Request struct {
	Files   map[string]File
	Command string
	Read    string
}

func main() {
	if len(os.Args) == 2 && os.Args[1] == "worker" {
		worker()
		return
	}
	mounts, err := os.ReadFile("/proc/self/mountinfo")
	must(err)
	for _, m := range strings.Split(string(mounts), "\n") {
		if strings.Contains(m, " - drvfs ") || strings.Contains(m, "aname=drvfs") {
			panic("drive mounted")
		}
	}
	var req Request
	must(json.NewDecoder(io.LimitReader(os.Stdin, 2<<20)).Decode(&req))
	if req.Files != nil {
		// The work directory must be new. No previously writable directory is traversed as root.
		must(os.Mkdir("/box/work", 0755))
		for name, f := range req.Files {
			if name == "" || name == "." || name == ".." || path.Clean(name) != name || strings.HasPrefix(name, "/") || strings.HasPrefix(name, "../") {
				panic("path")
			}
			dest := "/box/work/" + name
			must(os.MkdirAll(path.Dir(dest), 0755))
			mode := os.FileMode(0644)
			if f.Executable {
				mode = 0755
			}
			must(os.WriteFile(dest, []byte(f.Text), mode))
		}
		must(exec.Command("/bin/chown", "-R", "65534:65534", "/box/work").Run())
	}
	cmd := exec.Command("/guard", "worker")
	cmd.Dir = "/work"
	cmd.Env = []string{"PATH=/bin", "HOME=/home/worker", "LANG=C.UTF-8", "GIT_CONFIG_NOSYSTEM=1", "GIT_CONFIG_GLOBAL=/dev/null", "CLAUDE_CONFIG_DIR=/clean", "CODEX_HOME=/clean", "KL_RUN=" + req.Command, "KL_READ=" + req.Read}
	cmd.SysProcAttr = &syscall.SysProcAttr{Chroot: "/box", Credential: &syscall.Credential{Uid: 65534, Gid: 65534}, Cloneflags: syscall.CLONE_NEWNET | syscall.CLONE_NEWPID | syscall.CLONE_NEWNS | syscall.CLONE_NEWIPC | syscall.CLONE_NEWUTS, Pdeathsig: syscall.SIGKILL}
	cmd.Stdout = os.Stdout
	cmd.Stderr = os.Stderr
	must(cmd.Run())
}
func worker() {
	runtime.LockOSThread()
	if os.Getuid() != 65534 || os.Getpid() != 1 {
		panic("isolation")
	}
	for k, v := range map[int]uint64{syscall.RLIMIT_CPU: 60, syscall.RLIMIT_AS: 1536 << 20, syscall.RLIMIT_FSIZE: 16 << 20, syscall.RLIMIT_NOFILE: 128, 6: 64} {
		must(syscall.Setrlimit(k, &syscall.Rlimit{Cur: v, Max: v}))
	}
	// Disallow socket creation including vsock, alternate ABIs and io_uring.
	filter := []syscall.SockFilter{
		{Code: 0x20, K: 4}, {Code: 0x15, K: 0xc000003e, Jt: 1}, {Code: 6, K: 0},
		{Code: 0x20, K: 0}, {Code: 0x35, K: 0x40000000, Jf: 1}, {Code: 6, K: 0},
	}
	for _, nr := range []uint32{syscall.SYS_SOCKET, syscall.SYS_SOCKETPAIR, 425, 426, 427, syscall.SYS_UNSHARE, 308} {
		filter = append(filter, syscall.SockFilter{Code: 0x15, K: nr, Jf: 1}, syscall.SockFilter{Code: 6, K: 0x50001})
	}
	filter = append(filter, syscall.SockFilter{Code: 6, K: 0x7fff0000})
	prog := syscall.SockFprog{Len: uint16(len(filter)), Filter: &filter[0]}
	if _, _, e := syscall.RawSyscall(syscall.SYS_PRCTL, 38, 1, 0); e != 0 {
		panic(e)
	}
	if _, _, e := syscall.RawSyscall(syscall.SYS_PRCTL, 22, 2, uintptr(unsafe.Pointer(&prog))); e != 0 {
		panic(e)
	}
	if name := os.Getenv("KL_READ"); name != "" {
		f, e := os.OpenFile(name, os.O_RDONLY|syscall.O_NOFOLLOW|syscall.O_NONBLOCK, 0)
		must(e)
		info, e := f.Stat()
		must(e)
		if !info.Mode().IsRegular() || info.Size() > 65536 {
			panic("file")
		}
		_, e = io.Copy(os.Stdout, f)
		must(e)
		return
	}
	command := os.Getenv("KL_RUN")
	os.Unsetenv("KL_RUN")
	os.Unsetenv("KL_READ")
	must(syscall.Exec("/bin/sh", []string{"sh", "-c", command}, os.Environ()))
}
