package nrojvm.host;

import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import nrojvm.bridge.Client;
import nrojvm.bridge.ImageCache;
import nrojvm.bridge.Mem;

public final class RunnerActions {
    private RunnerActions() {}

    public static synchronized RunnerSlot addPair(
            RunnerEngine eng, String mainUser, String mainPass,
            String subUser, String subPass, int server, String proxy, String note, boolean isGom) {
        List<AccConf> all = new ArrayList<>();
        int nextOrder = 0;
        for (RunnerSlot s : eng.slots) {
            all.add(s.conf);
            nextOrder = Math.max(nextOrder, s.conf.order + 1);
        }
        String mainId = AccConf.nextId(all, eng.dataDir);
        File mainDir = new File(eng.dataDir, mainId);
        AccConf mc = new AccConf(mainId, mainDir);
        mc.user = mainUser != null ? mainUser.trim() : "";
        mc.pass = mainPass != null ? mainPass : "";
        mc.server = server;
        mc.proxy = proxy != null ? proxy.trim() : "";
        mc.note = note != null ? note.trim() : "";
        mc.autostart = false;
        mc.order = nextOrder;
        if (isGom) {
            mc.cfg.put("windt.gom", "1");
        }
        mc.save();
        RunnerSlot mainSlot = new RunnerSlot(mc);
        eng.initWinDtSlot(mainSlot);
        eng.slots.add(mainSlot);
        all.add(mc);

        if (!isGom && subUser != null && !subUser.trim().isEmpty()) {
            linkSub(eng, all, mainSlot, subUser.trim(),
                    (subPass == null || subPass.isEmpty()) ? mc.pass : subPass,
                    server, mc.proxy);
        }
        return mainSlot;
    }

    public static synchronized RunnerSlot linkSub(
            RunnerEngine eng, List<AccConf> all, RunnerSlot mainSlot,
            String subUser, String subPass, int server, String proxy) {
        String prevSubId = mainSlot.conf.cfg("windt.phu", "");
        RunnerSlot existing = eng.findByUser(subUser);
        if (existing != null && !existing.isSub()) return null;
        if (existing != null && existing.isSub()) {
            if (!prevSubId.isEmpty() && !prevSubId.equals(existing.conf.id)) {
                RunnerConfig.unlinkOldSub(eng, mainSlot.conf.id, prevSubId);
            }
            if (subPass != null && !subPass.isEmpty()) existing.conf.pass = subPass;
            existing.conf.server = server;
            existing.conf.proxy = proxy != null ? proxy.trim() : "";
            existing.conf.cfg.put("dt.role", "1");
            existing.conf.cfg.put("dt.on", "1");
            existing.conf.cfg.put("windt.chinh", mainSlot.conf.id);
            existing.conf.save();
            existing.checked = true;
            if (existing.acc != null) {
                existing.acc.proxy = existing.conf.proxy;
                eng.pushProps(existing, existing.acc);
            }
            mainSlot.conf.cfg.put("windt.phu", existing.conf.id);
            mainSlot.conf.cfg.put("windt.f.phu", "1");
            mainSlot.conf.save();
            eng.initWinDtSlot(mainSlot);
            return existing;
        }
        RunnerConfig.unlinkOldSub(eng, mainSlot.conf.id, prevSubId);
        String subId = AccConf.nextId(all, eng.dataDir);
        File subDir = new File(eng.dataDir, subId);
        AccConf sc = new AccConf(subId, subDir);
        sc.user = subUser;
        sc.pass = subPass != null ? subPass : "";
        sc.server = server;
        sc.proxy = proxy != null ? proxy.trim() : "";
        sc.note = "Phụ mở DT cho " + mainSlot.conf.user;
        sc.autostart = false;
        int nextOrder = 0;
        for (RunnerSlot s : eng.slots) nextOrder = Math.max(nextOrder, s.conf.order + 1);
        sc.order = nextOrder;
        sc.cfg.put("dt.role", "1");
        sc.cfg.put("dt.on", "1");
        sc.cfg.put("windt.chinh", mainSlot.conf.id);
        sc.save();
        RunnerSlot subSlot = new RunnerSlot(sc);
        eng.initWinDtSlot(subSlot);
        eng.slots.add(subSlot);
        all.add(sc);

        mainSlot.conf.cfg.put("windt.phu", subId);
        mainSlot.conf.cfg.put("windt.f.phu", "1");
        mainSlot.conf.save();
        eng.initWinDtSlot(mainSlot);
        return subSlot;
    }

