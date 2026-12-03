package nrojvm.host;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicInteger;
import nrojvm.bridge.Client;

public final class RunnerCaptcha {
    private final int goPort;
    private final ExecutorService pool;
    private final Map<String, Long> taken = new ConcurrentHashMap<>();
    private final Map<String, Long> counted = new ConcurrentHashMap<>();
    public final AtomicInteger asked = new AtomicInteger();
    public final AtomicInteger right = new AtomicInteger();
    public final AtomicInteger wrong = new AtomicInteger();
    public final AtomicInteger errors = new AtomicInteger();
    public volatile String lastNote = "";
    private volatile long holdUntil = 0L;
    private volatile String holdWhy = "";
    private final Object gapLock = new Object();
    private long lastSendAt = 0L;

    public RunnerCaptcha(int goPort) {
        this.goPort = goPort > 0 ? goPort : 20285;
        this.pool = Executors.newFixedThreadPool(2, r -> {
            Thread t = new Thread(r, "runner-captcha");
            t.setDaemon(true);
            return t;
        });
    }

    public void clearHold() {
        this.holdUntil = 0L;
        this.holdWhy = "";
    }

    public void shutdown() {
        this.pool.shutdownNow();
    }

    public Map<String, Object> snapshot() {
        Map<String, Object> m = new LinkedHashMap<>();
        m.put("asked", this.asked.get());
        m.put("right", this.right.get());
        m.put("wrong", this.wrong.get());
        m.put("errors", this.errors.get());
        m.put("lastNote", this.lastNote != null ? this.lastNote : "");
        return m;
    }

    public static String activeNote(String capRaw) {
        if (capRaw == null || capRaw.isEmpty()) return "";
        String[] p = capRaw.split("\\|", -1);
        if (p.length < 4) return "";
        String st = p[1];
        if ("need".equals(st) || "type".equals(st) || "check".equals(st) || "wait".equals(st)) {
            return p[3] != null ? p[3].trim() : "";
        }
        return "";
    }

    public void tick(RunnerEngine eng, long now) {
        boolean capOn = !"0".equals(eng.global.getOrDefault("cap.on", "1").trim());
        String capKey = eng.global.getOrDefault("cap.key", "").trim();
        String capUrl = eng.global.getOrDefault("cap.url", "").trim();

        for (RunnerSlot s : eng.slots) {
            RunnerAccount a = s.acc;
            if (a == null || a.client == null || !s.inGame()) continue;
            String raw = s.s("cap");
            if (raw.isEmpty()) continue;
            String[] p = raw.split("\\|", -1);

            if (p.length >= 7 && !p[4].isEmpty()) {
                String outKey = s.conf.id + "#" + p[4];
                if (this.counted.putIfAbsent(outKey, now) == null) {
                    boolean ok = "ok".equals(p[5]);
                    if (ok) this.right.incrementAndGet();
                    else this.wrong.incrementAndGet();
                    this.lastNote = (ok ? "Đúng " : "Sai ") + p[6] + " (" + s.conf.user + ")";
                }
            }

            if (p.length < 2 || !"need".equals(p[1]) || p[0].isEmpty()) continue;
            final String rq = p[0];
            final String reqKey = s.conf.id + "#" + rq;
            if (this.taken.putIfAbsent(reqKey, now) != null) continue;

            final Client client = a.client;
            if (!capOn) {
                sendErr(client, rq, "Đã tắt tự giải Captcha", 15000L);
                continue;
            }
            if (capKey.isEmpty()) {
                this.lastNote = "Chưa nhập API Key Captcha";
                a.log("[AutoCaptcha] Bỏ qua vì chưa nhập API Key Captcha");
                sendErr(client, rq, "Chưa nhập API Key Captcha", 15000L);
                continue;
            }
            if (now < this.holdUntil) {
                long waitMs = Math.max(5000L, this.holdUntil - now);
                String why = (this.holdWhy == null || this.holdWhy.isEmpty()) ? "Tạm nghỉ gọi API Captcha" : this.holdWhy;
                sendErr(client, rq, why, waitMs);
                continue;
            }

            String b64 = "";
            try {
                b64 = client.call("capimg", new String[]{rq});
            } catch (Throwable ignored) {}
            if (b64 == null || b64.isEmpty()) {
                this.taken.remove(reqKey);
                continue;
            }

            final String imgB64 = b64;
            final String useUrl = capUrl;
            final String useKey = capKey;
            this.pool.submit(() -> solveTask(s, a, client, rq, imgB64, useUrl, useKey));
        }

        evictOld(this.taken, now);
        evictOld(this.counted, now);
    }

