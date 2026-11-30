package nrojvm.host;

import com.sun.net.httpserver.HttpExchange;
import com.sun.net.httpserver.HttpServer;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.URI;
import java.net.URLDecoder;
import java.nio.charset.StandardCharsets;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Executors;

public final class RunnerServer {
    private final RunnerEngine eng;
    private final int port;
    private HttpServer server;

    public RunnerServer(RunnerEngine eng, int port) { this.eng = eng; this.port = port; }

    public void start() throws IOException {
        this.server = HttpServer.create(new InetSocketAddress("127.0.0.1", this.port), 64);
        this.server.setExecutor(Executors.newCachedThreadPool(r -> {
            Thread t = new Thread(r, "runner-http"); t.setDaemon(true); return t;
        }));
        this.server.createContext("/api/state", wrap(this::handleState));
        this.server.createContext("/api/accounts/add", wrap(this::handleAdd));
        this.server.createContext("/api/accounts/update", wrap(this::handleUpdate));
        this.server.createContext("/api/accounts/delete", wrap(this::handleDelete));
        this.server.createContext("/api/accounts/action", wrap(this::handleAction));
        this.server.createContext("/api/config/features", wrap(this::handleFeatures));
        this.server.createContext("/api/batch", wrap(this::handleBatch));
        this.server.createContext("/api/gear", wrap(this::handleGear));
        this.server.createContext("/api/bag", wrap(this::handleBag));
        this.server.createContext("/api/logs", wrap(this::handleLogs));
        this.server.createContext("/api/live/frame", wrap(this::handleLiveFrame));
        this.server.createContext("/api/live/stream", wrap(this::handleLiveStream));
        this.server.createContext("/api/live/input", wrap(this::handleLiveInput));
        this.server.createContext("/api/sys/trim", wrap(this::handleTrim));
        this.server.start();
    }

    private static com.sun.net.httpserver.HttpHandler wrap(com.sun.net.httpserver.HttpHandler h) {
        return ex -> {
            try { h.handle(ex); } catch (Throwable t) {
                try { sendErr(ex, 500, String.valueOf(t.getMessage())); } catch (Throwable ignored) {}
            }
        };
    }

    private static String formatProxy(String raw, int pm) {
        if (raw == null || raw.trim().isEmpty()) return "";
        String t = raw.trim();
        boolean isSocks = (pm == 2) || (pm != 1 && WinDtLogic.proxySocks(t));
        return WinDtLogic.proxyRetype(t, isSocks);
    }

    private void handleState(HttpExchange ex) throws IOException {
        sendJson(ex, 200, RunnerActions.buildSnapshot(this.eng));
    }

    private void handleAdd(HttpExchange ex) throws IOException {
        Map<String, String> b = readBody(ex);
        String batch = b.getOrDefault("batch", "").trim();
        int server = parseInt(b.get("server"), 0);
        int proxyMode = parseInt(b.get("proxyMode"), 1);
        if (!batch.isEmpty()) {
            int added = RunnerActions.importBatch(this.eng, batch, server, proxyMode);
            Map<String, Object> res = new LinkedHashMap<>();
            res.put("ok", true); res.put("added", added);
            sendJson(ex, 200, res); return;
        }
        String mainUser = b.getOrDefault("mainUser", "").trim();
        String mainPass = b.getOrDefault("mainPass", "");
        String subUser = b.getOrDefault("subUser", "").trim();
        String subPass = b.getOrDefault("subPass", "");
        if (mainUser.isEmpty() || mainPass.isEmpty()) { sendErr(ex, 400, "Vui lòng nhập Tài khoản Chính và Mật khẩu!"); return; }
        if (this.eng.findByUser(mainUser) != null) { sendErr(ex, 400, "Tài khoản " + mainUser + " đã có trong bảng!"); return; }
        if (!subUser.isEmpty()) {
            if (subUser.equalsIgnoreCase(mainUser)) { sendErr(ex, 400, "Tài khoản Phụ không được trùng Tài khoản Chính!"); return; }
            RunnerSlot exSub = this.eng.findByUser(subUser);
            if (exSub != null && !exSub.isSub()) { sendErr(ex, 400, "Tài khoản phụ " + subUser + " đang là acc Chính/Gom trong bảng!"); return; }
        }
        String proxy = formatProxy(b.getOrDefault("proxy", ""), proxyMode);
        String note = b.getOrDefault("note", "").trim();
        boolean isGom = "1".equals(b.get("isGom")) || "true".equalsIgnoreCase(b.get("isGom"));
        RunnerSlot s = RunnerActions.addPair(this.eng, mainUser, mainPass, subUser, subPass, server, proxy, note, isGom);
        Map<String, Object> res = new LinkedHashMap<>();
        res.put("ok", true); res.put("id", s.conf.id);
        sendJson(ex, 200, res);
    }

