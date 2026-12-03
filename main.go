package main

import (
	"embed"
	"fmt"
	"io/fs"
	"log"
	"net"
	"net/http"
	"os"
	"os/signal"
	"path/filepath"
	"strings"
	"syscall"
	"time"

	"hteam/modx-autowindt/internal/launcher"
)

//go:embed all:frontend
var frontendAssets embed.FS

//go:embed build/windows/icon.ico
var appIconBytes []byte

func resolveBaseDir() string {
	hasRunner := func(d string) bool {
		if d == "" {
			return false
		}
		if _, err := os.Stat(filepath.Join(d, "lib", "runner.jar")); err == nil {
			return true
		}
		_, err := os.Stat(filepath.Join(d, "lib", "nro.jar"))
		return err == nil
	}
	isDir := func(d string) bool {
		if d == "" {
			return false
		}
		fi, err := os.Stat(d)
		return err == nil && fi.IsDir()
	}
	var candidates []string
	addDir := func(d string) {
		if d == "" {
			return
		}
		if abs, err := filepath.Abs(d); err == nil {
			d = abs
		}
		sub := filepath.Join(d, "auto-win-dt")
		candidates = append(candidates, sub, d)
	}
	if envDir := strings.TrimSpace(os.Getenv("AUTOWINDT_BASEDIR")); envDir != "" {
		addDir(envDir)
	}
	if exe, err := os.Executable(); err == nil {
		if realExe, err := filepath.EvalSymlinks(exe); err == nil {
			exe = realExe
		}
		addDir(filepath.Dir(exe))
	}
	if wd, err := os.Getwd(); err == nil {
		addDir(wd)
	}
	for _, c := range candidates {
		if hasRunner(c) {
			return c
		}
	}
	for _, c := range candidates {
		if strings.EqualFold(filepath.Base(c), "auto-win-dt") && isDir(c) {
			return c
		}
	}
	if len(candidates) > 1 {
		return candidates[1]
	}
	return "."
}

func main() {
	minimized := false
	for _, arg := range os.Args[1:] {
		a := strings.ToLower(strings.TrimSpace(arg))
		if a == "--minimized" || a == "-minimized" || a == "--tray" {
			minimized = true
		}
	}

	baseDir := resolveBaseDir()
	preferredPort := 20285
	urlFile := filepath.Join(baseDir, "data", "ui.url")
	hMutex, acquired := launcher.AcquireSingleInstance("Local\\ModXHTeamAutoWinDT_Instance")
	if !acquired {
		if !minimized {
			target := fmt.Sprintf("http://127.0.0.1:%d", preferredPort)
			if raw, err := os.ReadFile(urlFile); err == nil {
				if u := strings.TrimSpace(string(raw)); strings.HasPrefix(u, "http://127.0.0.1:") {
					target = u
				}
			}
			launcher.OpenAppWindow(target)
		}
		return
	}
	defer launcher.ReleaseSingleInstance(hMutex)

	app := NewApp(baseDir)

	runtimeDir := filepath.Join(baseDir, "data")
	_ = os.MkdirAll(runtimeDir, 0o755)
	iconPath := filepath.Join(runtimeDir, "app.ico")
	if len(appIconBytes) > 0 {
		_ = os.WriteFile(iconPath, appIconBytes, 0o600)
	}

	subFS, err := fs.Sub(frontendAssets, "frontend")
	if err != nil {
		log.Fatal(err)
	}

	var ln net.Listener
	actualPort := preferredPort
	for p := preferredPort; p <= preferredPort+20; p++ {
		l, lerr := net.Listen("tcp", fmt.Sprintf("127.0.0.1:%d", p))
		if lerr == nil {
			ln = l
			actualPort = p
			break
		}
	}
	if ln == nil {
		log.Fatalf("không thể mở cổng Web UI quanh 127.0.0.1:%d", preferredPort)
	}
	uiURL := fmt.Sprintf("http://127.0.0.1:%d", actualPort)
	_ = os.WriteFile(urlFile, []byte(uiURL), 0o600)
	app.SetGoPort(actualPort)

	httpSrv := &http.Server{
		Handler:           app.HTTPHandler(subFS, appIconBytes),
		ReadHeaderTimeout: 10 * time.Second,
	}
	go func() {
		if err := httpSrv.Serve(ln); err != nil && err != http.ErrServerClosed {
			log.Printf("HTTP UI server dừng: %v", err)
		}
	}()

	if err := app.Startup(); err != nil {
		log.Printf("Cảnh báo khởi chạy JVM Runner: %v", err)
	}

	sigCh := make(chan os.Signal, 1)
	signal.Notify(sigCh, os.Interrupt, syscall.SIGTERM)
	go func() {
		<-sigCh
		launcher.RequestTrayQuit()
	}()

	if !minimized {
		go func() {
			time.Sleep(200 * time.Millisecond)
			launcher.OpenAppWindow(uiURL)
		}()
	}

	launcher.RunTrayLoop(launcher.TrayCallbacks{
		Tooltip:     "ModX HTeam - Auto Win Doanh Trại (24/7)",
		OpenUILabel: "Mở QLTK Auto Win DT",
		IconPath:    iconPath,
		OnOpenUI: func() {
			launcher.OpenAppWindow(uiURL)
		},
		OnStopAll: func() {
			app.StopAllAccounts()
		},
		OnQuit: func() {
			_ = os.Remove(urlFile)
			app.Shutdown()
			_ = httpSrv.Close()
		},
	})
}