    public static synchronized int importBatch(RunnerEngine eng, String rawLines, int defServer, int proxyMode) {
        List<String> existingUsers = new ArrayList<>();
        for (RunnerSlot s : eng.slots) {
            if (s.conf.user != null && !s.conf.user.isEmpty()) {
                existingUsers.add(s.conf.user.toLowerCase());
            }
        }
        int mode = (proxyMode == 2) ? 2 : 1;
        WinDtLogic.Parsed parsed = WinDtLogic.parse(rawLines, defServer, mode, 1, existingUsers);
        int added = 0;
        for (WinDtLogic.Row r : parsed.rows) {
            if (!r.ok() || r.dup) continue;
            String px = r.proxy != null ? r.proxy : "";
            addPair(eng, r.main, r.pass, r.sub, r.subPass, r.server, px, r.note, false);
            added++;
        }
        return added;
    }

    public static synchronized boolean deleteSlot(RunnerEngine eng, String id) {
        RunnerSlot s = eng.findSlot(id);
        if (s == null) return false;
        removeSingleSlot(eng, s);
        if (s.isSub()) {
            for (RunnerSlot m : eng.slots) {
                if (id.equals(m.conf.cfg("windt.phu", ""))) {
                    eng.setCfg(m, "windt.phu", "");
                    eng.setCfg(m, "windt.f.phu", "0");
                    eng.setCfg(m, "dt.subfb", "0");
                }
            }
        } else {
            String subId = s.conf.cfg("windt.phu", "");
            if (!subId.isEmpty()) {
                boolean shared = false;
                for (RunnerSlot other : eng.slots) {
                    if (!other.isSub() && subId.equals(other.conf.cfg("windt.phu", ""))) {
                        shared = true;
                        break;
                    }
                }
                if (!shared) {
                    RunnerSlot sub = eng.findSlot(subId);
                    if (sub != null && sub.isSub()) removeSingleSlot(eng, sub);
                } else {
                    RunnerConfig.unlinkOldSub(eng, s.conf.id, subId);
                }
            }
        }
        return true;
    }

    private static void removeSingleSlot(RunnerEngine eng, RunnerSlot s) {
        String id = s.conf.id;
        eng.stop(s, true);
        eng.gom.removeGomSlot(id);
        eng.held.remove(id);
        eng.skipUntil.remove(id);
        eng.skipWhy.remove(id);
        eng.errSince.remove(id);
        eng.launchedAt.remove(id);
        eng.slots.remove(s);
        closeAccLog(s.conf.dir);
        deleteDir(s.conf.dir);
        if (s.conf.dir != null && s.conf.dir.exists()) {
            new File(s.conf.dir, "quanly.txt").delete();
            File dst = new File(s.conf.dir.getParentFile(), s.conf.dir.getName() + "-da-xoa-" + (System.currentTimeMillis() / 1000L));
            s.conf.dir.renameTo(dst);
        }
    }

    private static void closeAccLog(File dir) {
        if (dir == null) return;
        try {
            AccLog alog = AccLog.of(dir);
            java.lang.reflect.Field fOut = AccLog.class.getDeclaredField("out");
            fOut.setAccessible(true);
            java.io.PrintWriter pw = (java.io.PrintWriter) fOut.get(alog);
            if (pw != null) pw.close();
            fOut.set(alog, null);
            java.lang.reflect.Field fAll = AccLog.class.getDeclaredField("ALL");
            fAll.setAccessible(true);
            Map<?, ?> allMap = (Map<?, ?>) fAll.get(null);
            if (allMap != null) allMap.remove(dir.getAbsolutePath());
        } catch (Throwable ignored) {}
    }

    private static void deleteDir(File dir) {
        if (dir == null || !dir.exists()) return;
        File[] files = dir.listFiles();
        if (files != null) {
            for (File f : files) {
                if (f.isDirectory()) deleteDir(f);
                else f.delete();
            }
        }
        dir.delete();
    }