    private void handleUpdate(HttpExchange ex) throws IOException {
        Map<String, String> b = readBody(ex);
        RunnerSlot s = this.eng.findSlot(b.get("id"));
        if (s == null) { sendErr(ex, 404, "Không tìm thấy tài khoản"); return; }
        String nextUser = s.conf.user;
        if (b.containsKey("user") && !b.get("user").trim().isEmpty()) {
            nextUser = b.get("user").trim();
            RunnerSlot dup = this.eng.findByUser(nextUser);
            if (dup != null && dup != s) { sendErr(ex, 400, "Tài khoản " + nextUser + " đã có trong bảng!"); return; }
        }
        boolean hasSubUpdate = b.containsKey("subUser") && !s.isSub() && !s.isGom();
        String subU = hasSubUpdate ? b.get("subUser").trim() : "";
        if (hasSubUpdate && !subU.isEmpty()) {
            if (subU.equalsIgnoreCase(nextUser)) { sendErr(ex, 400, "Tài khoản Phụ không được trùng Tài khoản Chính!"); return; }
            RunnerSlot exSub = this.eng.findByUser(subU);
            if (exSub != null && !exSub.isSub()) { sendErr(ex, 400, "Tài khoản phụ " + subU + " đang là acc Chính/Gom trong bảng!"); return; }
        }
        s.conf.user = nextUser;
        if (b.containsKey("pass") && !b.get("pass").isEmpty()) s.conf.pass = b.get("pass");
        if (b.containsKey("server")) s.conf.server = parseInt(b.get("server"), s.conf.server);
        if (b.containsKey("proxy")) {
            s.conf.proxy = formatProxy(b.get("proxy"), parseInt(b.get("proxyMode"), 1));
            s.conf.cfg.put("proxy.on", s.conf.proxy.isEmpty() ? "0" : "1");
        }
        if (b.containsKey("note")) s.conf.note = b.get("note").trim();
        s.conf.save();
        if (hasSubUpdate) {
            if (!subU.isEmpty()) {
                String subP = b.get("subPass");
                if (subP == null || subP.isEmpty()) subP = s.conf.pass;
                List<AccConf> all = new java.util.ArrayList<>();
                for (RunnerSlot sl : this.eng.slots) all.add(sl.conf);
                RunnerActions.linkSub(this.eng, all, s, subU, subP, s.conf.server, s.conf.proxy);
            } else {
                RunnerConfig.unlinkOldSub(this.eng, s.conf.id, s.conf.cfg("windt.phu", ""));
                this.eng.setCfg(s, "windt.phu", ""); this.eng.setCfg(s, "windt.f.phu", "0"); this.eng.setCfg(s, "dt.subfb", "0");
            }
        }
        if (s.acc != null) {
            s.acc.proxy = s.conf.proxy != null ? s.conf.proxy : "";
            this.eng.pushProps(s, s.acc);
        }
        sendOk(ex);
    }

    private void handleDelete(HttpExchange ex) throws IOException {
        Map<String, String> b = readBody(ex);
        List<String> ids = RunnerJson.parseStringArray(b.getOrDefault("ids", b.getOrDefault("id", "")));
        int deleted = 0;
        for (String id : ids) if (RunnerActions.deleteSlot(this.eng, id)) deleted++;
        Map<String, Object> res = new LinkedHashMap<>();
        res.put("ok", true); res.put("deleted", deleted);
        sendJson(ex, 200, res);
    }

