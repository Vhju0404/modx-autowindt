package main

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"time"

	"hteam/modx-autowindt/internal/captcha"
)

func (a *App) handleCaptchaCheck(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSON(w, http.StatusMethodNotAllowed, map[string]any{"ok": false, "error": "Method not allowed"})
		return
	}
	var req struct {
		URL    string `json:"url"`
		APIKey string `json:"api_key"`
	}
	body, _ := io.ReadAll(io.LimitReader(r.Body, 16*1024))
	_ = json.Unmarshal(body, &req)

	ctx, cancel := context.WithTimeout(r.Context(), 18*time.Second)
	defer cancel()
	res := captcha.CheckKey(ctx, req.URL, req.APIKey)
	writeJSON(w, http.StatusOK, map[string]any{
		"ok":         true,
		"alive":      res.Alive,
		"status":     res.Status,
		"message":    res.Message,
		"detail":     res.Detail,
		"latency_ms": res.LatencyMs,
		"protocol":   res.Protocol,
	})
}

func (a *App) handleCaptchaSolve(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSON(w, http.StatusMethodNotAllowed, map[string]any{"ok": false, "error": "Method not allowed"})
		return
	}
	var req struct {
		ImageB64 string `json:"image_b64"`
		URL      string `json:"url"`
		APIKey   string `json:"api_key"`
	}
	body, err := io.ReadAll(io.LimitReader(r.Body, 4*1024*1024))
	if err != nil {
		writeJSON(w, http.StatusOK, map[string]any{"ok": false, "error": "Đọc dữ liệu ảnh lỗi"})
		return
	}
	if err := json.Unmarshal(body, &req); err != nil {
		writeJSON(w, http.StatusOK, map[string]any{"ok": false, "error": "JSON yêu cầu không hợp lệ"})
		return
	}

	ctx, cancel := context.WithTimeout(r.Context(), 25*time.Second)
	defer cancel()
	ans, elapsedMs, solveErr := captcha.SolveBase64(ctx, req.URL, req.APIKey, req.ImageB64)
	if solveErr != nil {
		writeJSON(w, http.StatusOK, map[string]any{
			"ok":         false,
			"error":      solveErr.Error(),
			"elapsed_ms": elapsedMs,
			"retry_ms":   10000,
		})
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{
		"ok":         true,
		"answer":     ans,
		"elapsed_ms": elapsedMs,
	})
}

func writeJSON(w http.ResponseWriter, status int, payload any) {
	w.Header().Set("Content-Type", "application/json; charset=utf-8")
	w.Header().Set("Cache-Control", "no-store")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(payload)
}
