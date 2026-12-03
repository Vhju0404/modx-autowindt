package nrojvm.host;

import java.io.File;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.LinkedBlockingQueue;
import nrojvm.bridge.Client;
import nrojvm.bridge.ImageCache;
import nrojvm.bridge.Mem;
import nrojvm.bridge.Trim;

public final class RunnerEngine {
    public final File dataDir;
    public final File sharedDir;
    public final URL[] gameUrls;
    public final String midletClass;
    public final int screenW;
    public final int screenH;
    public final List<RunnerSlot> slots = new CopyOnWriteArrayList<>();
    public final Map<String, String> global = Collections.synchronizedMap(new LinkedHashMap<>());
    private final LinkedBlockingQueue<RunnerSlot> launchQueue = new LinkedBlockingQueue<>();
    private volatile long lastLaunchAt = 0L;
    public final CampDispatch camp = new CampDispatch();
    public final GearPlan gear = new GearPlan();
    public final RunnerGom gom = new RunnerGom();
    public final RunnerCaptcha captcha;
    public volatile boolean batchOn = false;
    public volatile String batchDay = "";
    public volatile String batchText = "";
    public final Map<String, Long> skipUntil = new ConcurrentHashMap<>();
    public final Map<String, String> skipWhy = new ConcurrentHashMap<>();
    public final Map<String, Long> errSince = new ConcurrentHashMap<>();
    public final Map<String, Long> launchedAt = new ConcurrentHashMap<>();
    public final Set<String> held = ConcurrentHashMap.newKeySet();

    public RunnerEngine(File dataDir, URL[] gameUrls, String midletClass, int screenW, int screenH) {
        this(dataDir, gameUrls, midletClass, screenW, screenH, 20285);
    }

    public RunnerEngine(File dataDir, URL[] gameUrls, String midletClass, int screenW, int screenH, int goPort) {
        this.dataDir = dataDir;
        this.sharedDir = new File(dataDir, "shared");
        this.gameUrls = gameUrls;
        this.midletClass = midletClass;
        this.screenW = screenW;
        this.screenH = screenH;
        this.captcha = new RunnerCaptcha(goPort);
        this.dataDir.mkdirs();
        this.sharedDir.mkdirs();
        this.camp.onChainFail = this::onSubChainFail;
        loadGlobal();
        this.gear.load(new File(this.dataDir, "gear-packs.txt"));
        loadSlots();
        startLoops();
    }

    private File globalFile() { return new File(this.dataDir, "quanly-chung.txt"); }

    public synchronized void loadGlobal() {
        String[][] base = {
            {"gap", "4"}, {"shared", "1"}, {"relaunch", "1"}, {"relaunchSec", "10"},
            {"autorun", "1"}, {"mask", "0"}, {"sleepopen", "1"}, {"fps", "0"},
            {"fpslevel", "0"}, {"gfx", "0"}, {"windt.gom.auto", "1"},
            {"windt.gom.ep", "7,6,5,4,3,2"}, {"windt.gom.n", "7:300,6:300,5:300,4:300,3:300,2:300"}
        };
        for (String[] kv : base) this.global.put(kv[0], kv[1]);
        for (Map.Entry<String, String> e : RunnerConfig.DEF.entrySet()) {
            this.global.putIfAbsent(e.getKey(), e.getValue());
        }
        File f = globalFile();
        if (f.isFile()) {
            try {
                for (String line : Files.readAllLines(f.toPath(), StandardCharsets.UTF_8)) {
                    int idx = line.indexOf('=');
                    if (idx <= 0 || line.startsWith("#")) continue;
                    this.global.put(line.substring(0, idx).trim(), line.substring(idx + 1).trim());
                }
            } catch (Exception ignored) {}
        } else {
            saveGlobal();
        }
        this.batchOn = "1".equals(this.global.getOrDefault("windt.auto", "0"));
    }