    public static synchronized void updateFeatures(RunnerEngine eng, Map<String, String> body, List<String> targetIds) {
        boolean applyGlobal = (targetIds == null || targetIds.isEmpty());
        for (String k : RunnerConfig.OPT_KEYS) {
            if (!body.containsKey(k)) continue;
            String val = body.get(k);
            if (applyGlobal) {
                eng.global.put(k, val);
            } else {
                for (String id : targetIds) {
                    RunnerSlot s = eng.findSlot(id);
                    if (s != null && !s.isSub() && !s.isGom()) {
                        eng.setCfg(s, k, val);
                    }
                }
            }
        }
        boolean capChanged = false;
        for (String gk : new String[]{"windt.threads", "windt.from", "windt.to", "windt.opt", "gap", "relaunch", "relaunchSec", "fps", "fpslevel", "gfx", "cap.on", "cap.key", "cap.url"}) {
            if (body.containsKey(gk)) {
                eng.global.put(gk, body.get(gk));
                if (gk.startsWith("cap.")) capChanged = true;
            }
        }
        eng.saveGlobal();
        if (capChanged) {
            eng.captcha.clearHold();
            String capOnVal = "0".equals(eng.global.getOrDefault("cap.on", "1").trim()) ? "0" : "1";
            for (RunnerSlot s : eng.slots) {
                if (s.acc != null) s.acc.props.put("nro.cap.on", capOnVal);
            }
        }
        for (RunnerSlot s : eng.slots) {
            if (s.isSub() || s.isGom()) continue;
            if (!applyGlobal && !targetIds.contains(s.conf.id)) continue;
            if (applyGlobal && "1".equals( body.getOrDefault("force_all", "0"))) {
                for (String k : RunnerConfig.OPT_KEYS) s.conf.cfg.remove(k);
            }
            Map<String, String> mc = RunnerConfig.buildMainCfg(eng.global, s.conf);
            for (Map.Entry<String, String> e : mc.entrySet()) {
                eng.setCfg(s, e.getKey(), e.getValue());
            }
            boolean nogd = eng.ab(s, "windt.f.nogd");
            eng.setCfg(s, "gear.on", (!nogd && eng.packFor(s)) ? "1" : "0");
            if (s.acc != null) eng.applyFpsAndGfx(s.acc);
        }
    }