    private void handleAction(HttpExchange ex) throws IOException {
        Map<String, String> b = readBody(ex);
        String act = b.getOrDefault("action", "");
        List<String> ids = RunnerJson.parseStringArray(b.getOrDefault("ids", b.getOrDefault("id", "")));
        switch (act) {
            case "start":
                for (String id : ids) { RunnerSlot s = this.eng.findSlot(id); if (s != null) this.eng.startSlot(s, false); }
                break;
            case "start_now":
                for (String id : ids) { RunnerSlot s = this.eng.findSlot(id); if (s != null) this.eng.startSlot(s, true); }
                break;
            case "stop":
                for (String id : ids) {
                    RunnerSlot s = this.eng.findSlot(id);
                    if (s != null) {
                        if (this.eng.batchOn && !s.isSub() && !s.isGom()) this.eng.held.add(s.conf.id);
                        this.eng.stop(s, true);
                    }
                }
                break;
            case "start_all":
                for (RunnerSlot s : this.eng.slots) if (!s.isSub()) this.eng.startSlot(s, false);
                break;
            case "stop_all":
                this.eng.batchOn = false; this.eng.batchText = "";
                this.eng.global.put("windt.auto", "0"); this.eng.saveGlobal();
                synchronized (this.eng.gear) { this.eng.gear.blocked.clear(); }
                int stopped = 0;
                for (RunnerSlot s : this.eng.slots) {
                    if (!s.isGom() && (s.running() || s.queued)) { this.eng.stop(s, true); stopped++; }
                }
                if (stopped == 0) {
                    for (RunnerSlot s : this.eng.slots) if (s.running() || s.queued) this.eng.stop(s, true);
                }
                for (RunnerSlot s : this.eng.slots) if (!s.isSub() && !s.running() && !s.queued) s.checked = s.conf.autostart;
                break;
            case "stop_all_force":
                this.eng.batchOn = false; this.eng.batchText = "";
                this.eng.global.put("windt.auto", "0"); this.eng.saveGlobal();
                synchronized (this.eng.gear) { this.eng.gear.blocked.clear(); }
                for (RunnerSlot s : this.eng.slots) this.eng.stop(s, true);
                break;
            case "gom_ep":
                for (String id : ids) {
                    RunnerSlot s = this.eng.findSlot(id);
                    if (s != null && s.isGom()) this.eng.gom.startEpManual(s, this.eng);
                }
                break;
            case "toggle_check":
                boolean chk = !"0".equals(b.getOrDefault("checked", "1"));
                for (String id : ids) { RunnerSlot s = this.eng.findSlot(id); if (s != null) s.checked = chk; }
                break;
            case "retry_sub":
                for (String id : ids) {
                    RunnerSlot s = this.eng.findSlot(id);
                    if (s != null) {
                        this.eng.setCfg(s, "windt.f.phu", "1"); this.eng.setCfg(s, "dt.subfb", "1");
                        synchronized (this.eng.camp) { this.eng.camp.retry(s.conf.id, s.conf.cfg("windt.phu", "")); }
                    }
                }
                break;
            case "clear_warn":
                for (String id : ids) { RunnerSlot s = this.eng.findSlot(id); if (s != null) this.eng.clearStop(s); }
                break;
            case "cmd":
                String cName = b.getOrDefault("cmd", ""), cArg = b.getOrDefault("arg", "");
                for (String id : ids) {
                    RunnerSlot s = this.eng.findSlot(id);
                    if (s != null) { if (cArg.isEmpty()) this.eng.cmd(s, cName); else this.eng.cmd(s, cName, cArg); }
                }
                break;
        }
        sendOk(ex);
    }

    private void handleFeatures(HttpExchange ex) throws IOException {
        Map<String, String> b = readBody(ex);
        List<String> ids = RunnerJson.parseStringArray(b.getOrDefault("ids", ""));
        RunnerActions.updateFeatures(this.eng, b, ids);
        sendOk(ex);
    }

