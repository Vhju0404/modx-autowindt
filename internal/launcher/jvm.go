//go:build windows

package launcher

import (
	"fmt"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"sync"
	"syscall"
	"time"
)

// JVMRunner quản lý tiến trình 1-JVM Headless chạy toàn bộ dàn acc J2ME.
type JVMRunner struct {
	mu       sync.Mutex
	baseDir  string
	port     int
	goPort   int
	pid      int
	stopping bool
}

func NewJVMRunner(baseDir string, port int) *JVMRunner {
	return &JVMRunner{
		baseDir: baseDir,
		port:    port,
		goPort:  20285,
	}
}

func (r *JVMRunner) SetGoPort(p int) {
	r.mu.Lock()
	defer r.mu.Unlock()
	if p > 0 {
		r.goPort = p
	}
}

func (r *JVMRunner) findJavaExe() string {
	candidates := []string{
		filepath.Join(r.baseDir, "jre", "bin", "java.exe"),
		"C:\\ProgramData\\NRO-Jar\\jre\\bin\\java.exe",
	}
	for _, c := range candidates {
		if _, err := os.Stat(c); err == nil {
			return c
		}
	}
	if p, err := exec.LookPath("java.exe"); err == nil {
		return p
	}
	return candidates[0]
}

func (r *JVMRunner) pidFilePath() string {
	return filepath.Join(r.baseDir, "data", "runner.pid")
}

func (r *JVMRunner) killStalePID() {
	raw, err := os.ReadFile(r.pidFilePath())
	if err != nil {
		return
	}
	if oldPID, err := strconv.Atoi(string(raw)); err == nil && oldPID > 0 && oldPID != os.Getpid() {
		if IsProcessAlive(oldPID) {
			_ = KillProcess(oldPID)
			time.Sleep(150 * time.Millisecond)
		}
	}
	_ = os.Remove(r.pidFilePath())
}

func (r *JVMRunner) Start() error {
	r.mu.Lock()
	if r.stopping {
		r.mu.Unlock()
		return nil
	}
	if r.pid > 0 && IsProcessAlive(r.pid) {
		r.mu.Unlock()
		return nil
	}
	r.killStalePID()
	javaExe := r.findJavaExe()
	cp := fmt.Sprintf("%s;%s",
		filepath.Join(r.baseDir, "lib", "runner.jar"),
		filepath.Join(r.baseDir, "lib", "bridge.jar"),
	)
	args := []string{
		"-XX:+IgnoreUnrecognizedVMOptions",
		"-XX:+UseSerialGC",
		"-XX:+UseCompactObjectHeaders",
		"-XX:TieredStopAtLevel=1",
		"-XX:CICompilerCount=1",
		"-XX:-UsePerfData",
		"-Xms8m",
		"-Xmx2g",
		"-XX:MinHeapFreeRatio=10",
		"-XX:MaxHeapFreeRatio=25",
		"-XX:SoftRefLRUPolicyMSPerMB=50",
		"--enable-native-access=ALL-UNNAMED",
		"-Dsun.java2d.d3d=false",
		"-Dsun.java2d.noddraw=true",
		"-Dfile.encoding=UTF-8",
		"-cp", cp,
		"nrojvm.host.HeadlessMain",
		"--jar", filepath.Join(r.baseDir, "lib", "nro.jar"),
		"--shim", filepath.Join(r.baseDir, "lib", "shim.jar"),
		"--data", filepath.Join(r.baseDir, "data"),
		"--port", strconv.Itoa(r.port),
		"--go-port", strconv.Itoa(r.goPort),
		"--size", "320x360",
	}

	cmd := exec.Command(javaExe, args...)
	cmd.Dir = r.baseDir
	cmd.SysProcAttr = &syscall.SysProcAttr{HideWindow: true}
	if err := cmd.Start(); err != nil {
		r.mu.Unlock()
		return fmt.Errorf("không thể khởi chạy JVM Runner: %w", err)
	}
	r.pid = cmd.Process.Pid
	pid := r.pid
	BindProcessToKillOnCloseJob(pid)
	_ = os.MkdirAll(filepath.Join(r.baseDir, "data"), 0755)
	_ = os.WriteFile(r.pidFilePath(), []byte(strconv.Itoa(pid)), 0644)
	r.mu.Unlock()

	go func() {
		_ = cmd.Wait()
		r.mu.Lock()
		if r.pid == pid {
			r.pid = 0
		}
		stopping := r.stopping
		r.mu.Unlock()
		if !stopping {
			time.Sleep(1500 * time.Millisecond)
			_ = r.Start()
		}
	}()

	return r.waitReady(6 * time.Second)
}

func (r *JVMRunner) waitReady(timeout time.Duration) error {
	client := &http.Client{Timeout: 800 * time.Millisecond}
	url := fmt.Sprintf("http://127.0.0.1:%d/api/state", r.port)
	deadline := time.Now().Add(timeout)
	for time.Now().Before(deadline) {
		resp, err := client.Get(url)
		if err == nil {
			_ = resp.Body.Close()
			if resp.StatusCode == http.StatusOK {
				return nil
			}
		}
		time.Sleep(120 * time.Millisecond)
	}
	return nil
}

func (r *JVMRunner) PID() int {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.pid
}

func (r *JVMRunner) MemoryMB() int {
	pid := r.PID()
	if pid <= 0 {
		return 0
	}
	return GetProcessMemoryMB(pid)
}

func (r *JVMRunner) TrimWorkingSet() {
	if pid := r.PID(); pid > 0 {
		TrimProcessWorkingSet(pid)
	}
	TrimProcessWorkingSet(os.Getpid())
}

func (r *JVMRunner) Stop() {
	r.mu.Lock()
	r.stopping = true
	pid := r.pid
	r.pid = 0
	r.mu.Unlock()
	if pid > 0 {
		_ = KillProcess(pid)
	}
	_ = os.Remove(r.pidFilePath())
}
