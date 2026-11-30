package nrojvm.host;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;

public final class GomEp {
    public static final class In {
        public boolean inGame;
        public boolean idle;
        public long[] bag = new long[7];
        public long[] box = new long[7];
        public String unstash = "";
    }

    public static final class Act {
        public boolean busy;
        public boolean chore;
        public boolean done;
        public final Map<String, String> cfg = new LinkedHashMap<>();
        public final List<String> log = new ArrayList<>();
    }

    public final Set<Integer> tiers;
    public final Map<Integer, Long> need;
    public final Set<Integer> started = new TreeSet<>();
    public int phase = 0;
    public int rounds = 0;
    public int serial;
    public int tier = 0;
    public long at;
    public long progAt;
    public long last = -1L;
    public long[] before;
    public final Map<Integer, String> skip = new LinkedHashMap<>();
    public String text = "chờ acc vào game";

    public GomEp(Set<Integer> tiers, Map<Integer, Long> need, long now, int serial) {
        this.tiers = new TreeSet<>(tiers);
        this.need = need == null ? null : new LinkedHashMap<>(need);
        this.at = now;
        this.serial = serial;
    }

    public static int ballId(int star) {
        return 14 + star - 1;
    }

    public static long[] total(In in) {
        long[] out = new long[7];
        for (int i = 0; i < 7; i++) {
            out[i] = in.bag[i] + Math.max(0L, in.box[i]);
        }
        return out;
    }