    public synchronized void saveGlobal() {
        StringBuilder sb = new StringBuilder("# Cai dat chung Auto Win DT\n");
        for (Map.Entry<String, String> e : this.global.entrySet()) {
            sb.append(e.getKey()).append('=').append(e.getValue()).append('\n');
        }
        try {
            Files.write(globalFile().toPath(), sb.toString().getBytes(StandardCharsets.UTF_8));
        } catch (Exception ignored) {}
    }

    public synchronized void loadSlots() {
        this.slots.clear();
        for (AccConf c : AccConf.loadAll(this.dataDir)) {
            RunnerSlot s = new RunnerSlot(c);
            initWinDtSlot(s);
            this.slots.add(s);
            if (!this.batchOn && c.autostart && !s.isSub()) startSlot(s, false);
        }
    }

    public void initWinDtSlot(RunnerSlot s) {
        AccConf c = s.conf;
        String savedCnt = c.cfg("windt.count", "");
        if (!savedCnt.isEmpty()) s.pbMem.put("nro.dt.count", savedCnt);
        String today = RunnerConfig.dtToday();
        if (today.equals(c.cfg("windt.done", ""))) s.dtDone = today;
        if (s.isGom()) { s.checked = c.autostart; RunnerGom.initGomCfg(c); return; }
        if (s.isSub()) {
            s.checked = true;
            c.cfg.put("dt.on", "1");
            c.cfg.put("dt.role", "1");
            c.save();
            return;
        }
        s.checked = c.autostart;
        c.cfg.put("dt.on", "1");
        c.cfg.put("dt.role", "0");
        c.cfg.put("dt.pick", "1");
        c.cfg.put("dt.end", "2");
        c.cfg.putAll(RunnerConfig.buildMainCfg(this.global, c));
        c.cfg.put("gear.on", (!ab(s, "windt.f.nogd") && packFor(s)) ? "1" : "0");
        c.save();
    }

    public boolean packFor(RunnerSlot s) {
        if (s == null) return false;
        synchronized (this.gear) {
            if (this.gear.heldBy(s.conf.id) != null) return true;
            if (this.gear.packs.isEmpty()) return false;
            GearPlan.Acc ga = s.asGearAcc(this);
            String sv = ga.server().trim();
            int g = ga.gender();
            for (GearPlan.Pack p : this.gear.packs) {
                String psv = p.server != null ? p.server.trim() : "";
                if (!psv.isEmpty() && !sv.isEmpty() && !DailyDispatch.sameServer(sv, psv)) continue;
                if (p.gender >= 0 && p.gender <= 2 && g >= 0 && g != p.gender) continue;
                return true;
            }
            return false;
        }
    }

    public void clearStop(RunnerSlot s) {
        if (s == null) return;
        setCfg(s, "windt.stop", "");
        setCfg(s, "windt.done", "");
        s.dtDone = "";
        this.held.remove(s.conf.id);
        this.skipUntil.remove(s.conf.id);
        this.skipWhy.remove(s.conf.id);
        this.errSince.remove(s.conf.id);
        synchronized (this.gear) { this.gear.clearNoRoom(s.conf.id); }
    }

    public boolean gearBusy(RunnerSlot s) {
        if (s == null) return false;
        RunnerAccount a = s.acc;
        if (a != null) {
            if ("1".equals(a.props.get("nro.gear.hold"))) return true;
            String give = a.props.get("nro.gear.give"), take = a.props.get("nro.gear.take");
            if ((give != null && !give.isEmpty()) || (take != null && !take.isEmpty())) return true;
        }
        String id = s.conf.id;
        synchronized (this.gear) {
            for (GearPlan.Pack p : this.gear.packs) {
                if (p.move != null && (id.equals(p.move.from) || id.equals(p.move.to))) return true;
            }
        }
        return false;
    }

    public boolean ab(RunnerSlot s, String key) {
        return RunnerConfig.ab(this.global, s != null ? s.conf : null, key);
    }

    public int gi(String key) { return RunnerConfig.ai(this.global, null, key); }

    public RunnerSlot findSlot(String id) {
        if (id == null || id.isEmpty()) return null;
        for (RunnerSlot s : this.slots) if (id.equals(s.conf.id)) return s;
        return null;
    }

