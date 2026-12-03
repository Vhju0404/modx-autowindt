package main

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"io/fs"
	"net/http"
	"net/http/httputil"
	"net/url"
	"os"
	"strings"
	"sync"
	"time"

	"hteam/modx-autowindt/internal/launcher"
)

type App struct {
	baseDir    string
	runnerPort int
	jvm        *launcher.JVMRunner
	proxy      *httputil.ReverseProxy
	httpClient *http.Client
	stopCh     chan struct{}
	stopOnce   sync.Once
}

func NewApp(baseDir string) *App {
	port := 20286
	targetURL, _ := url.Parse(fmt.Sprintf("http://127.0.0.1:%d", port))
	rp := httputil.NewSingleHostReverseProxy(targetURL)
	rp.FlushInterval = -1
	rp.ErrorHandler = func(w http.ResponseWriter, r *http.Request, err error) {
		if strings.HasPrefix(r.URL.Path, "/api/live/") {
			w.WriteHeader(http.StatusServiceUnavailable)
			return
		}
		w.Header().Set("Content-Type", "application/json; charset=utf-8")
		w.WriteHeader(http.StatusServiceUnavailable)
		_, _ = w.Write([]byte(`{"ok":false,"error":"JVM Runner đang khởi động, vui lòng thử lại sau giây lát..."}`))
	}
	return &App{
		baseDir:    baseDir,
		runnerPort: port,
		jvm:        launcher.NewJVMRunner(baseDir, port),
		proxy:      rp,
		httpClient: &http.Client{Timeout: 8 * time.Second},
		stopCh:     make(chan struct{}),
	}
}

func (a *App) SetGoPort(port int) {
	a.jvm.SetGoPort(port)
}

func (a *App) Startup() error {
	err := a.jvm.Start()
	go a.autoTrimLoop()
	return err
}

func (a *App) autoTrimLoop() {
	ticker := time.NewTicker(45 * time.Second)
	defer ticker.Stop()
	for {
		select {
		case <-a.stopCh:
			return
		case <-ticker.C:
			a.jvm.TrimWorkingSet()
		}
	}
}

func (a *App) StopAllAccounts() {
	u := fmt.Sprintf("http://127.0.0.1:%d/api/accounts/action", a.runnerPort)
	_, _ = a.httpClient.Post(u, "application/json", strings.NewReader(`{"action":"stop_all"}`))
}

func (a *App) Shutdown() {
	a.stopOnce.Do(func() {
		close(a.stopCh)
	})
	u := fmt.Sprintf("http://127.0.0.1:%d/api/accounts/action", a.runnerPort)
	_, _ = a.httpClient.Post(u, "application/json", strings.NewReader(`{"action":"stop_all_force"}`))
	time.Sleep(150 * time.Millisecond)
	a.jvm.Stop()
}

func (a *App) HTTPHandler(staticFS fs.FS, iconBytes []byte) http.Handler {
	mux := http.NewServeMux()
	fileServer := http.FileServer(http.FS(staticFS))

	mux.HandleFunc("/favicon.ico", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "image/x-icon")
		_, _ = w.Write(iconBytes)
	})

	mux.HandleFunc("/api/sys/trim", func(w http.ResponseWriter, r *http.Request) {
		u := fmt.Sprintf("http://127.0.0.1:%d/api/sys/trim", a.runnerPort)
		resp, err := a.httpClient.Post(u, "application/json", strings.NewReader(`{}`))
		if err == nil {
			_ = resp.Body.Close()
		}
		a.jvm.TrimWorkingSet()
		w.Header().Set("Content-Type", "application/json; charset=utf-8")
		goMB := launcher.GetProcessMemoryMB(os.Getpid())
		jvmMB := a.jvm.MemoryMB()
		_, _ = fmt.Fprintf(w, `{"ok":true,"goRamMb":%d,"jvmRamMb":%d}`, goMB, jvmMB)
	})

	mux.HandleFunc("/api/sys/quit", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json; charset=utf-8")
		_, _ = w.Write([]byte(`{"ok":true}`))
		go func() {
			time.Sleep(150 * time.Millisecond)
			launcher.RequestTrayQuit()
		}()
	})

	mux.HandleFunc("/api/sys/export-nr", a.handleExportNR)
	mux.HandleFunc("/api/captcha/check", a.handleCaptchaCheck)
	mux.HandleFunc("/api/captcha/solve", a.handleCaptchaSolve)

	mux.HandleFunc("/api/state", func(w http.ResponseWriter, r *http.Request) {
		u := fmt.Sprintf("http://127.0.0.1:%d/api/state", a.runnerPort)
		resp, err := a.httpClient.Get(u)
		if err != nil {
			w.Header().Set("Content-Type", "application/json; charset=utf-8")
			w.WriteHeader(http.StatusServiceUnavailable)
			_, _ = w.Write([]byte(`{"ok":false,"error":"Đang khởi động JVM Runner..."}`))
			return
		}
		defer resp.Body.Close()
		body, _ := io.ReadAll(resp.Body)
		goMB := launcher.GetProcessMemoryMB(os.Getpid())
		jvmWinMB := a.jvm.MemoryMB()
		if len(body) > 2 && body[0] == '{' {
			extra := fmt.Sprintf(`{"goRamMb":%d,"jvmWorkingSetMb":%d,`, goMB, jvmWinMB)
			merged := append([]byte(extra), body[1:]...)
			w.Header().Set("Content-Type", "application/json; charset=utf-8")
			w.Header().Set("Cache-Control", "no-store")
			_, _ = w.Write(merged)
			return
		}
		w.Header().Set("Content-Type", "application/json; charset=utf-8")
		_, _ = w.Write(body)
	})

	mux.HandleFunc("/api/", func(w http.ResponseWriter, r *http.Request) {
		a.proxy.ServeHTTP(w, r)
	})

	mux.Handle("/", fileServer)
	return mux
}