    public static Map<String, Object> buildSnapshot(RunnerEngine eng) {
        Map<String, Object> root = new LinkedHashMap<>();
        root.put("today", RunnerConfig.dtToday());
        root.put("batchOn", eng.batchOn);
        root.put("batchText", eng.batchText);
        root.put("jvmHeapMb", Mem.liveHeapMb());
        root.put("jvmProcessMb", Mem.processMb());
        root.put("jvmCpu", Math.round(Mem.processCpu() * 10.0) / 10.0);
        root.put("imgCacheSize", ImageCache.size());
        root.put("imgCacheHits", ImageCache.hits.get());
        root.put("trims", Mem.trims);
        root.put("servers", Arrays.asList(AccConf.SERVERS));
        root.put("global", new LinkedHashMap<>(eng.global));
        root.put("captcha", eng.captcha.snapshot());

        List<Map<String, Object>> accList = new ArrayList<>();
        long[] totalBalls = new long[7];
        long totalGold = 0L;
        long totalGem = 0L;
        long totalRuby = 0L;
        int runningCount = 0;

        for (RunnerSlot s : eng.slots) {
            if (s.running()) runningCount++;
            Map<String, Object> m = new LinkedHashMap<>();
            m.put("id", s.conf.id);
            m.put("user", s.conf.user);
            m.put("charName", s.charName());
            m.put("server", s.conf.server);
            m.put("serverName", s.conf.serverName());
            String px = s.conf.proxy != null ? s.conf.proxy.trim() : "";
            m.put("proxy", px);
            m.put("proxyPlain", px.isEmpty() ? "" : WinDtLogic.proxyPlain(px));
            m.put("proxySocks", !px.isEmpty() && WinDtLogic.proxySocks(px));
            m.put("note", s.conf.note != null ? s.conf.note : "");
            m.put("role", s.isGom() ? "gom" : (s.isSub() ? "sub" : "main"));
            m.put("partnerId", s.conf.cfg(s.isSub() ? "windt.chinh" : "windt.phu", ""));
            RunnerSlot partner = eng.findSlot(s.conf.cfg(s.isSub() ? "windt.chinh" : "windt.phu", ""));
            m.put("partnerUser", partner != null ? partner.conf.user : "");
            m.put("partnerRunning", partner != null && partner.running());
            m.put("partnerPhase", partner != null ? statusOf(eng, partner) : "");
            m.put("running", s.running());
            m.put("queued", s.queued);
            m.put("inGame", s.inGame());
            m.put("checked", s.checked);
            m.put("status", statusOf(eng, s));
            m.put("runs", s.dtRunsToday());
            m.put("maxRuns", s.dtMaxRuns());
            m.put("dayDone", s.dtDayDone());
            m.put("stage", s.n("dtstage"));
            m.put("map", s.s("map"));
            m.put("zone", s.s("zone"));
            m.put("hp", s.n("hp"));
            m.put("hpmax", s.n("hpmax"));
            m.put("power", s.n("power"));
            m.put("sdgoc", s.n("sdgoc"));
            long gold = s.knownStat("gold", 2);
            long gem = s.knownStat("gem", 0);
            long ruby = s.knownStat("ruby", 1);
            m.put("gold", gold);
            m.put("gem", gem);
            m.put("ruby", ruby);
            m.put("bagUsed", s.knownStat("bagused", 3));
            m.put("bagMax", s.knownStat("bagmax", 4));
            m.put("boxUsed", s.knownStat("boxused", 5));
            m.put("boxMax", s.knownStat("boxmax", 6));
            long[] balls = s.dragonBalls();
            m.put("balls", balls);
            long ballSum = 0;
            for (int i = 0; i < 7; i++) {
                ballSum += balls[i];
                if (!s.isSub()) totalBalls[i] += balls[i];
            }
            m.put("ballTotal", ballSum);
            if (!s.isSub()) {
                totalGold += gold;
                totalGem += gem;
                totalRuby += ruby;
            }
            String gearTxt;
            synchronized (eng.gear) {
                String at = eng.gear.accText.get(s.conf.id);
                if (at != null && !at.isEmpty()) {
                    gearTxt = at;
                } else {
                    GearPlan.Pack held = eng.gear.heldBy(s.conf.id);
                    gearTxt = held != null ? (held.name + " (" + held.items.size() + " món)") : "";
                }
            }
            m.put("gearPack", gearTxt);
            m.put("epBusy", s.isGom() && eng.gom.isEpBusy(s));
            String warn = RunnerConfig.normalizeWarn(warnOf(eng, s), s.dtRunsToday());
            m.put("warn", warn);
            m.put("warnHint", RunnerConfig.warnHint(warn));
            Map<String, String> accOpts = new LinkedHashMap<>();
            for (String k : RunnerConfig.OPT_KEYS) {
                accOpts.put(k, RunnerConfig.av(eng.global, s.conf, k));
            }
            m.put("opts", accOpts);
            accList.add(m);
        }
        root.put("accounts", accList);
        root.put("runningCount", runningCount);

        Map<String, Object> totals = new LinkedHashMap<>();
        totals.put("balls", totalBalls);
        long grandBalls = 0;
        for (long b : totalBalls) grandBalls += b;
        totals.put("ballTotal", grandBalls);
        totals.put("gold", totalGold);
        totals.put("gem", totalGem);
        totals.put("ruby", totalRuby);
        root.put("totals", totals);

        List<Map<String, Object>> packs = new ArrayList<>();
        synchronized (eng.gear) {
            for (GearPlan.Pack p : eng.gear.packs) {
                Map<String, Object> pm = new LinkedHashMap<>();
                pm.put("id", p.id);
                pm.put("name", p.name);
                RunnerSlot hs = eng.findSlot(p.holder);
                String hText = hs != null ? (hs.conf.user + " (" + hs.charName() + ")") : (p.holder == null || p.holder.isEmpty() ? "(chưa rõ)" : p.holder);
                pm.put("holder", hText);
                pm.put("holderId", p.holder != null ? p.holder : "");
                pm.put("server", p.server);
                pm.put("gender", p.gender);
                pm.put("state", p.state != null ? p.state : "");
                pm.put("itemsText", p.itemsText());
                packs.add(pm);
            }
        }
        root.put("gearPacks", packs);
        return root;
    }

