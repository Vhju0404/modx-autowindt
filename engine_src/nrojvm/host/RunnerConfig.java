package nrojvm.host;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;

public final class RunnerConfig {
    public static final String VUT_DEF = "220,221,222,223,224,225,441,442,443,444,445,446,447,1526,1505";
    public static final String EP_T_DEF = "7,6,5,4,3,2";
    public static final String GIAO_DEF = "20:100,19:100,18:100,17:100,16:100,15:100,14:100";
    public static final int BALL_1 = 14;

    public static final Map<String, String> DEF = new LinkedHashMap<>();
    public static final String[] OPT_KEYS = new String[]{
        "windt.f.an", "windt.f.nogd", "windt.f.phu", "windt.f.bom",
        "windt.f.hs", "windt.f.tdlt", "windt.f.khien", "windt.f.ngoc",
        "windt.finish", "windt.zone", "windt.shieldhp", "windt.vut",
        "windt.f.clear", "windt.healmode",
        "windt.item.cn", "windt.item.bh", "windt.item.gx", "windt.item.adv", "windt.item.ids",
        "windt.f.ep", "windt.ep.tiers", "windt.ep.min", "windt.ep.n",
        "windt.f.giao", "windt.giao.ids", "windt.f.muacap"
    };

    static {
        DEF.put("windt.f.an", "1");
        DEF.put("windt.f.nogd", "0");
        DEF.put("windt.f.phu", "0");
        DEF.put("windt.f.bom", "0");
        DEF.put("windt.f.hs", "1");
        DEF.put("windt.f.tdlt", "1");
        DEF.put("windt.f.khien", "1");
        DEF.put("windt.f.ngoc", "1");
        DEF.put("windt.finish", "0");
        DEF.put("windt.zone", "-1");
        DEF.put("windt.shieldhp", "50");
        DEF.put("windt.vut", VUT_DEF);
        DEF.put("windt.threads", "3");
        DEF.put("windt.from", "1");
        DEF.put("windt.to", "0");
        DEF.put("windt.auto", "0");
        DEF.put("windt.tab", "100");
        DEF.put("windt.opt", "0");
        DEF.put("windt.f.clear", "1");
        DEF.put("windt.healmode", "0");
        DEF.put("windt.item.cn", "1");
        DEF.put("windt.item.bh", "1");
        DEF.put("windt.item.gx", "1");
        DEF.put("windt.item.adv", "0");
        DEF.put("windt.item.ids", "");
        DEF.put("windt.f.ep", "0");
        DEF.put("windt.ep.tiers", EP_T_DEF);
        DEF.put("windt.ep.min", "300");
        DEF.put("windt.ep.n", "");
        DEF.put("windt.f.giao", "0");
        DEF.put("windt.giao.ids", GIAO_DEF);
        DEF.put("windt.f.muacap", "1");
        DEF.put("cap.on", "1");
        DEF.put("cap.key", "");
        DEF.put("cap.url", "");
    }

    private RunnerConfig() {}

    public static String dtToday() {
        return CampDispatch.dtDay();
    }

    public static String gv(Map<String, String> global, String key) {
        String v = global != null ? global.get(key) : null;
        if (v != null) return v;
        return DEF.getOrDefault(key, "");
    }

    public static String av(Map<String, String> global, AccConf conf, String key) {
        if (conf != null && conf.cfg.containsKey(key)) {
            String v = conf.cfg.get(key);
            if (v != null) return v;
        }
        return gv(global, key);
    }

    public static int ai(Map<String, String> global, AccConf conf, String key) {
        try {
            return Integer.parseInt(av(global, conf, key).trim());
        } catch (Exception e) {
            try {
                return Integer.parseInt(DEF.getOrDefault(key, "0"));
            } catch (Exception ex) {
                return 0;
            }
        }
    }

    public static boolean ab(Map<String, String> global, AccConf conf, String key) {
        return "1".equals(av(global, conf, key).trim());
    }

    public static String cleanIds(String raw) {
        StringBuilder sb = new StringBuilder();
        if (raw == null) return "";
        for (String p : raw.split("[^0-9]+")) {
            if (p.isEmpty()) continue;
            if (sb.length() > 0) sb.append(',');
            sb.append(p);
        }
        return sb.toString();
    }

    public static Set<Integer> tiers(String raw) {
        Set<Integer> out = new TreeSet<>(Collections.reverseOrder());
        if (raw == null) return out;
        for (String p : raw.split("[^0-9]+")) {
            if (p.isEmpty()) continue;
            try {
                int v = Integer.parseInt(p);
                if (v >= 2 && v <= 7) out.add(v);
            } catch (Exception ignored) {}
        }
        return out;
    }