    private void handleBatch(HttpExchange ex) throws IOException {
        Map<String, String> b = readBody(ex);
        if (b.containsKey("threads")) this.eng.global.put("windt.threads", b.get("threads"));
        if (b.containsKey("from")) this.eng.global.put("windt.from", b.get("from"));
        if (b.containsKey("to")) this.eng.global.put("windt.to", b.get("to"));
        if (b.containsKey("opt")) {
            this.eng.global.put("windt.opt", b.get("opt"));
            for (RunnerSlot s : this.eng.slots) {
                if (s.acc != null) this.eng.applyFpsAndGfx(s.acc);
            }
        }
        if (b.containsKey("batchOn")) {
            boolean on = "1".equals(b.get("batchOn")) || "true".equalsIgnoreCase(b.get("batchOn"));
            this.eng.batchOn = on;
            this.eng.global.put("windt.auto", on ? "1" : "0");
            if (on) {
                this.eng.held.clear(); this.eng.skipUntil.clear();
                this.eng.skipWhy.clear(); this.eng.errSince.clear();
                this.eng.launchedAt.clear(); this.eng.batchDay = RunnerConfig.dtToday();
                for (RunnerSlot s : this.eng.slots) {
                    if (s.isSub() || s.isGom()) continue;
                    synchronized (this.eng.gear) { this.eng.gear.clearNoRoom(s.conf.id); }
                    synchronized (this.eng.camp) { this.eng.camp.retry(s.conf.id, s.conf.cfg("windt.phu", "")); }
                    this.eng.setCfg(s, "auto.run", "1");
                }
            } else {
                this.eng.batchText = "";
                for (RunnerSlot s : this.eng.slots) if (!s.isSub() && !s.running() && !s.queued) s.checked = s.conf.autostart;
                synchronized (this.eng.gear) { this.eng.gear.blocked.clear(); }
            }
        }
        this.eng.saveGlobal();
        sendOk(ex);
    }

    private void handleGear(HttpExchange ex) throws IOException {
        Map<String, String> b = readBody(ex);
        String act = b.getOrDefault("action", "");
        File gearFile = new File(this.eng.dataDir, "gear-packs.txt");
        if ("create".equals(act)) {
            RunnerSlot s = this.eng.findSlot(b.get("holderId"));
            if (s == null || !s.inGame()) {
                sendErr(ex, 400, "Acc giữ đồ phải đang ở trong game để quét trang bị");
                return;
            }
            String[] err = new String[1];
            GearPlan.Pack p;
            synchronized (this.eng.gear) {
                p = this.eng.gear.create(s.asGearAcc(this.eng), err);
                if (p != null) this.eng.gear.save(gearFile);
            }
            if (p == null) {
                String msg = (err[0] != null && !err[0].isEmpty()) ? ("Chưa tạo được gói: " + err[0]) : "Không tìm thấy trang bị hợp lệ trên nhân vật";
                sendErr(ex, 400, msg);
                return;
            }
            RunnerActions.updateFeatures(this.eng, new LinkedHashMap<>(), null);
        } else if ("remove".equals(act)) {
            int pid = parseInt(b.get("packId"), -1);
            synchronized (this.eng.gear) {
                this.eng.gear.remove(pid);
                this.eng.gear.save(gearFile);
            }
            RunnerActions.updateFeatures(this.eng, new LinkedHashMap<>(), null);
        } else if ("set_holder".equals(act)) {
            int pid = parseInt(b.get("packId"), -1);
            RunnerSlot s = this.eng.findSlot(b.get("holderId"));
            if (s != null) {
                boolean ok;
                synchronized (this.eng.gear) {
                    ok = this.eng.gear.setHolder(pid, s.asGearAcc(this.eng));
                    if (ok) this.eng.gear.save(gearFile);
                }
                if (!ok) {
                    sendErr(ex, 400, "Không đổi được: gói đang chuyển, hoặc acc đó đang giữ gói khác");
                    return;
                }
                RunnerActions.updateFeatures(this.eng, new LinkedHashMap<>(), null);
            }
        }
        sendOk(ex);
    }