    public RunnerSlot findByUser(String user) {
        if (user == null || user.trim().isEmpty()) return null;
        String u = user.trim();
        for (RunnerSlot s : this.slots) if (u.equalsIgnoreCase(s.conf.user)) return s;
        return null;
    }

    public synchronized void setCfg(RunnerSlot s, String key, String val) {
        if (s == null) return;
        if (val == null) val = "";
        if (!val.equals(s.conf.cfg.get(key))) { s.conf.cfg.put(key, val); s.conf.save(); }
        RunnerAccount a = s.acc;
        if (a != null) a.props.put("nro." + key, val);
    }

    public void cmd(RunnerSlot s, String... args) {
        RunnerAccount a = s != null ? s.acc : null;
        Client c = a != null ? a.client : null;
        if (c != null) try { c.call("cmd", args); } catch (Throwable ignored) {}
    }

    public void logSlot(RunnerSlot s, String msg) {
        if (s == null) return;
        RunnerAccount a = s.acc;
        if (a != null) a.log(msg);
        else {
            String ts = new java.text.SimpleDateFormat("HH:mm:ss.SSS").format(new java.util.Date());
            AccLog.of(s.conf.dir).add(ts + " [" + s.conf.id + "] " + msg);
        }
    }

    public void startSlot(RunnerSlot s, boolean nowMode) {
        if (s == null) return;
        clearStop(s);
        s.dtParked = false;
        String subId = s.conf.cfg("windt.phu", "");
        boolean retried;
        synchronized (this.camp) { retried = this.camp.retry(s.conf.id, subId); }
        if (retried) logSlot(s, "Doanh trại: xóa lịch sử lỗi cũ của acc phụ, thử mở lại từ đầu");
        setCfg(s, "auto.run", "1");
        if (nowMode) startNow(s);
        else queueStart(s);
        startSub(s);
        synchronized (this.gear) {
            if (!s.isSub() && !s.isGom() && !ab(s, "windt.f.nogd") && packFor(s) && this.gear.heldBy(s.conf.id) == null) {
                this.gear.want(s.conf.id, System.currentTimeMillis());
            }
        }
    }

    public void startSub(RunnerSlot main) {
        if (main == null || main.isSub() || main.isGom()) return;
        RunnerSlot sub = findSlot(main.conf.cfg("windt.phu", ""));
        if (sub == null || !sub.isSub()) return;
        sub.checked = true;
        if (sub.running() || sub.queued) return;
        setCfg(sub, "auto.run", "1");
        queueStart(sub);
    }

    public void queueStart(RunnerSlot s) {
        if (s == null || s.running() || s.queued) return;
        s.dtParked = false;
        s.wantRunning = true;
        s.checked = true;
        s.queued = true;
        s.phase = "Chờ mở...";
        if (!s.conf.autostart) { s.conf.autostart = true; s.conf.save(); }
        this.launchQueue.offer(s);
    }

    public void startNow(RunnerSlot s) {
        if (s == null || s.running()) return;
        s.queued = false;
        s.wantRunning = true;
        s.checked = true;
        s.dtParked = false;
        AccConf c = s.conf;
        c.autostart = true;
        RunnerAccount a = new RunnerAccount(c.id, c.dir, this.sharedDir, this.screenW, this.screenH);
        a.props.put("MIDlet-Name", "game");
        a.props.put("MIDlet-Version", "1.0");
        a.props.put("Nro-Title", "ModX-HTeam AutoWinDT");
        if ("1".equals(this.global.getOrDefault("shared", "1"))) {
            a.props.put("nrojvm.sharedStores", "vjNR*,vjx*,vjRes*,vj1*,vjImage*");
        }
        a.proxy = "0".equals(c.cfg.get("proxy.on")) ? "" : (c.proxy != null ? c.proxy.trim() : "");
        c.cfg.put("auto.run", "1");
        c.save();
        pushProps(s, a);
        applyFpsAndGfx(a);
        a.sleeping = true;
        a.visible = false;
        s.sleeping = true;
        s.cfgSaved = ""; s.dropAdded = ""; s.dropDeled = "";
        s.st = Collections.emptyMap();
        s.acc = a;
        s.phase = "Đang mở...";
        try {
            a.start(this.gameUrls, this.midletClass);
            s.phase = "Đang chạy";
        } catch (Exception e) {
            s.phase = "Lỗi mở: " + e.getMessage();
            a.exited(e.getMessage());
        }
    }

