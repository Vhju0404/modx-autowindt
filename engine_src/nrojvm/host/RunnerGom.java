package nrojvm.host;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;

public final class RunnerGom {
    private static final String[] GIVE_KEYS = new String[]{
        "nro.give.to", "nro.give.allow", "nro.give.items", "nro.give.buy",
        "nro.give.min", "nro.give.goldmin", "nro.give.take", "nro.give.stash",
        "nro.give.ids.all", "nro.give.full"
    };

    private final Map<String, GomPlan.Run> gomRuns = new HashMap<>();
    private final int serialBase;
    private final int[] gomSeq;
    private final Map<String, String> gomPair = new HashMap<>();
    public final Map<String, Set<Integer>> gomFull = new ConcurrentHashMap<>();
    private final Map<String, GomEp> eps = new LinkedHashMap<>();
    private final Map<String, long[]> autoBase = new HashMap<>();
    private final Map<String, Long> autoAfter = new HashMap<>();
    private final Map<String, Map<String, String>> sticky = new HashMap<>();
    private int epSeq = 1;

    public RunnerGom() {
        this.serialBase = (int) ((System.currentTimeMillis() / 1000L) % 1000000L) * 10 + 1;
        this.gomSeq = new int[]{this.serialBase};
    }

    public static void initGomCfg(AccConf c) {
        c.cfg.put("windt.gom", "1");
        c.cfg.put("windt.init", "1");
        c.cfg.put("windt.init4", "1");
        c.cfg.put("dt.on", "0");
        c.cfg.put("dt.role", "0");
        c.cfg.put("gom.recv.on", "1");
        c.cfg.put("gom.send.on", "0");
        c.cfg.put("gom.item.on", "1");
        c.cfg.put("gom.ids", "14,15,16,17,18,19,20");
        c.cfg.put("gom.item.min", "1");
        c.cfg.put("gom.gold.on", "0");
        c.cfg.put("gom.cap", "1998");
        c.cfg.put("auto.run", "1");
        c.cfg.put("gear.on", "0");
        c.cfg.put("dball.on", "0");
        c.cfg.put("vutdo.on", "0");
        c.cfg.put("train.on", "0");
        c.cfg.put("buy.tdlt.on", "0");
        c.cfg.put("proxy.on", (c.proxy == null || c.proxy.trim().isEmpty()) ? "0" : "1");
        c.save();
    }

    private static int num(String s, int def) {
        if (s == null || s.trim().isEmpty()) return def;
        try { return Integer.parseInt(s.trim()); } catch (Exception e) { return def; }
    }

    private static Map<Integer, Long> counts(String raw) {
        Map<Integer, Long> m = new HashMap<>();
        if (raw == null || raw.isEmpty()) return m;
        for (String item : raw.split(";")) {
            String[] p = item.split("\\|", -1);
            if (p.length < 4) continue;
            int id = num(p[1], -1);
            long q = Math.max(1, num(p[3], 1));
            if (id >= 0) m.merge(id, q, Long::sum);
        }
        return m;
    }

    private static int[] own(RunnerSlot s) {
        return GomPlan.own(
            s.conf.on("gom.gold.on", false),
            s.conf.on("gom.item.on", false),
            s.conf.cfg("gom.ids", "")
        );
    }

    private static Map<Integer, Long> ownMin(RunnerSlot s) {
        return GomPlan.mins(
            s.conf.on("gom.item.on", false),
            s.conf.cfg("gom.ids", ""),
            num(s.conf.cfg("gom.item.min", "1"), 1)
        );
    }

    private static long ownGoldMin(RunnerSlot s) {
        return GomPlan.goldMin(num(s.conf.cfg("gom.gold.min", "37"), 37));
    }

    private static boolean sameServer(RunnerSlot a, RunnerSlot b) {
        String sa = a.s("server");
        if (sa.isEmpty() && a.conf.server >= 0) sa = a.conf.serverName();
        String sb = b.s("server");
        if (sb.isEmpty() && b.conf.server >= 0) sb = b.conf.serverName();
        return DailyDispatch.sameServer(sa, sb);
    }