    private void handleBag(HttpExchange ex) throws IOException {
        Map<String, String> q = queryParams(ex.getRequestURI());
        RunnerSlot s = this.eng.findSlot(q.get("id"));
        if (s == null) { sendErr(ex, 404, "Không tìm thấy acc"); return; }
        Map<String, Object> res = new LinkedHashMap<>();
        res.put("id", s.conf.id); res.put("user", s.conf.user); res.put("charName", s.charName());
        res.put("bagUsed", s.n("bagused")); res.put("bagMax", s.n("bagmax"));
        res.put("boxUsed", s.n("boxused")); res.put("boxMax", s.n("boxmax"));
        res.put("body", RunnerConfig.parseItemList(s.s("body")));
        res.put("bag", RunnerConfig.parseItemList(s.s("bag")));
        res.put("box", RunnerConfig.parseItemList(s.s("box")));
        res.put("gearBody", RunnerConfig.parseItemList(s.s("gearbody")));
        res.put("gearBag", RunnerConfig.parseItemList(s.s("gearbag")));
        sendJson(ex, 200, res);
    }

    private void handleLogs(HttpExchange ex) throws IOException {
        Map<String, String> q = queryParams(ex.getRequestURI());
        RunnerSlot s = this.eng.findSlot(q.get("id"));
        if (s == null) { sendErr(ex, 404, "Không tìm thấy acc"); return; }
        String text = s.acc != null ? s.acc.recentLog() : AccLog.of(s.conf.dir).text();
        Map<String, Object> res = new LinkedHashMap<>();
        res.put("id", s.conf.id); res.put("log", text != null ? text : "");
        sendJson(ex, 200, res);
    }

    private void handleLiveFrame(HttpExchange ex) throws IOException {
        Map<String, String> q = queryParams(ex.getRequestURI());
        RunnerSlot s = this.eng.findSlot(q.get("id"));
        if (s == null || s.acc == null) { ex.sendResponseHeaders(204, -1); ex.close(); return; }
        s.acc.viewedUntil = System.currentTimeMillis() + 2500L;
        if (s.acc.client != null) { try { s.acc.client.refresh(); } catch (Throwable ignored) {} }
        byte[] jpg = s.acc.jpegBytes(0.84f);
        if (jpg == null) { ex.sendResponseHeaders(204, -1); ex.close(); return; }
        ex.getResponseHeaders().set("Content-Type", "image/jpeg");
        ex.getResponseHeaders().set("Cache-Control", "no-store, no-cache, must-revalidate");
        ex.sendResponseHeaders(200, jpg.length);
        try (OutputStream os = ex.getResponseBody()) { os.write(jpg); }
    }

    private void handleLiveStream(HttpExchange ex) throws IOException {
        Map<String, String> q = queryParams(ex.getRequestURI());
        RunnerSlot s = this.eng.findSlot(q.get("id"));
        int fps = Math.max(4, Math.min(30, parseInt(q.get("fps"), 25)));
        long intervalMs = Math.max(33L, 1000L / fps);
        final RunnerAccount streamAcc = s != null ? s.acc : null;
        if (s == null || streamAcc == null) {
            ex.sendResponseHeaders(404, -1);
            ex.close();
            return;
        }
        long myTouch = System.currentTimeMillis() + 2500L;
        streamAcc.viewedUntil = myTouch;
        if (streamAcc.client != null) {
            try { streamAcc.client.refresh(); } catch (Throwable ignored) {}
        }
        ex.getResponseHeaders().set("Content-Type", "multipart/x-mixed-replace; boundary=frame");
        ex.getResponseHeaders().set("Cache-Control", "no-store, no-cache, must-revalidate");
        ex.sendResponseHeaders(200, 0);
        try (OutputStream os = ex.getResponseBody()) {
            long lastSerial = -1L;
            long lastSentAt = 0L;
            while (s.running() && s.acc == streamAcc) {
                myTouch = System.currentTimeMillis() + 2500L;
                streamAcc.viewedUntil = myTouch;
                long elapsed = System.currentTimeMillis() - lastSentAt;
                if (lastSentAt > 0L && elapsed < intervalMs) {
                    Thread.sleep(intervalMs - elapsed);
                }
                byte[] jpg = streamAcc.jpegBytes(0.85f);
                long nowMs = System.currentTimeMillis();
                if (jpg != null && (streamAcc.frameSerial != lastSerial || nowMs - lastSentAt >= 500L)) {
                    lastSerial = streamAcc.frameSerial;
                    lastSentAt = nowMs;
                    String head = "--frame\r\nContent-Type: image/jpeg\r\nContent-Length: " + jpg.length + "\r\n\r\n";
                    os.write(head.getBytes(StandardCharsets.US_ASCII));
                    os.write(jpg);
                    os.write("\r\n".getBytes(StandardCharsets.US_ASCII));
                    os.flush();
                }
                long waitMs = Math.max(10L, intervalMs - (System.currentTimeMillis() - lastSentAt));
                synchronized (streamAcc.frameLock) {
                    streamAcc.frameLock.wait(waitMs);
                }
            }
        } catch (Throwable ignored) {
        } finally {
            if (streamAcc.viewedUntil <= myTouch) {
                streamAcc.viewedUntil = 0L;
                streamAcc.dropFrame();
            }
        }
    }

