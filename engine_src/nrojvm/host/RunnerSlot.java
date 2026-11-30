package nrojvm.host;

import java.util.Collections;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

public final class RunnerSlot {
    public final AccConf conf;
    public volatile RunnerAccount acc;
    public volatile Map<String, String> st = Collections.emptyMap();
    public final Map<String, String> pbMem = new ConcurrentHashMap<>();
    public volatile String cfgSaved = "";
    public volatile String dropAdded = "";
    public volatile String dropDeled = "";
    public volatile boolean checked = false;
    public volatile String phase = "Chưa chạy";
    public volatile boolean queued = false;
    public volatile boolean wantRunning = false;
    public volatile boolean sleeping = true;
    public volatile long restartAt = 0L;
    public volatile String dtDone = "";
    public volatile boolean dtParked = false;
    public volatile boolean gomBusy = false;

    public RunnerSlot(AccConf conf) {
        this.conf = conf;
    }

    public boolean running() {
        RunnerAccount a = this.acc;
        return a != null && a.exitReason == null;
    }

    public String s(String key) {
        String v = this.st.get(key);
        return v != null ? v : "";
    }

    public long n(String key) {
        String v = s(key).trim();
        if (v.isEmpty()) return 0L;
        try { return Long.parseLong(v); } catch (Exception e) { return 0L; }
    }

    public boolean inGame() {
        String code = s("st");
        return running() && ("in".equals(code) || "dead".equals(code) || "fly".equals(code));
    }

    public String stateWord() {
        if (!running()) {
            if (this.queued || (this.wantRunning && this.restartAt > 0L)) return "CHỜ MỞ";
            if (this.dtParked) return "BOT NGHỈ";
            return "OFFLINE";
        }
        String code = s("st");
        if ("in".equals(code) || "dead".equals(code) || "fly".equals(code)) return "ONLINE";
        if ("badpass".equals(code)) return "SAI MK";
        if ("locked".equals(code)) return "BỊ KHOÁ";
        if ("blocked".equals(code)) {
            RunnerAccount a = this.acc;
            return (a != null && a.proxy != null && !a.proxy.isEmpty()) ? "PROXY LỖI" : "IP BỊ CHẶN";
        }
        if ("off".equals(code)) return "ĐÃ THOÁT";
        return "LOGIN";
    }

    public String charName() {
        String n = s("name");
        if (!n.isEmpty()) return n;
        if (this.conf.charName != null && !this.conf.charName.isEmpty()) return this.conf.charName;
        return this.conf.user != null ? this.conf.user : this.conf.id;
    }

    public boolean isSub() {
        return "1".equals(this.conf.cfg("dt.role", "0").trim());
    }

    public boolean isGom() {
        return "1".equals(this.conf.cfg("windt.gom", "0").trim());
    }

    public int dtMaxRuns() {
        String m = s("dtmax").trim();
        if (m.isEmpty()) {
            if ("1".equals(this.conf.cfg("dt.finish", "0").trim())) return 1;
            m = this.conf.cfg("dt.runs", "3").trim();
        }
        try {
            return Math.max(1, Math.min(3, Integer.parseInt(m)));
        } catch (Exception e) {
            return 3;
        }
    }

    public boolean dtDayDone() {
        if ("1".equals(s("dtday"))) return true;
        String today = RunnerConfig.dtToday();
        if (!this.dtDone.isEmpty() && this.dtDone.equals(today)) return true;
        String savedDone = this.conf.cfg("windt.done", "").trim();
        return !savedDone.isEmpty() && savedDone.equals(today);
    }

    public int dtRunsToday() {
        String today = RunnerConfig.dtToday();
        String dtDate = s("dtdate");
        String dtRuns = s("dtruns").trim();
        if (!dtRuns.isEmpty() && (dtDate.isEmpty() || dtDate.equals(today)) && running()) {
            try { return Math.max(0, Integer.parseInt(dtRuns)); } catch (Exception ignored) {}
        }
        String cnt = this.pbMem.getOrDefault("nro.dt.count", this.conf.cfg("windt.count", "")).trim();
        if (!cnt.isEmpty()) {
            String[] p = cnt.split("\\|", -1);
            if (p.length >= 2 && today.equals(p[0].trim())) {
                try { return Math.max(0, Integer.parseInt(p[1].trim())); } catch (Exception ignored) {}
            }
        }
        return 0;
    }