    public static String fullText(Set<Integer> full) {
        if (full == null || full.isEmpty()) return "";
        StringBuilder sb = new StringBuilder();
        for (int star = 7; star >= 1; star--) {
            if (!full.contains(GomEp.ballId(star))) continue;
            if (sb.length() > 0) sb.append(", ");
            sb.append(star).append(" sao");
        }
        for (int id : full) {
            if (id >= 14 && id <= 20) continue;
            if (sb.length() > 0) sb.append(", ");
            sb.append('#').append(id);
        }
        return sb.length() == 0 ? "" : (" • ĐẦY " + sb + " -> acc ép tự đi ép");
    }

    public String fullText(String id) {
        return fullText(this.gomFull.get(id));
    }

    public synchronized boolean gomIdle(String id) {
        GomPlan.Run r = this.gomRuns.get(id);
        return r == null || r.phase == 0;
    }

    public synchronized boolean gomPending(String id, List<RunnerSlot> slots) {
        if (!gomIdle(id)) return true;
        for (Map.Entry<String, String> e : this.gomPair.entrySet()) {
            if (!id.equals(e.getValue())) continue;
            String senderId = e.getKey();
            for (RunnerSlot s : slots) {
                if (!senderId.equals(s.conf.id) || !s.inGame()) continue;
                String[] p = s.s("givs").split("\\|", -1);
                if (num(p[0], 0) >= 10) return true;
            }
        }
        return false;
    }

    public synchronized boolean isEpBusy(RunnerSlot s) {
        if (s == null) return false;
        GomEp ep = this.eps.get(s.conf.id);
        return ep != null && ep.phase != 3;
    }

    public synchronized String epStatus(String id) {
        GomEp ep = this.eps.get(id);
        if (ep == null || ep.phase == 3) return "";
        return "Ép NR: " + ep.text;
    }

    public synchronized void startEpManual(RunnerSlot s, RunnerEngine eng) {
        if (s == null || !s.isGom()) return;
        if (isEpBusy(s)) {
            stopEpManual(s, eng, "bấm Dừng ép (10 phút sau, có thêm viên thì mới tự ép lại)");
            return;
        }
        Set<Integer> tiers = RunnerConfig.tiers(eng.global.getOrDefault("windt.gom.ep", "7,6,5,4,3,2"));
        if (tiers.isEmpty()) return;
        long now = System.currentTimeMillis();
        GomEp ep = new GomEp(tiers, null, now, (++this.epSeq) * 10);
        this.eps.put(s.conf.id, ep);
        eng.logSlot(s, "Ép ngọc rồng: bấm ép ngay, không chờ đủ số viên (" + GomEp.tiersText(tiers) + ")"
                + (s.running() ? "" : ": acc đang tắt -> mở game trước"));
        if (!s.running() && !s.queued) {
            eng.queueStart(s);
        }
    }

    public synchronized void stopEpManual(RunnerSlot s, RunnerEngine eng, String why) {
        if (s == null) return;
        GomEp ep = this.eps.get(s.conf.id);
        if (ep == null || ep.phase == 3) return;
        long now = System.currentTimeMillis();
        GomEp.Act act = ep.cancel(why);
        applyEpAct(s, act, eng);
        this.autoAfter.put(s.conf.id, now + 600_000L);
        GomEp.In in = buildEpIn(s);
        if (in.inGame) {
            this.autoBase.put(s.conf.id, GomEp.total(in));
        }
    }

    public synchronized void removeGomSlot(String id) {
        this.eps.remove(id);
        this.sticky.remove(id);
        this.autoBase.remove(id);
        this.autoAfter.remove(id);
        this.gomRuns.remove(id);
        this.gomFull.remove(id);
        this.gomPair.entrySet().removeIf(e -> id.equals(e.getKey()) || id.equals(e.getValue()));
    }