    public static Map<Integer, Integer> giaoIds(String raw) {
        Map<Integer, Integer> out = new TreeMap<>(Collections.reverseOrder());
        if (raw == null) return out;
        for (String p : raw.split("[,;\\s]+")) {
            int idx = p.indexOf(':');
            if (idx <= 0) continue;
            try {
                int id = Integer.parseInt(p.substring(0, idx).trim());
                int qty = Integer.parseInt(p.substring(idx + 1).trim());
                if (id >= 14 && id <= 20 && qty >= 1) {
                    out.put(id, Math.min(qty, 99999));
                }
            } catch (Exception ignored) {}
        }
        return out;
    }

    public static String giaoText(Map<Integer, Integer> map) {
        StringBuilder sb = new StringBuilder();
        for (Map.Entry<Integer, Integer> e : map.entrySet()) {
            if (sb.length() > 0) sb.append(',');
            sb.append(e.getKey()).append(':').append(e.getValue());
        }
        return sb.toString();
    }

    public static Map<Integer, Long> epNeeds(String epN, long defMin) {
        Map<Integer, Long> out = new LinkedHashMap<>();
        long base = Math.max(7L, Math.min(99999L, defMin));
        for (int star = 2; star <= 7; star++) out.put(star, base);
        if (epN != null && !epN.trim().isEmpty()) {
            for (String p : epN.split("[,;\\s]+")) {
                int idx = p.indexOf(':');
                if (idx <= 0) continue;
                try {
                    int star = Integer.parseInt(p.substring(0, idx).trim());
                    long q = Long.parseLong(p.substring(idx + 1).trim());
                    if (star >= 2 && star <= 7 && q >= 7L) {
                        out.put(star, Math.min(99999L, q));
                    }
                } catch (Exception ignored) {}
            }
        }
        return out;
    }

    public static Map<String, String> buildMainCfg(Map<String, String> global, AccConf conf) {
        Map<String, String> m = new LinkedHashMap<>();
        boolean an = ab(global, conf, "windt.f.an");
        m.put("dt.cn", (an && ab(global, conf, "windt.item.cn")) ? "1" : "0");
        m.put("dt.gx", (an && ab(global, conf, "windt.item.gx")) ? "1" : "0");
        m.put("dt.bh", (an && ab(global, conf, "windt.item.bh")) ? "1" : "0");
        String advIds = cleanIds(av(global, conf, "windt.item.ids"));
        m.put("dt.item.adv.on", (an && ab(global, conf, "windt.item.adv") && !advIds.isEmpty()) ? "1" : "0");
        m.put("dt.item.adv", advIds);
        m.put("dt.subopen", "0");
        m.put("dt.subfb", ab(global, conf, "windt.f.phu") ? "1" : "0");
        m.put("dt.pick.clear", ab(global, conf, "windt.f.clear") ? "1" : "0");
        m.put("dt.xdbom", ab(global, conf, "windt.f.bom") ? "1" : "0");
        m.put("dt.heal", ab(global, conf, "windt.f.hs") ? "1" : "0");
        int hm = Math.max(0, Math.min(1, ai(global, conf, "windt.healmode")));
        m.put("dt.heal.mode", String.valueOf(hm));
        boolean tdlt = ab(global, conf, "windt.f.tdlt");
        m.put("dt.tdlt", tdlt ? "1" : "0");
        m.put("buy.tdlt.on", tdlt ? "1" : "0");
        m.put("buy.tdlt.qty", "1");
        m.put("buy.tdlt.at", "5");
        m.put("xmap.capsule", "0");
        m.put("buy.cap.on", ab(global, conf, "windt.f.muacap") ? "1" : "0");
        m.put("dt.shield", "1");
        m.put("dt.shield.t4", ab(global, conf, "windt.f.khien") ? "1" : "0");
        int shp = Math.max(10, Math.min(90, ai(global, conf, "windt.shieldhp")));
        m.put("dt.shield.hp", String.valueOf(shp));
        m.put("dt.runs", ab(global, conf, "windt.f.ngoc") ? "3" : "1");
        int fin = Math.max(0, Math.min(2, ai(global, conf, "windt.finish")));
        m.put("dt.finish", String.valueOf(fin));
        m.put("dt.zone27", String.valueOf(ai(global, conf, "windt.zone")));
        String vut = cleanIds(av(global, conf, "windt.vut"));
        m.put("vutdo.on", vut.isEmpty() ? "0" : "1");
        m.put("vutdo.ids", vut);

        boolean ep = ab(global, conf, "windt.f.ep");
        Set<Integer> tSet = tiers(av(global, conf, "windt.ep.tiers"));
        m.put("dball.on", (ep && !tSet.isEmpty()) ? "1" : "0");
        int epMin = Math.max(7, Math.min(99999, ai(global, conf, "windt.ep.min")));
        m.put("dball.min", String.valueOf(epMin));
        Map<Integer, Long> needs = epNeeds(av(global, conf, "windt.ep.n"), epMin);
        for (int star = 2; star <= 7; star++) {
            m.put("dball.t" + star, tSet.contains(star) ? "1" : "0");
            m.put("dball.n" + star, String.valueOf(needs.get(star)));
        }

        Map<Integer, Integer> gIds = giaoIds(av(global, conf, "windt.giao.ids"));
        boolean giao = ab(global, conf, "windt.f.giao") && !gIds.isEmpty();
        m.put("gom.send.on", giao ? "1" : "0");
        m.put("gom.recv.on", "0");
        m.put("gom.item.on", giao ? "1" : "0");
        m.put("gom.gold.on", "0");
        m.put("gom.ids", giaoText(gIds));
        return m;
    }