    public void pushProps(RunnerSlot s, RunnerAccount a) {
        if (a == null || s == null) return;
        AccConf c = s.conf;
        a.props.put("nro.login.user", c.user != null ? c.user : "");
        a.props.put("nro.login.pass", c.pass != null ? c.pass : "");
        a.props.put("nro.login.server", String.valueOf(c.server));
        a.props.put("nro.notice.close", "1");
        a.props.put("nro.cap.on", "0".equals(this.global.getOrDefault("cap.on", "1").trim()) ? "0" : "1");
        for (Map.Entry<String, String> e : c.cfg.entrySet()) {
            a.props.put("nro." + e.getKey(), e.getValue() != null ? e.getValue() : "");
        }
        for (Map.Entry<String, String> e : s.pbMem.entrySet()) {
            a.props.put(e.getKey(), e.getValue());
        }
        if (!s.dtDone.isEmpty()) {
            a.props.put("nro.dt.doneday", s.dtDone);
        }
    }

    public void applyFpsAndGfx(RunnerAccount a) {
        if (a == null) return;
        boolean opt = "1".equals(this.global.getOrDefault("windt.opt", "0"));
        boolean fpsOn = "1".equals(this.global.getOrDefault("fps", "0"));
        int lvl = 0;
        try { lvl = Integer.parseInt(this.global.getOrDefault("fpslevel", "0").trim()); } catch (Exception ignored) {}
        lvl = Math.max(0, Math.min(3, lvl));
        int paintEvery = fpsOn ? new int[]{2, 3, 4, 6}[lvl] : 1;
        if (opt && paintEvery < 4) paintEvery = 4;
        String tickMs = (fpsOn && lvl >= 2) ? (lvl == 2 ? "40" : "50") : "33";
        a.props.put("Nro-PaintEvery", String.valueOf(paintEvery));
        a.props.put("Nro-TickMs", tickMs);
        int gfx = 0;
        try { gfx = Integer.parseInt(this.global.getOrDefault("gfx", "0").trim()); } catch (Exception ignored) {}
        a.props.put("nro.gfx", String.valueOf(Math.max(0, Math.min(2, gfx))));
    }

    public void stop(RunnerSlot s, boolean clearAutostart) {
        if (s == null) return;
        s.wantRunning = false;
        s.queued = false;
        this.launchQueue.remove(s);
        if (clearAutostart) {
            s.dtParked = false;
            s.checked = false;
            s.restartAt = 0L;
            if (s.conf.autostart) { s.conf.autostart = false; s.conf.save(); }
            if (s.isGom()) this.gom.stopEpManual(s, this, "bấm Dừng acc");
            if (!s.isSub() && !s.isGom()) {
                RunnerSlot sub = findSlot(s.conf.cfg("windt.phu", ""));
                if (sub != null && sub.isSub() && (sub.running() || sub.queued)) stop(sub, false);
            }
        }
        RunnerAccount a = s.acc;
        s.acc = null;
        s.st = Collections.emptyMap();
        if (a == null) { s.phase = "Chưa chạy"; return; }
        s.phase = "Đã tắt";
        a.stop();
    }

    private void startLoops() {
        Thread t = new Thread(() -> {
            while (true) {
                try {
                    tickOnce(System.currentTimeMillis());
                    Thread.sleep(300L);
                } catch (Throwable ignored) {}
            }
        }, "windt-engine-loop");
        t.setDaemon(true);
        t.start();
    }