    private static GomPlan.Recv buildRecv(RunnerSlot s) {
        GomPlan.Recv r = new GomPlan.Recv();
        r.key = s.conf.id;
        r.name = s.charName();
        r.cid = num(s.s("cid"), 0);
        String[] p = s.s("givr").split("\\|", -1);
        r.ready = p.length > 1 && "1".equals(p[1]);
        r.zone = p.length > 2 ? num(p[2], -1) : -1;
        if (s.gomBusy) {
            r.ready = false;
            r.zone = -1;
        }
        r.x = p.length > 3 ? num(p[3], 0) : 0;
        r.y = p.length > 4 ? num(p[4], 0) : 0;
        r.cap = Math.max(1, Math.min(1998, num(s.conf.cfg("gom.cap", "1998"), 1998)));
        r.stack = 999;
        long bMax = s.n("bagmax");
        r.free = bMax > 0L ? (int) Math.max(0L, bMax - s.n("bagused")) : -1;
        r.bag = counts(s.s("bag"));
        for (Map.Entry<Integer, Long> e : GomPlan.qty(s.s("givbag")).entrySet()) {
            r.bag.put(e.getKey(), e.getValue());
        }
        r.box = counts(s.s("box"));
        r.box.putAll(GomPlan.qty(s.s("givbox")));
        r.full = GomPlan.ids(s.s("givfull"));
        r.done = s.s("givdone");
        r.stash = s.s("givstash");
        r.own = own(s);
        r.ownBuy = s.conf.on("gom.gold.on", false);
        r.ownMin = ownMin(s);
        r.ownGoldMin = ownGoldMin(s);
        return r;
    }

    private static GomPlan.Send buildSend(RunnerSlot s) {
        GomPlan.Send d = new GomPlan.Send();
        d.key = s.conf.id;
        d.name = s.charName();
        d.cid = num(s.s("cid"), 0);
        String[] p = s.s("givs").split("\\|", -1);
        d.ready = p.length > 1 && "1".equals(p[1]);
        d.zone = p.length > 2 ? num(p[2], -1) : -1;
        d.failing = p.length > 3 && "1".equals(p[3]);
        d.bag = counts(s.s("bag"));
        d.gold = s.n("gold");
        d.own = own(s);
        d.ownBuy = s.conf.on("gom.gold.on", false);
        d.ownMin = ownMin(s);
        d.ownGoldMin = ownGoldMin(s);
        return d;
    }

    public synchronized void tick(long now, List<RunnerSlot> slots, RunnerEngine eng) {
        Map<RunnerSlot, Map<String, String>> propsOut = new HashMap<>();
        Map<String, Set<Integer>> fullMap = new HashMap<>();
        boolean anyActive = false;
        for (RunnerSlot s : slots) {
            if (s.conf.on("gom.recv.on", false) || s.conf.on("gom.send.on", false)) {
                anyActive = true;
                break;
            }
        }
        Set<String> activeSenders = new HashSet<>();
        if (anyActive) {
            List<List<RunnerSlot>> recvGroups = new ArrayList<>();
            for (RunnerSlot s : slots) {
                if (!s.inGame() || !s.conf.on("gom.recv.on", false)) continue;
                List<RunnerSlot> grp = null;
                for (List<RunnerSlot> g : recvGroups) {
                    if (sameServer(g.get(0), s)) { grp = g; break; }
                }
                if (grp == null) {
                    grp = new ArrayList<>();
                    recvGroups.add(grp);
                }
                grp.add(s);
            }
            for (List<RunnerSlot> grp : recvGroups) {
                processGroup(now, slots, grp, activeSenders, propsOut, fullMap);
            }
        }
        this.gomPair.keySet().retainAll(activeSenders);
        for (RunnerSlot s : slots) {
            RunnerAccount a = s.acc;
            if (a == null) continue;
            Map<String, String> m = propsOut.get(s);
            for (String k : GIVE_KEYS) {
                String v = m != null ? m.getOrDefault(k, "") : "";
                if (!v.equals(a.props.getOrDefault(k, ""))) a.props.put(k, v);
            }
        }
        this.gomFull.keySet().retainAll(fullMap.keySet());
        this.gomFull.putAll(fullMap);
        if (eng != null) {
            tickGomEp(now, slots, eng);
        }
    }