    public static long[] countDragonBalls(String bagStr, String boxStr) {
        long[] counts = new long[7];
        addBalls(bagStr, counts);
        addBalls(boxStr, counts);
        return counts;
    }

    private static void addBalls(String raw, long[] counts) {
        if (raw == null || raw.isEmpty()) return;
        for (String item : raw.split(";")) {
            if (item.isEmpty()) continue;
            String[] p = item.split("\\|", -1);
            if (p.length < 4) continue;
            try {
                int tpl = Integer.parseInt(p[1].trim());
                long qty = Long.parseLong(p[3].trim());
                if (tpl >= 14 && tpl <= 20 && qty > 0) {
                    counts[tpl - 14] += qty;
                }
            } catch (Exception ignored) {}
        }
    }

    public static List<Map<String, Object>> parseItemList(String raw) {
        List<Map<String, Object>> out = new ArrayList<>();
        if (raw == null || raw.isEmpty()) return out;
        for (String item : raw.split(";")) {
            if (item.isEmpty()) continue;
            String[] p = item.split("\\|", -1);
            if (p.length < 3) continue;
            Map<String, Object> m = new LinkedHashMap<>();
            m.put("slot", p[0]);
            m.put("id", p[1]);
            m.put("name", p[2]);
            m.put("qty", p.length > 3 ? p[3] : "1");
            m.put("opt", p.length > 4 ? p[4] : "");
            out.add(m);
        }
        return out;
    }

    public static String mergeIds(String cur, String add) {
        List<String> list = new ArrayList<>();
        for (String s : new String[]{cur, add}) {
            if (s == null) continue;
            for (String p : s.split("[^0-9]+")) {
                if (p.matches("\\d{1,6}")) {
                    String norm = String.valueOf(Integer.parseInt(p));
                    if (!list.contains(norm)) list.add(norm);
                }
            }
        }
        return String.join(",", list);
    }

    public static String dropIdsWithout(String raw, String delIds) {
        Set<String> del = new TreeSet<>();
        if (delIds != null) {
            for (String p : delIds.split("[^0-9]+")) {
                if (p.matches("\\d{1,6}")) del.add(String.valueOf(Integer.parseInt(p)));
            }
        }
        if (del.isEmpty()) return cleanIds(raw);
        StringBuilder sb = new StringBuilder();
        for (String id : cleanIds(raw).split(",")) {
            if (id.isEmpty()) continue;
            String norm = id.length() <= 6 ? String.valueOf(Integer.parseInt(id)) : id;
            if (del.contains(norm)) continue;
            if (sb.length() > 0) sb.append(',');
            sb.append(norm);
        }
        return sb.toString();
    }