    private void solveTask(RunnerSlot s, RunnerAccount a, Client client, String rq, String imgB64, String capUrl, String capKey) {
        try {
            synchronized (this.gapLock) {
                long wait = this.lastSendAt + 400L - System.currentTimeMillis();
                if (wait > 0L) {
                    try { Thread.sleep(wait); } catch (InterruptedException ie) { Thread.currentThread().interrupt(); return; }
                }
                this.lastSendAt = System.currentTimeMillis();
            }
            this.asked.incrementAndGet();

            Map<String, Object> req = new LinkedHashMap<>();
            req.put("image_b64", imgB64);
            req.put("url", capUrl);
            req.put("api_key", capKey);
            byte[] payload = RunnerJson.encode(req).getBytes(StandardCharsets.UTF_8);

            URL endpoint = new URL("http://127.0.0.1:" + this.goPort + "/api/captcha/solve");
            HttpURLConnection conn = (HttpURLConnection) endpoint.openConnection();
            conn.setRequestMethod("POST");
            conn.setConnectTimeout(5000);
            conn.setReadTimeout(40000);
            conn.setDoOutput(true);
            conn.setRequestProperty("Content-Type", "application/json; charset=utf-8");
            try (OutputStream os = conn.getOutputStream()) {
                os.write(payload);
            }
            int code = conn.getResponseCode();
            InputStream is = (code >= 200 && code < 300) ? conn.getInputStream() : conn.getErrorStream();
            String body = readStream(is);
            conn.disconnect();

            Map<String, String> res = RunnerJson.parseFlatObject(body);
            if ("true".equalsIgnoreCase(res.getOrDefault("ok", ""))) {
                String ans = res.getOrDefault("answer", "").trim();
                if (!ans.isEmpty()) {
                    String ms = res.getOrDefault("elapsed_ms", "");
                    this.lastNote = "Giải ra " + ans + " (" + s.conf.user + ")";
                    a.log("[AutoCaptcha] Giải thành công: " + ans + (ms.isEmpty() ? "" : (" (" + ms + "ms)")));
                    client.call("capans", new String[]{rq, "ok", ans});
                    return;
                }
            }

            this.errors.incrementAndGet();
            String errMsg = res.getOrDefault("error", "").trim();
            if (errMsg.isEmpty()) errMsg = "Không giải được Captcha (HTTP " + code + ")";
            long retryMs = parseLong(res.get("retry_ms"), 10000L);
            if (isAuthOrQuotaError(errMsg)) {
                this.holdUntil = System.currentTimeMillis() + 30000L;
                this.holdWhy = errMsg;
                if (retryMs < 30000L) retryMs = 30000L;
            }
            this.lastNote = "Lỗi: " + errMsg;
            a.log("[AutoCaptcha] Lỗi giải Captcha: " + errMsg);
            sendErr(client, rq, errMsg, retryMs);
        } catch (Throwable t) {
            this.errors.incrementAndGet();
            String errMsg = t.getMessage() != null ? t.getMessage() : t.getClass().getSimpleName();
            this.lastNote = "Lỗi kết nối: " + errMsg;
            a.log("[AutoCaptcha] Lỗi gọi bộ giải: " + errMsg);
            sendErr(client, rq, "Lỗi kết nối bộ giải: " + errMsg, 10000L);
        }
    }

    private static boolean isAuthOrQuotaError(String msg) {
        if (msg == null) return false;
        String low = msg.toLowerCase();
        return low.contains("khóa") || low.contains("hết hạn") || low.contains("hết lượt")
                || low.contains("không hợp lệ") || low.contains("sai key")
                || low.contains("401") || low.contains("403") || low.contains("429");
    }

    private static void sendErr(Client client, String rq, String msg, long retryMs) {
        try {
            client.call("capans", new String[]{rq, "err", msg != null ? msg : "Lỗi", String.valueOf(Math.max(2000L, retryMs))});
        } catch (Throwable ignored) {}
    }

    private static String readStream(InputStream is) {
        if (is == null) return "";
        try (InputStream in = is; ByteArrayOutputStream baos = new ByteArrayOutputStream()) {
            byte[] buf = new byte[4096];
            int n;
            while ((n = in.read(buf)) > 0) baos.write(buf, 0, n);
            return new String(baos.toByteArray(), StandardCharsets.UTF_8);
        } catch (Throwable t) {
            return "";
        }
    }

    private static long parseLong(String s, long def) {
        if (s == null || s.trim().isEmpty()) return def;
        try { return Long.parseLong(s.trim()); } catch (Exception e) { return def; }
    }

    private static void evictOld(Map<String, Long> map, long now) {
        Iterator<Map.Entry<String, Long>> it = map.entrySet().iterator();
        while (it.hasNext()) {
            Map.Entry<String, Long> e = it.next();
            if (now - e.getValue() > 600000L) it.remove();
        }
    }
}