    private void tickOnce(long now) {
        long gapMs = Math.max(1, gi("gap")) * 1000L;
        if (!this.launchQueue.isEmpty() && now - this.lastLaunchAt >= gapMs) {
            while (!this.launchQueue.isEmpty()) {
                RunnerSlot next = this.launchQueue.poll();
                if (next != null && next.queued && !next.running()) {
                    this.lastLaunchAt = now;
                    startNow(next);
                    break;
                }
            }
        }
        int visibleCnt = 0;
        for (RunnerSlot s : this.slots) {
            pollSlot(s, now);
            if (s.acc != null && s.acc.visible()) visibleCnt++;
        }
        Mem.allIdle = (visibleCnt == 0);
        List<CampDispatch.Acc> campList = new ArrayList<>(this.slots.size());
        List<GearPlan.Acc> gearList = new ArrayList<>(this.slots.size());
        for (RunnerSlot s : this.slots) {
            campList.add(s.asCampAcc(this));
            gearList.add(s.asGearAcc(this));
        }
        synchronized (this.camp) { this.camp.tick(now, campList); }
        synchronized (this.gear) {
            this.gear.tick(now, gearList, RunnerConfig.dtToday());
            if (this.gear.dirty) this.gear.save(new File(this.dataDir, "gear-packs.txt"));
        }
        this.gom.tick(now, this.slots, this);
        RunnerBatch.tick(this, now);
        this.captcha.tick(this, now);
    }

    private static final int[] RESTART_H = {0, 1, 2, 4, 6, 12, 24};

    private int restartHours() {
        int v = gi("restart");
        return (v >= 0 && v < RESTART_H.length) ? RESTART_H[v] : Math.max(0, v);
    }

    private boolean isWindtBusy(RunnerSlot s) {
        return s.n("dtstage") > 0L || s.gomBusy || gearBusy(s) || "1".equals(s.s("dtgo"));
    }

    private void pollSlot(RunnerSlot s, long now) {
        RunnerAccount a = s.acc;
        if (a == null) {
            if (s.wantRunning && !s.queued && s.restartAt > 0L && now >= s.restartAt) {
                s.restartAt = 0L;
                queueStart(s);
            }
            return;
        }
        a.dropFrame();
        if (a.exitReason != null) {
            s.acc = null;
            s.st = Collections.emptyMap();
            s.phase = "Đã thoát: " + a.exitReason;
            if (s.wantRunning && "1".equals(this.global.getOrDefault("relaunch", "1"))) {
                s.restartAt = now + Math.max(3, gi("relaunchSec")) * 1000L;
            }
            return;
        }
        int rh = restartHours();
        if (rh > 0 && a.startedAt > 0L && now - a.startedAt > rh * 3600000L && !isWindtBusy(s)) {
            a.log("Mở lại game: định kỳ mỗi " + rh + " giờ");
            stop(s, false);
            s.wantRunning = true;
            s.restartAt = now + 4000L;
            return;
        }
        Client c = a.client;
        if (c == null) return;
        try {
            String raw = c.call("status", null);
            if (raw != null && !raw.isEmpty()) {
                Map<String, String> map = new LinkedHashMap<>();
                for (String line : raw.split("\n")) {
                    int idx = line.indexOf('=');
                    if (idx > 0) map.put(line.substring(0, idx).trim(), line.substring(idx + 1).trim());
                }
                s.st = map;
                RunnerConfig.syncSlotRuntime(this, s, map);
                s.updateInventoryCache();
            }
        } catch (Throwable ignored) {}
    }

    public void shutdown() {
        this.captcha.shutdown();
        for (RunnerSlot s : this.slots) {
            if (s.running() || s.queued) stop(s, false);
        }
    }

    private void onSubChainFail(String mainId, String reason) {
        RunnerSlot s = findSlot(mainId);
        if (s == null || s.isSub() || !ab(s, "windt.f.phu")) return;
        setCfg(s, "windt.f.phu", "0");
        for (Map.Entry<String, String> e : RunnerConfig.buildMainCfg(this.global, s.conf).entrySet()) {
            setCfg(s, e.getKey(), e.getValue());
        }
        logSlot(s, RunnerConfig.formatSubChainFail(reason));
    }

    public void trimRam() {
        ImageCache.purge();
        Mem.gcNow();
        if (Trim.now()) Mem.trims++;
    }
}