    private void processGroup(
            long now, List<RunnerSlot> allSlots, List<RunnerSlot> recvsSlots,
            Set<String> activeSenders, Map<RunnerSlot, Map<String, String>> propsOut,
            Map<String, Set<Integer>> fullMap) {
        List<GomPlan.Recv> recvs = new ArrayList<>();
        List<GomPlan.Run> runs = new ArrayList<>();
        for (RunnerSlot rs : recvsSlots) {
            recvs.add(buildRecv(rs));
            GomPlan.Run run = this.gomRuns.computeIfAbsent(rs.conf.id, k -> new GomPlan.Run(this.serialBase));
            run.seq = this.gomSeq;
            runs.add(run);
        }
        List<GomPlan.Send> sends = new ArrayList<>();
        List<RunnerSlot> sendSlots = new ArrayList<>();
        for (RunnerSlot ss : allSlots) {
            if (recvsSlots.contains(ss) || !ss.inGame()) continue;
            if (!ss.conf.on("gom.send.on", false) || ss.conf.on("gom.recv.on", false)) continue;
            if (!sameServer(ss, recvsSlots.get(0))) continue;
            sends.add(buildSend(ss));
            sendSlots.add(ss);
            activeSenders.add(ss.conf.id);
        }
        GomPlan.assign(this.gomPair, recvs, runs, sends, now);
        Set<Integer> idsAllSet = new LinkedHashSet<>();
        for (int i = 0; i < recvsSlots.size(); i++) {
            RunnerSlot rs = recvsSlots.get(i);
            GomPlan.Recv rv = recvs.get(i);
            List<GomPlan.Send> pairedSends = new ArrayList<>();
            List<RunnerSlot> pairedSlots = new ArrayList<>();
            for (int j = 0; j < sends.size(); j++) {
                if (rv.key.equals(this.gomPair.get(sends.get(j).key))) {
                    pairedSends.add(sends.get(j));
                    pairedSlots.add(sendSlots.get(j));
                }
            }
            GomPlan.Run run = runs.get(i);
            GomPlan.Out out = GomPlan.tick(run, rv, pairedSends, now);
            for (String p : out.idsAll.split(",")) {
                int id = num(p, -1);
                if (id >= 0) idsAllSet.add(id);
            }
            Map<String, String> rm = propsOut.computeIfAbsent(rs, k -> new HashMap<>());
            rm.put("nro.give.take", out.take);
            rm.put("nro.give.stash", out.stash);
            for (RunnerSlot ps : pairedSlots) {
                String sid = ps.conf.id;
                Map<String, String> sm = propsOut.computeIfAbsent(ps, k -> new HashMap<>());
                sm.put("nro.give.to", out.to.getOrDefault(sid, ""));
                sm.put("nro.give.allow", out.allow.getOrDefault(sid, ""));
                sm.put("nro.give.items", out.items.getOrDefault(sid, ""));
                sm.put("nro.give.buy", out.buy.getOrDefault(sid, "0"));
                sm.put("nro.give.min", out.min.getOrDefault(sid, ""));
                sm.put("nro.give.goldmin", out.goldMin.getOrDefault(sid, ""));
            }
            for (String lg : out.log) {
                if (rs.acc != null) rs.acc.log("Gom-Phát: " + lg);
                run.last = lg;
            }
        }
        String joinedAll = GomPlan.join(idsAllSet);
        for (RunnerSlot rs : recvsSlots) {
            propsOut.computeIfAbsent(rs, k -> new HashMap<>()).put("nro.give.ids.all", joinedAll);
        }
        for (int j = 0; j < sends.size(); j++) {
            Set<Integer> fSet = GomPlan.fullFor(sends.get(j), recvs);
            propsOut.computeIfAbsent(sendSlots.get(j), k -> new HashMap<>()).put("nro.give.full", GomPlan.join(fSet));
        }
        for (int i = 0; i < recvsSlots.size(); i++) {
            Set<Integer> fIds = GomPlan.fullIds(recvs.get(i), idsAllSet);
            if (!fIds.isEmpty()) fullMap.put(recvsSlots.get(i).conf.id, fIds);
        }
    }