func (a *App) handleExportNR(w http.ResponseWriter, r *http.Request) {
	u := fmt.Sprintf("http://127.0.0.1:%d/api/state", a.runnerPort)
	resp, err := a.httpClient.Get(u)
	if err != nil {
		http.Error(w, "Runner chưa sẵn sàng", http.StatusServiceUnavailable)
		return
	}
	defer resp.Body.Close()

	var snap struct {
		Today  string `json:"today"`
		Totals struct {
			BallTotal int64 `json:"ballTotal"`
			Gold      int64 `json:"gold"`
			Gem       int64 `json:"gem"`
			Ruby      int64 `json:"ruby"`
		} `json:"totals"`
		Accounts []struct {
			ID         string  `json:"id"`
			User       string  `json:"user"`
			CharName   string  `json:"charName"`
			ServerName string  `json:"serverName"`
			Role       string  `json:"role"`
			Balls      []int64 `json:"balls"`
			BallTotal  int64   `json:"ballTotal"`
			Gem        int64   `json:"gem"`
			Ruby       int64   `json:"ruby"`
			Gold       int64   `json:"gold"`
			BagUsed    int64   `json:"bagUsed"`
			BagMax     int64   `json:"bagMax"`
		} `json:"accounts"`
	}
	if err := json.NewDecoder(resp.Body).Decode(&snap); err != nil {
		http.Error(w, err.Error(), http.StatusInternalServerError)
		return
	}

	csvEsc := func(s string) string {
		return `"` + strings.ReplaceAll(s, `"`, `""`) + `"`
	}

	var buf bytes.Buffer
	buf.Write([]byte{0xEF, 0xBB, 0xBF})
	buf.WriteString("ID,Tài khoản,Nhân vật,Vũ trụ,Vai trò,1 Sao,2 Sao,3 Sao,4 Sao,5 Sao,6 Sao,7 Sao,Tổng NR,Ngọc xanh,Hồng ngọc,Vàng,Túi đồ\r\n")
	var sumBalls [7]int64
	for _, acc := range snap.Accounts {
		if acc.Role == "sub" {
			continue
		}
		b := make([]int64, 7)
		copy(b, acc.Balls)
		for i := 0; i < 7; i++ {
			sumBalls[i] += b[i]
		}
		_, _ = fmt.Fprintf(&buf, "%s,%s,%s,%s,%s,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d/%d\r\n",
			csvEsc(acc.ID), csvEsc(acc.User), csvEsc(acc.CharName), csvEsc(acc.ServerName), csvEsc(strings.ToUpper(acc.Role)),
			b[0], b[1], b[2], b[3], b[4], b[5], b[6],
			acc.BallTotal, acc.Gem, acc.Ruby, acc.Gold, acc.BagUsed, acc.BagMax,
		)
	}
	fullSets := sumBalls[0]
	for i := 1; i < 7; i++ {
		if sumBalls[i] < fullSets {
			fullSets = sumBalls[i]
		}
	}
	_, _ = fmt.Fprintf(&buf, "%s,%s,%s,%s,%s,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d,%s\r\n",
		csvEsc("TỔNG"), csvEsc("TOÀN DÀN"), csvEsc(fmt.Sprintf("%d Bộ đủ 7 sao", fullSets)), csvEsc("-"), csvEsc("ALL"),
		sumBalls[0], sumBalls[1], sumBalls[2], sumBalls[3], sumBalls[4], sumBalls[5], sumBalls[6],
		snap.Totals.BallTotal, snap.Totals.Gem, snap.Totals.Ruby, snap.Totals.Gold, csvEsc("-"),
	)
	w.Header().Set("Content-Type", "text/csv; charset=utf-8")
	w.Header().Set("Content-Disposition", fmt.Sprintf(`attachment; filename="ThongKe_NgocRong_%s.csv"`, snap.Today))
	_, _ = w.Write(buf.Bytes())
}