    private static String statusOf(RunnerEngine eng, RunnerSlot s) {
        String ft = (s.isGom() && s.running()) ? eng.gom.fullText(s.conf.id) : "";
        if (s.isGom()) {
            String epSt = eng.gom.epStatus(s.conf.id);
            if (epSt != null && !epSt.isEmpty()) return epSt + ft;
        }
        if (s.running()) {
            String sw = s.stateWord();
            String dtst = s.s("dtst"), gearst = s.s("gearst"), givest = s.s("givest");
            String msg = s.s("msg"), data = s.s("data");
            if (!"ONLINE".equals(sw)) {
                String detail = !msg.isEmpty() ? msg : data;
                return (detail.isEmpty() ? sw : (sw + ": " + detail)) + ft;
            }
            String capNote = RunnerCaptcha.activeNote(s.s("cap"));
            if (!capNote.isEmpty()) return "🔑 " + capNote + ft;
            if (!gearst.isEmpty()) return gearst + ft;
            if (!dtst.isEmpty()) return dtst + ft;
            if (!givest.isEmpty()) return givest + ft;
            if (!data.isEmpty()) return data + ft;
            if (!msg.isEmpty()) return msg + ft;
            return "Trong game" + ft;
        }
        if (s.queued) return "Chờ mở...";
        if (eng.held.contains(s.conf.id)) return "OFFLINE • Đã dừng tay";
        if (s.dtDayDone()) return "Đã xong hôm nay (" + s.dtRunsToday() + "/" + s.dtMaxRuns() + ")";
        String out;
        synchronized (eng.camp) { out = eng.camp.outOf(s.conf.id); }
        if (out != null && !out.isEmpty()) return out;
        return s.phase;
    }

    private static String warnOf(RunnerEngine eng, RunnerSlot s) {
        String noRoom;
        synchronized (eng.gear) { noRoom = eng.gear.noRoomOf(s.conf.id); }
        if (noRoom != null && !noRoom.isEmpty()) return "Đầy túi đồ: " + noRoom;
        String stop = s.conf.cfg("windt.stop", "");
        if (!stop.isEmpty() && stop.startsWith(RunnerConfig.dtToday() + "|")) {
            return stop.substring(RunnerConfig.dtToday().length() + 1);
        }
        if (!s.isSub() && !s.isGom()) {
            RunnerSlot sub = eng.findSlot(s.conf.cfg("windt.phu", ""));
            if (sub != null && sub.running() && sub.s("dtopen").startsWith("nogem")) {
                return "Tài khoản phụ không đủ ngọc xanh để mở hộ";
            }
        }
        Long skUntil = eng.skipUntil.get(s.conf.id);
        if (!s.running() && skUntil != null && System.currentTimeMillis() < skUntil) {
            String skWhy = eng.skipWhy.get(s.conf.id);
            return "Tạm bỏ qua: " + (skWhy != null && !skWhy.isEmpty() ? skWhy : "lỗi");
        }
        String out;
        synchronized (eng.camp) { out = eng.camp.outOf(s.conf.id); }
        if (out != null && !out.isEmpty()) return out;
        if (!s.isSub() && !s.isGom() && s.dtDayDone() && s.dtRunsToday() < s.dtMaxRuns()) {
            return "Dừng sớm, chưa đi đủ " + s.dtMaxRuns() + " lần";
        }
        return "";
    }

    public static void handleInput(RunnerSlot s, Map<String, String> body) {
        if (s == null || s.acc == null || s.acc.client == null) return;
        s.acc.viewedUntil = System.currentTimeMillis() + 3000L;
        Client c = s.acc.client;
        String type = body.getOrDefault("type", "");
        int x = parseInt(body.get("x"), 0);
        int y = parseInt(body.get("y"), 0);
        int key = parseInt(body.get("key"), 0);
        try {
            switch (type) {
                case "click":
                    c.pointerPressed(x, y);
                    Thread.sleep(35L);
                    c.pointerReleased(x, y);
                    break;
                case "down":
                    c.pointerPressed(x, y);
                    break;
                case "move":
                    c.pointerDragged(x, y);
                    break;
                case "up":
                    c.pointerReleased(x, y);
                    break;
                case "key":
                    c.keyPressed(key);
                    Thread.sleep(35L);
                    c.keyReleased(key);
                    break;
                case "keydown":
                    c.keyPressed(key);
                    break;
                case "keyup":
                    c.keyReleased(key);
                    break;
                case "text":
                    String txt = body.getOrDefault("text", "");
                    for (int i = 0; i < txt.length(); i++) {
                        int ch = txt.charAt(i);
                        c.keyPressed(ch);
                        Thread.sleep(20L);
                        c.keyReleased(ch);
                    }
                    break;
            }
        } catch (Throwable ignored) {}
    }

    private static int parseInt(String s, int def) {
        if (s == null) return def;
        try { return Integer.parseInt(s.trim()); } catch (Exception e) { return def; }
    }
}