    public static String ballText(long[] b) {
        if (b == null) return "chưa có";
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < Math.min(7, b.length); i++) {
            if (b[i] <= 0L) continue;
            if (sb.length() > 0) sb.append(" • ");
            sb.append(i + 1).append(" sao: ").append(b[i]);
        }
        return sb.length() == 0 ? "chưa có" : sb.toString();
    }

    public long need(int star) {
        if (this.need == null) return 7L;
        Long v = this.need.get(star);
        return Math.max(7L, v == null ? 300L : v);
    }

    public boolean wants(int star, In in) {
        if (!this.tiers.contains(star) || this.skip.containsKey(star)) return false;
        if (this.started.contains(star)) return true;
        long tot = in.bag[star - 1] + Math.max(0L, in.box[star - 1]);
        return tot >= need(star);
    }

    public static String due(Set<Integer> tiers, Map<Integer, Long> need, long[] total, long[] base) {
        for (int star = 7; star >= 2; star--) {
            if (!tiers.contains(star)) continue;
            Long nv = need == null ? null : need.get(star);
            long min = Math.max(7L, nv == null ? 300L : nv);
            long cur = total[star - 1];
            if (cur < min) continue;
            if (base != null && cur <= base[star - 1]) continue;
            return "đủ " + cur + " viên " + star + " sao (mốc " + min + ")";
        }
        return null;
    }

    public static String tiersText(Set<Integer> tiers) {
        StringBuilder sb = new StringBuilder();
        for (int star = 7; star >= 2; star--) {
            if (!tiers.contains(star)) continue;
            if (sb.length() > 0) sb.append(", ");
            sb.append(star).append("->").append(star - 1).append(" sao");
        }
        return sb.toString();
    }

    public String planText() {
        if (this.need == null) return tiersText(this.tiers);
        StringBuilder sb = new StringBuilder();
        for (int star = 7; star >= 2; star--) {
            if (!this.tiers.contains(star)) continue;
            if (sb.length() > 0) sb.append(", ");
            sb.append(star).append("->").append(star - 1).append(" sao từ ").append(need(star)).append(" viên");
        }
        return sb.toString();
    }

    public Act tick(In in, long now) {
        Act act = new Act();
        act.busy = (this.phase == 1 || this.phase == 2);
        switch (this.phase) {
            case 0:
                if (!in.inGame || !in.idle) {
                    this.text = !in.inGame ? "chờ acc vào game" : "chờ acc GOM giao dịch / cất rương xong";
                    if (now - this.at > 600_000L) {
                        finish(act, in, !in.inGame ? "acc chưa vào game sau 10 phút" : "acc GOM bận giao dịch quá 10 phút");
                    }
                    return act;
                }
                this.before = total(in);
                act.busy = true;
                act.log.add("bắt đầu (" + planText() + "); đang có " + ballText(this.before));
                unstash(in, act, now);
                return act;
            case 1:
                if (!in.inGame) {
                    this.text = "chờ acc vào game lại";
                    if (now - this.at > 600_000L) finish(act, in, "acc thoát game quá 10 phút");
                    return act;
                }
                if (GomPlan.serialOf(in.unstash) == this.serial) {
                    int idx = in.unstash.indexOf('|');
                    String detail = idx >= 0 ? in.unstash.substring(idx + 1) : "";
                    act.log.add("lấy rương: " + (detail.isEmpty() ? "xong" : detail));
                    toEp(now);
                } else if (now - this.at > 300_000L) {
                    act.log.add("lấy rương quá 5 phút -> ép số đang có trong hành trang");
                    toEp(now);
                }
                return act;
            case 2:
                if (!in.inGame) {
                    this.text = "chờ acc vào game lại";
                    this.progAt = Math.max(this.progAt, now - 90_000L);
                    if (now - this.at > 600_000L) finish(act, in, "acc thoát game quá 10 phút");
                    return act;
                }
                this.at = now;
                epTick(in, act, now);
                return act;
            default:
                return act;
        }
    }

    public Act cancel(String why) {
        Act act = new Act();
        In in = new In();
        Arrays.fill(in.box, -1L);
        finish(act, in, why);
        return act;
    }

    private void toEp(long now) {
        this.phase = 2;
        this.tier = 0;
        this.at = now;
        this.text = "đang ép";
    }

    public static boolean takeable(In in, int star) {
        long b = in.bag[star - 1];
        long bx = in.box[star - 1];
        return bx > 0L && b < 999L && (b + bx) >= 7L;
    }

    private void unstash(In in, Act act, long now) {
        StringBuilder items = new StringBuilder();
        StringBuilder desc = new StringBuilder();
        for (int star = 7; star >= 2; star--) {
            if (!wants(star, in)) continue;
            long bx = in.box[star - 1];
            if (bx == 0L || (bx < 0L && this.rounds > 0)) continue;
            if (bx > 0L && !takeable(in, star)) continue;
            if (items.length() > 0) items.append(',');
            items.append(ballId(star)).append(":999");
            if (desc.length() > 0) desc.append(", ");
            desc.append(star).append(" sao");
            if (bx > 0L) desc.append(" x").append(bx);
        }
        if (items.length() == 0) {
            toEp(now);
            return;
        }
        this.serial++;
        this.phase = 1;
        this.at = now;
        act.busy = true;
        act.cfg.put("dball.on", "0");
        act.cfg.put("give.unstash", this.serial + "|" + items);
        this.text = "về nhà lấy ngọc rồng trong rương ra";
        act.log.add("về nhà lấy trong rương ra: " + desc);
    }

    private void epTick(In in, Act act, long now) {
        if (this.tier != 0) {
            long rem = in.bag[this.tier - 1];
            if (rem < 7L) {
                act.log.add("ép xong " + this.tier + " sao (còn lẻ " + rem + " viên)");
                this.tier = 0;
            } else {
                if (rem != this.last) {
                    this.last = rem;
                    this.progAt = now;
                }
                if (now - this.progAt <= 180_000L) {
                    this.text = "đang ép " + this.tier + " sao lên " + (this.tier - 1) + " sao (còn " + rem + " viên)";
                    return;
                }
                this.skip.put(this.tier, "3 phút không ép được (xem nhật ký acc)");
                act.log.add("bỏ ép " + this.tier + " sao: 3 phút không ép được viên nào (xem nhật ký acc)");
                this.tier = 0;
            }
        }
        int next = pick(in, act);
        if (next == 0) {
            check(in, act, now);
            return;
        }
        this.tier = next;
        this.started.add(next);
        this.last = in.bag[next - 1];
        this.progAt = now;
        act.cfg.put("dball.on", "1");
        act.cfg.put("dball.min", "7");
        for (int s = 2; s <= 7; s++) {
            act.cfg.put("dball.t" + s, s == next ? "1" : "0");
            act.cfg.put("dball.n" + s, "7");
        }
        act.chore = true;
        this.text = "đang ép " + next + " sao lên " + (next - 1) + " sao (còn " + this.last + " viên)";
        act.log.add("ép " + next + " sao lên " + (next - 1) + " sao (" + this.last + " viên)");
    }

    private int pick(In in, Act act) {
        for (int star = 7; star >= 2; star--) {
            if (!wants(star, in)) continue;
            long cur = in.bag[star - 1];
            if (cur < 7L) continue;
            long upperAfter = in.bag[star - 2] + (cur / 7L);
            if (upperAfter <= 999L) return star;
            boolean canFuseUpperFirst = (star - 1 >= 2) && wants(star - 1, in) && in.bag[star - 2] >= 7L;
            if (canFuseUpperFirst) continue;
            this.skip.put(star, "ép ra quá 999 viên " + (star - 1) + " sao trong hành trang");
            if (act != null) {
                act.log.add("bỏ ép " + star + " sao: ép ra sẽ quá 999 viên " + (star - 1)
                        + " sao trong hành trang (cất bớt " + (star - 1) + " sao rồi ép lại)");
            }
        }
        return 0;
    }

    private void check(In in, Act act, long now) {
        act.cfg.put("dball.on", "0");
        if (this.rounds < 8) {
            for (int star = 7; star >= 2; star--) {
                if (!wants(star, in) || !takeable(in, star)) continue;
                this.rounds++;
                unstash(in, act, now);
                if (this.phase == 1) return;
            }
        }
        finish(act, in, null);
    }

    private void finish(Act act, In in, String err) {
        this.phase = 3;
        this.tier = 0;
        act.busy = false;
        act.done = true;
        act.cfg.put("dball.on", "0");
        act.cfg.put("give.unstash", "");
        StringBuilder diff = new StringBuilder();
        if (this.before != null && in.inGame) {
            long[] after = total(in);
            for (int i = 6; i >= 0; i--) {
                if (after[i] == this.before[i]) continue;
                if (diff.length() > 0) diff.append(" • ");
                diff.append(i + 1).append(" sao ").append(this.before[i]).append(" -> ").append(after[i]);
            }
        }
        StringBuilder sk = new StringBuilder();
        for (Map.Entry<Integer, String> e : this.skip.entrySet()) {
            if (sk.length() > 0) sk.append("; ");
            sk.append(e.getKey()).append(" sao: ").append(e.getValue());
        }
        this.text = (err == null ? "ép xong" : "dừng ép: " + err) + (sk.length() > 0 ? " (chưa ép " + sk + ")" : "");
        act.log.add((err == null ? "XONG" : "DỪNG: " + err)
                + (diff.length() > 0 ? ". " + diff : "")
                + (sk.length() > 0 ? ". Chưa ép: " + sk : ""));
    }
}