    public long[] dragonBalls() {
        updateInventoryCache();
        long[] bagB = loadBallsKey("windt.nr.bag");
        long[] boxB = loadBallsKey("windt.nr.box");
        long[] Legacy = loadBallsKey("windt.nr.balls");
        long[] out = new long[7];
        boolean hasNew = this.conf.cfg.containsKey("windt.nr.bag") || this.conf.cfg.containsKey("windt.nr.box");
        for (int i = 0; i < 7; i++) {
            out[i] = hasNew ? (bagB[i] + boxB[i]) : Legacy[i];
        }
        return out;
    }

    public void updateInventoryCache() {
        if (!inGame() || n("bagmax") <= 0L) return;
        boolean dirty = false;
        long[] bagC = RunnerConfig.countDragonBalls(s("bag"), "");
        String bagStr = joinLongs(bagC);
        if (!bagStr.equals(this.conf.cfg("windt.nr.bag", ""))) {
            this.conf.cfg.put("windt.nr.bag", bagStr);
            dirty = true;
        }
        if (n("boxmax") > 0L) {
            long[] boxC = RunnerConfig.countDragonBalls(s("box"), "");
            String boxStr = joinLongs(boxC);
            if (!boxStr.equals(this.conf.cfg("windt.nr.box", ""))) {
                this.conf.cfg.put("windt.nr.box", boxStr);
                dirty = true;
            }
        }
        long boxU = n("boxmax") > 0L ? n("boxused") : cachedStat(5);
        long boxM = n("boxmax") > 0L ? n("boxmax") : cachedStat(6);
        String info = n("gem") + "|" + n("ruby") + "|" + n("gold") + "|"
                + n("bagused") + "|" + n("bagmax") + "|" + boxU + "|" + boxM;
        if (!info.equals(this.conf.cfg("windt.nr.info", ""))) {
            this.conf.cfg.put("windt.nr.info", info);
            dirty = true;
        }
        if (dirty) this.conf.save();
    }

    public long knownStat(String liveKey, int idx) {
        if (inGame() && n("bagmax") > 0L) {
            if (("boxused".equals(liveKey) || "boxmax".equals(liveKey)) && n("boxmax") <= 0L) {
                return cachedStat(idx);
            }
            return n(liveKey);
        }
        return cachedStat(idx);
    }

    private long cachedStat(int idx) {
        String raw = this.conf.cfg("windt.nr.info", "");
        if (raw.isEmpty()) return 0L;
        String[] p = raw.split("\\|", -1);
        if (idx < 0 || idx >= p.length) return 0L;
        try { return Math.max(0L, Long.parseLong(p[idx].trim())); } catch (Exception e) { return 0L; }
    }