    public static void syncSlotRuntime(RunnerEngine eng, RunnerSlot s, Map<String, String> map) {
        RunnerAccount a = s.acc;
        String nm = map.getOrDefault("name", "");
        if (!nm.isEmpty() && !nm.equals(s.conf.charName)) {
            s.conf.charName = nm;
            s.conf.save();
        }
        String dtDate = map.getOrDefault("dtdate", "");
        if ("1".equals(map.get("dtday")) && !dtDate.isEmpty() && !dtDate.equals(s.dtDone)) {
            s.dtDone = dtDate;
        }
        if (a != null && !s.dtDone.isEmpty() && !s.dtDone.equals(a.props.get("nro.dt.doneday"))) {
            a.props.put("nro.dt.doneday", s.dtDone);
        }
        String today = dtToday();
        if (s.dtDayDone() && !today.equals(s.conf.cfg("windt.done", ""))) {
            eng.setCfg(s, "windt.done", today);
        }
        for (Map.Entry<String, String> e : map.entrySet()) {
            String k = e.getKey();
            if (k.startsWith("mem.") && k.length() > 4) {
                String propK = "nro." + k.substring(4);
                s.pbMem.put(propK, e.getValue());
                if ("nro.dt.count".equals(propK)) eng.setCfg(s, "windt.count", e.getValue());
            }
        }
        if (a != null) {
            for (Map.Entry<String, String> e : s.pbMem.entrySet()) {
                if (!e.getValue().equals(a.props.get(e.getKey()))) a.props.put(e.getKey(), e.getValue());
            }
        }
        String dtStop = map.getOrDefault("dtstop", "").trim();
        if (!dtStop.isEmpty()) eng.setCfg(s, "windt.stop", today + "|" + dtStop);
        String cs = map.getOrDefault("cfgsave", "");
        if (!cs.isEmpty() && !cs.equals(s.cfgSaved)) {
            s.cfgSaved = cs;
            String[] parts = cs.split("\\|");
            for (int i = 1; i < parts.length; i++) {
                int eq = parts[i].indexOf('=');
                if (eq <= 0) continue;
                String ck = parts[i].substring(0, eq).trim();
                String cv = parts[i].substring(eq + 1).trim();
                if (("train.zone".equals(ck) || "upde.zone".equals(ck)) && cv.matches("\\d{1,3}")) {
                    eng.setCfg(s, ck, cv);
                }
            }
        }
        if (!s.isSub() && !s.isGom() && s.conf.on("dt.on", false)) {
            eng.setCfg(s, "gear.on", (!eng.ab(s, "windt.f.nogd") && eng.packFor(s)) ? "1" : "0");
        }
        for (String k : new String[]{"giftdone", "bua.doneday"}) {
            String v = s.pbMem.get("nro." + k);
            if (v != null && !v.isEmpty() && !v.equals(s.conf.cfg.get(k))) {
                eng.setCfg(s, k, v);
            }
        }
        String da = map.getOrDefault("dropadd", "");
        if (!da.isEmpty() && !da.equals(s.dropAdded)) {
            s.dropAdded = da;
            int bar = da.indexOf('|');
            String ids = cleanIds(bar > 0 ? da.substring(0, bar) : da);
            if (!ids.isEmpty()) {
                String cur = cleanIds(av(eng.global, s.conf, "windt.vut"));
                String next = mergeIds(cur, ids);
                if (!next.equals(cur)) applyDropVut(eng, s, next);
            }
        }
        String dd = map.getOrDefault("dropdel", "");
        if (!dd.isEmpty() && !dd.equals(s.dropDeled)) {
            s.dropDeled = dd;
            int bar = dd.indexOf('|');
            String ids = cleanIds(bar > 0 ? dd.substring(0, bar) : dd);
            if (!ids.isEmpty()) {
                String cur = cleanIds(av(eng.global, s.conf, "windt.vut"));
                String next = dropIdsWithout(cur, ids);
                if (!next.equals(cur)) applyDropVut(eng, s, next);
            }
        }
    }

    private static void applyDropVut(RunnerEngine eng, RunnerSlot src, String nextVut) {
        if (src.conf.cfg.containsKey("windt.vut")) {
            eng.setCfg(src, "windt.vut", nextVut);
            eng.setCfg(src, "vutdo.ids", nextVut);
            eng.setCfg(src, "vutdo.on", nextVut.isEmpty() ? "0" : "1");
        } else {
            eng.global.put("windt.vut", nextVut);
            eng.saveGlobal();
            for (RunnerSlot m : eng.slots) {
                if (!m.isSub() && !m.isGom() && !m.conf.cfg.containsKey("windt.vut")) {
                    eng.setCfg(m, "vutdo.ids", nextVut);
                    eng.setCfg(m, "vutdo.on", nextVut.isEmpty() ? "0" : "1");
                }
            }
        }
    }