    private GomEp.In buildEpIn(RunnerSlot s) {
        GomEp.In in = new GomEp.In();
        in.inGame = s.inGame() && s.n("bagmax") > 0L;
        int givrPhase = num(s.s("givr").split("\\|", -1)[0], 0);
        in.idle = gomIdle(s.conf.id) && (givrPhase < 3 || givrPhase > 6);
        in.bag = RunnerConfig.countDragonBalls(s.s("bag"), "");
        if (s.n("boxmax") > 0L) {
            in.box = RunnerConfig.countDragonBalls("", s.s("box"));
        } else {
            Arrays.fill(in.box, -1L);
        }
        in.unstash = s.s("givunstash");
        return in;
    }

    private synchronized void tickGomEp(long now, List<RunnerSlot> slots, RunnerEngine eng) {
        Iterator<Map.Entry<String, GomEp>> it = this.eps.entrySet().iterator();
        while (it.hasNext()) {
            Map.Entry<String, GomEp> e = it.next();
            RunnerSlot s = eng.findSlot(e.getKey());
            if (s == null) {
                it.remove();
                continue;
            }
            GomEp ep = e.getValue();
            if (ep.phase == 3) continue;
            GomEp.In in = buildEpIn(s);
            GomEp.Act act = ep.tick(in, now);
            applyEpAct(s, act, eng);
            if (act.done) {
                this.autoAfter.put(s.conf.id, now + 600_000L);
                if (in.inGame) {
                    this.autoBase.put(s.conf.id, GomEp.total(in));
                }
            }
        }
        boolean autoOn = !"0".equals(eng.global.getOrDefault("windt.gom.auto", "1"));
        Set<Integer> tiers = RunnerConfig.tiers(eng.global.getOrDefault("windt.gom.ep", "7,6,5,4,3,2"));
        Map<Integer, Long> needs = RunnerConfig.epNeeds(eng.global.getOrDefault("windt.gom.n", ""), 300L);
        for (RunnerSlot s : slots) {
            if (!s.isGom()) continue;
            if (s.gomBusy && !isEpBusy(s)) s.gomBusy = false;
            Map<String, String> stMap = this.sticky.get(s.conf.id);
            if (stMap != null && s.acc != null) {
                for (Map.Entry<String, String> kv : stMap.entrySet()) {
                    s.acc.props.put("nro." + kv.getKey(), kv.getValue());
                }
            }
            if (!autoOn || isEpBusy(s) || !s.inGame() || s.n("bagmax") <= 0L || tiers.isEmpty()) continue;
            Long after = this.autoAfter.get(s.conf.id);
            if (after != null && now < after) continue;
            GomEp.In in = buildEpIn(s);
            if (!in.idle || gomPending(s.conf.id, slots)) continue;
            String due = GomEp.due(tiers, needs, GomEp.total(in), this.autoBase.get(s.conf.id));
            if (due != null) {
                this.eps.put(s.conf.id, new GomEp(tiers, needs, now, (++this.epSeq) * 10));
                eng.logSlot(s, "Ép ngọc rồng: tự đi ép (" + due + ", không có acc nào đang tới giao)");
            }
        }
    }

    private void applyEpAct(RunnerSlot s, GomEp.Act act, RunnerEngine eng) {
        s.gomBusy = act.busy;
        if (s.acc != null) {
            for (Map.Entry<String, String> kv : act.cfg.entrySet()) {
                s.acc.props.put("nro." + kv.getKey(), kv.getValue());
            }
        }
        if (act.done) {
            this.sticky.remove(s.conf.id);
        } else if (!act.cfg.isEmpty()) {
            this.sticky.computeIfAbsent(s.conf.id, k -> new HashMap<>()).putAll(act.cfg);
        }
        if (act.chore) {
            eng.cmd(s, "chores", "dball");
        }
        for (String lg : act.log) {
            eng.logSlot(s, "Ép ngọc rồng: " + lg);
        }
    }
}