    private void handleLiveInput(HttpExchange ex) throws IOException {
        Map<String, String> b = readBody(ex);
        RunnerSlot s = this.eng.findSlot(b.get("id"));
        RunnerActions.handleInput(s, b);
        sendOk(ex);
    }

    private void handleTrim(HttpExchange ex) throws IOException {
        this.eng.trimRam();
        Map<String, Object> res = new LinkedHashMap<>();
        res.put("ok", true);
        res.put("jvmHeapMb", nrojvm.bridge.Mem.liveHeapMb());
        res.put("jvmProcessMb", nrojvm.bridge.Mem.processMb());
        sendJson(ex, 200, res);
    }

    private static Map<String, String> readBody(HttpExchange ex) throws IOException {
        try (InputStream is = ex.getRequestBody()) {
            ByteArrayOutputStream baos = new ByteArrayOutputStream();
            byte[] buf = new byte[4096];
            int n;
            while ((n = is.read(buf)) > 0) baos.write(buf, 0, n);
            String raw = new String(baos.toByteArray(), StandardCharsets.UTF_8);
            return RunnerJson.parseFlatObject(raw);
        }
    }

    private static Map<String, String> queryParams(URI uri) {
        Map<String, String> map = new LinkedHashMap<>();
        String q = uri.getRawQuery();
        if (q == null || q.isEmpty()) return map;
        for (String pair : q.split("&")) {
            int idx = pair.indexOf('=');
            if (idx > 0) {
                try {
                    String k = URLDecoder.decode(pair.substring(0, idx), "UTF-8");
                    String v = URLDecoder.decode(pair.substring(idx + 1), "UTF-8");
                    map.put(k, v);
                } catch (Exception ignored) {}
            }
        }
        return map;
    }

    private static void sendOk(HttpExchange ex) throws IOException {
        Map<String, Object> m = new LinkedHashMap<>();
        m.put("ok", true);
        sendJson(ex, 200, m);
    }

    private static void sendErr(HttpExchange ex, int code, String msg) throws IOException {
        Map<String, Object> m = new LinkedHashMap<>();
        m.put("ok", false);
        m.put("error", msg);
        sendJson(ex, code, m);
    }

    private static void sendJson(HttpExchange ex, int code, Object payload) throws IOException {
        byte[] bytes = RunnerJson.encode(payload).getBytes(StandardCharsets.UTF_8);
        ex.getResponseHeaders().set("Content-Type", "application/json; charset=utf-8");
        ex.getResponseHeaders().set("Cache-Control", "no-store");
        ex.sendResponseHeaders(code, bytes.length);
        try (OutputStream os = ex.getResponseBody()) {
            os.write(bytes);
        }
    }

    private static int parseInt(String s, int def) {
        if (s == null) return def;
        try { return Integer.parseInt(s.trim()); } catch (Exception e) { return def; }
    }
}