    private static String joinLongs(long[] c) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < 7; i++) {
            if (i > 0) sb.append(',');
            sb.append(c[i]);
        }
        return sb.toString();
    }

    private long[] loadBallsKey(String key) {
        long[] c = new long[7];
        String raw = this.conf.cfg(key, "");
        if (raw.isEmpty()) return c;
        String[] p = raw.split(",");
        for (int i = 0; i < Math.min(7, p.length); i++) {
            try { c[i] = Math.max(0L, Long.parseLong(p[i].trim())); } catch (Exception ignored) {}
        }
        return c;
    }

    public CampDispatch.Acc asCampAcc(final RunnerEngine engine) {
        final RunnerSlot s = this;
        return new CampDispatch.Acc() {
            @Override public String key() { return s.conf.id; }
            @Override public String name() { return s.charName(); }
            @Override public int charId() { return (int) s.n("cid"); }
            @Override public String server() {
                String sv = s.s("server");
                if (!sv.isEmpty()) return sv;
                return s.conf.server >= 0 ? s.conf.serverName() : "";
            }
            @Override public boolean online() { return s.inGame(); }
            @Override public boolean dtOn() { return s.conf.on("dt.on", false) || "1".equals(s.conf.cfg("dt.role", "0").trim()); }
            @Override public int role() { return s.isSub() ? 1 : 0; }
            @Override public boolean pending() { return "1".equals(s.s("dtgo")); }
            @Override public boolean checked() { return s.checked; }
            @Override public boolean running() { return s.running() || s.queued; }
            private String[] mem() {
                return s.conf.cfg("dt.botmem", "").split("\\|", -1);
            }
            @Override public String memClan() { return mem()[0].trim(); }
            @Override public String memServer() {
                String[] p = mem();
                return p.length > 1 ? p[1].trim() : "";
            }
            @Override public void remember(String clan, String sv) {
                String c = (clan == null || clan.trim().isEmpty()) ? memClan() : clan.replace('|', ' ').trim();
                String v = (sv == null || sv.trim().isEmpty()) ? memServer() : sv.replace('|', ' ').trim();
                if (!c.isEmpty() || !v.isEmpty()) {
                    engine.setCfg(s, "dt.botmem", c + "|" + v);
                }
            }
            @Override public void launch() { engine.queueStart(s); }
            @Override public void park() {
                if (s.running() || s.queued) engine.stop(s, false);
                s.queued = false;
                s.dtParked = true;
            }
            @Override public int maxRuns() { return s.dtMaxRuns(); }
            @Override public boolean dayDone() { return s.dtDayDone(); }
            @Override public int runs() { return s.dtRunsToday(); }
            @Override public boolean inCamp() { return s.n("dtstage") > 0L; }
            @Override public String need() { return s.s("dtneed"); }
            @Override public String spot() { return s.s("dtspot"); }
            @Override public String clan() { return s.s("dtclan"); }
            @Override public boolean ready() { return "1".equals(s.s("dtready")); }
            private void prop(String k, String v) {
                RunnerAccount a = s.acc;
                if (a == null) return;
                String val = v == null ? "" : v;
                if (!val.equals(a.props.getOrDefault(k, ""))) a.props.put(k, val);
            }
            @Override public void setPeer(String p) { prop("nro.dt.peer", p); }
            @Override public void setGo(String g) { prop("nro.dt.go", g); }
            @Override public void log(String msg) { engine.logSlot(s, msg); }
            @Override public String partner() {
                return s.conf.cfg(role() == 1 ? "windt.chinh" : "windt.phu", "").trim();
            }
            @Override public String partner2() {
                return role() == 1 ? "" : s.conf.cfg("dt.bot", "").trim();
            }
            @Override public String subOpen() { return s.s("dtsubopen"); }
            @Override public String openState() { return s.s("dtopen"); }
            @Override public void setPeerState(String st) { prop("nro.dt.peerst", st); }
        };
    }

    public GearPlan.Acc asGearAcc(final RunnerEngine engine) {
        final RunnerSlot s = this;
        return new GearPlan.Acc() {
            @Override public String key() { return s.conf.id; }
            @Override public String name() { return s.charName(); }
            @Override public int charId() { return (int) s.n("cid"); }
            @Override public String server() {
                String sv = s.s("server");
                if (!sv.isEmpty()) return sv;
                return s.conf.server >= 0 ? s.conf.serverName() : "";
            }
            @Override public boolean inGame() { return s.inGame(); }
            @Override public boolean running() { return s.running() || s.queued; }
            @Override public boolean checked() { return s.checked; }
            @Override public boolean rotation() {
                return s.conf.on("gear.on", false) && s.conf.on("dt.on", false) && !"1".equals(s.conf.cfg("dt.role", "0").trim());
            }
            @Override public boolean dayDone() { return s.dtDayDone(); }
            @Override public int runs() { return s.dtRunsToday(); }
            @Override public int maxRuns() { return s.dtMaxRuns(); }
            @Override public int gender() {
                String g = s.s("gender").trim();
                if (g.isEmpty()) return -1;
                try { return Integer.parseInt(g); } catch (Exception e) { return -1; }
            }
            @Override public String body() { return s.s("gearbody"); }
            @Override public String bag() { return s.s("gearbag"); }
            @Override public String spot() { return s.s("gearspot"); }
            @Override public String done() { return s.s("geardone"); }
            @Override public String step() { return s.s("gearst"); }
            @Override public int dtEnd() {
                try { return Integer.parseInt(s.conf.cfg("dt.end", "0").trim()); } catch (Exception e) { return 0; }
            }
            @Override public void put(String k, String v) {
                RunnerAccount a = s.acc;
                if (a == null) return;
                String val = v == null ? "" : v;
                if (!val.equals(a.props.getOrDefault(k, ""))) a.props.put(k, val);
            }
            @Override public boolean loggedOut() {
                return s.running() && "off".equals(s.s("st"));
            }
            @Override public void launch() {
                if (loggedOut()) {
                    engine.cmd(s, "login");
                    return;
                }
                s.dtParked = false;
                engine.queueStart(s);
            }
            @Override public void log(String msg) { engine.logSlot(s, msg); }
            @Override public void park() {
                s.restartAt = 0L;
                if (s.running() || s.queued) engine.stop(s, true);
            }
            @Override public void stopNoRoom(String why) {
                engine.logSlot(s, "Gói đồ: " + why + " -> thoát acc này (dọn hành trang rồi bấm Bật lại)");
                s.restartAt = 0L;
                if (s.running() || s.queued) engine.stop(s, false);
            }
        };
    }
}