    public static void unlinkOldSub(RunnerEngine eng, String mainId, String oldSubId) {
        if (oldSubId == null || oldSubId.isEmpty()) return;
        RunnerSlot oldSub = eng.findSlot(oldSubId);
        if (oldSub == null || !mainId.equals(oldSub.conf.cfg("windt.chinh", ""))) return;
        String otherMainId = "";
        for (RunnerSlot m : eng.slots) {
            if (m != oldSub && !m.isSub() && !mainId.equals(m.conf.id) && oldSubId.equals(m.conf.cfg("windt.phu", ""))) {
                otherMainId = m.conf.id;
                break;
            }
        }
        eng.setCfg(oldSub, "windt.chinh", otherMainId);
    }

    public static String formatSubChainFail(String reason) {
        String[] p = (reason != null ? reason : "").split("\\|", 3);
        String code = p.length > 0 ? p[0].trim() : "";
        String sub = (p.length > 1 && !p[1].trim().isEmpty()) ? p[1].trim() : "tài khoản phụ";
        String d = p.length > 2 ? p[2].trim() : "";
        String why;
        switch (code) {
            case "nogem":
                why = "không đủ ngọc xanh (còn " + (d.isEmpty() ? "?" : d) + ")";
                break;
            case "full":
                why = "trại đang đầy, hết thời gian chờ";
                break;
            case "limit":
                why = d.isEmpty() ? "không vào được trại" : d;
                break;
            case "timeout":
                why = "quá 3 phút không mở được trại";
                break;
            default:
                why = !d.isEmpty() ? d : "không mở được";
                break;
        }
        return "Các tài khoản phụ không mở được trại (cuối cùng: " + sub + " - " + why + ") -> TỰ BỎ TÍCH \"Acc phụ mở dt\" của acc này";
    }

    public static String normalizeWarn(String raw, int runs) {
        if (raw == null) return "";
        String s = raw.trim().replaceFirst("\\s*\\(đã đi \\d+/\\d+ lượt\\)$", "").trim();
        if (s.startsWith("Acc chính không mở được trại")) {
            return "Không mở được lần " + Math.max(1, runs + 1);
        }
        if (s.startsWith("Tài khoản phụ không đủ ngọc")) {
            return "Tài khoản phụ không đủ ngọc xanh để mở hộ";
        }
        return s;
    }

    public static String warnHint(String w) {
        if (w == null || w.isEmpty()) return "";
        if (w.startsWith("Đầy túi đồ:") || w.startsWith("Không đủ 5 ô hành trang")) {
            return w + " -> Vào game dọn hành trang / rương đồ, hoặc thêm ID đồ rác vào ô Vứt đồ rồi bật lại acc.";
        }
        if (w.startsWith("Tạm bỏ qua:")) {
            return w + " -> App đang tạm bỏ qua acc này trong chu kỳ cuốn chiếu. Bấm Mở hoặc Xóa cảnh báo để thử lại ngay.";
        }
        if (w.startsWith("Tài khoản phụ không đủ ngọc")) {
            return w + " -> App đã tự bỏ tích \"Acc phụ mở dt\" của acc này; nạp ngọc xanh cho tài khoản phụ (từ 5) rồi tích lại.";
        }
        if (w.contains("không đủ ngọc") || w.contains("Không đủ ngọc")) {
            return w + " -> Nạp thêm ngọc xanh cho tài khoản mở trại hoặc bỏ tích đi thêm bằng ngọc.";
        }
        if (w.startsWith("Hết giờ")) {
            return w + " -> Hết giờ trại mà chưa thắng thì hôm nay không vào lại bằng ngọc được, mai tự chạy lại.";
        }
        if (w.startsWith("Không mở được lần")) {
            return w + " -> Acc chính đã thoát game vào lại (hoặc vào bang chưa đủ 2 ngày) nên không tự mở được; tích \"Acc phụ mở dt\" + gắn tài khoản phụ có ngọc xanh để mở hộ.";
        }
        if (w.startsWith("Chưa đủ 2 ngày") || w.startsWith("Tài khoản phụ chưa đủ 2 ngày")) {
            return w + " -> Máy chủ chỉ cho vào trại khi đã vào bang đủ 2 ngày (48 giờ); đủ rồi thì bật lại acc này.";
        }
        if (w.startsWith("Hết lượt miễn phí")) {
            return w + " -> Lượt miễn phí hôm nay đã dùng (chưa thắng / vào tay); tích \"Đi bằng Ngọc\" để đi tiếp bằng ngọc xanh, không thì mai tự chạy lại.";
        }
        if (w.startsWith("Bang không đủ") || w.contains("chưa có bang") || w.contains("Chưa vào bang")) {
            return w + " -> Doanh trại cần bang từ 3 người; thêm người vào bang rồi bật lại acc này.";
        }
        return w;
    }
}
