package nrojvm.host;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

public final class RunnerBatch {
    private RunnerBatch() {}

    public static void tick(RunnerEngine eng, long now) {
        if (!eng.batchOn) {
            eng.batchText = "";
            return;
        }
        String today = RunnerConfig.dtToday();
        if (!today.equals(eng.batchDay)) {
            eng.skipUntil.clear();
            eng.skipWhy.clear();
            eng.errSince.clear();
            eng.held.clear();
            eng.batchDay = today;
        }
        List<RunnerSlot> mains = new ArrayList<>();
        for (RunnerSlot s : eng.slots) {
            if (!s.isSub() && !s.isGom()) mains.add(s);
        }
        if (mains.isEmpty()) {
            eng.batchText = "Chưa có acc chính";
            return;
        }
        int[] rg = WinDtLogic.range(eng.gi("windt.from"), eng.gi("windt.to"), mains.size());
        for (int i = 0; i < mains.size(); i++) {
            if (i < rg[0] || i > rg[1]) {
                RunnerSlot os = mains.get(i);
                if (!os.running() && !os.queued) os.checked = os.conf.autostart;
            }
        }
        Set<String> movingTo = new HashSet<>();
        int packCount;
        synchronized (eng.gear) {
            packCount = eng.gear.packs.size();
            for (GearPlan.Pack p : eng.gear.packs) {
                if (p.move != null && p.move.to != null && !p.move.to.isEmpty()) movingTo.add(p.move.to);
            }
        }
        List<WinDtLogic.Batch> batches = new ArrayList<>();
        Map<String, RunnerSlot> byId = new HashMap<>();
        Set<String> skippedIds = new HashSet<>();
        int doneCnt = 0, runCnt = 0, skipCnt = 0, waitGearCnt = 0;
        boolean anyGearRot = false;
        for (int i = Math.max(0, rg[0]); i <= rg[1] && i < mains.size(); i++) {
            RunnerSlot s = mains.get(i);
            if (!s.conf.on("dt.on", false)) continue;
            String id = s.conf.id;
            byId.put(id, s);
            WinDtLogic.Batch b = new WinDtLogic.Batch(id);
            b.done = s.dtDayDone();
            String sw = s.stateWord();
            if ("SAI MK".equals(sw) || "BỊ KHOÁ".equals(sw)) {
                skip(eng, s, now, now + 21600_000L, "SAI MK".equals(sw) ? "Sai mật khẩu" : "Acc bị khóa");
                if (s.running() || s.queued) eng.stop(s, false);
            } else if ("PROXY LỖI".equals(sw) || "IP BỊ CHẶN".equals(sw)) {
                Long since = eng.errSince.get(id);
                if (since == null) eng.errSince.put(id, now);
                else if (now - since > 180_000L) {
                    skip(eng, s, now, now + 900_000L, "PROXY LỖI".equals(sw) ? "Proxy lỗi 3 phút" : "IP bị chặn 3 phút");
                    if (s.running() || s.queued) eng.stop(s, false);
                    eng.errSince.remove(id);
                }
            } else {
                eng.errSince.remove(id);
            }
            if (b.done) {
                if (s.running() && "off".equals(s.s("st")) && !eng.gearBusy(s)) {
                    eng.logSlot(s, "Auto theo lô: xong Doanh trại hôm nay -> đóng game, nhường luồng cho acc kế");
                    eng.stop(s, false);
                    s.conf.autostart = false;
                    s.conf.save();
                } else if (!s.running() && s.wantRunning && !s.queued) {
                    s.wantRunning = false;
                    s.restartAt = 0L;
                }
            }
            b.running = s.running() || s.queued;
            Long sk = eng.skipUntil.get(id);
            Long la = eng.launchedAt.get(id);
            boolean noRoom;
            boolean isHolder;
            synchronized (eng.gear) {
                noRoom = eng.gear.noRoomOf(id) != null;
                isHolder = eng.gear.heldBy(id) != null || movingTo.contains(id);
            }
            boolean blocked = eng.held.contains(id) || s.conf.user.trim().isEmpty() || (sk != null && now < sk) || noRoom;
            if (blocked) skippedIds.add(id);
            b.skip = blocked || (la != null && now - la < 60_000L && !b.running);
            b.holder = isHolder;
            boolean gearRot = !eng.ab(s, "windt.f.nogd");
            if (gearRot) anyGearRot = true;
            b.waitGear = WinDtLogic.waitGear(gearRot, b.holder);
            s.checked = true;
            batches.add(b);
            if (b.running) runCnt++;
            else if (b.done) doneCnt++;
            else if (b.skip) skipCnt++;
            else if (b.waitGear) waitGearCnt++;
        }
        synchronized (eng.gear) {
            eng.gear.blocked.retainAll(skippedIds);
            eng.gear.blocked.addAll(skippedIds);
            if (anyGearRot) wantOutside(eng, batches, byId, now);
        }
        if (batches.isEmpty()) {
            eng.batchText = "Auto: không có acc đi trại trong khoảng chạy";
            return;
        }
        int threads = Math.max(1, eng.gi("windt.threads"));
        for (String id : WinDtLogic.pick(batches, threads)) {
            RunnerSlot s = byId.get(id);
            if (s != null && !s.running() && !s.queued) {
                eng.launchedAt.put(id, now);
                boolean hasPack;
                synchronized (eng.gear) { hasPack = eng.gear.heldBy(id) != null; }
                eng.logSlot(s, "Auto theo lô: tới lượt -> mở game" + (hasPack ? " (đang giữ gói trang bị: chạy trước)" : ""));
                eng.queueStart(s);
                eng.startSub(s);
                runCnt++;
            }
        }
        if (doneCnt >= batches.size()) {
            eng.batchText = "Auto: xong hết hôm nay (" + batches.size() + " acc), 4 giờ sáng chạy lại";
        } else if (anyGearRot && packCount == 0) {
            eng.batchText = "Auto: chưa có gói trang bị nào -> vào tab Gói Trang Bị tạo gói, hoặc tích \"Không giao dịch luân chuyển gói đồ\"";
        } else {
            int waitCnt = Math.max(0, batches.size() - runCnt - doneCnt - skipCnt - waitGearCnt);
            eng.batchText = "Auto: chạy " + Math.min(runCnt, 999) + "/" + threads + " luồng"
                    + (anyGearRot ? " • " + packCount + " gói trang bị" : "")
                    + (waitGearCnt > 0 ? " • chờ gói " + waitGearCnt : "")
                    + (waitCnt > 0 ? " • chờ " + waitCnt : "")
                    + " • xong " + doneCnt
                    + (skipCnt > 0 ? " • bỏ qua " + skipCnt : "")
                    + (anyGearRot && threads > packCount ? " (chỉ " + packCount + " acc chạy cùng lúc = số gói)" : "");
        }
    }

    private static void skip(RunnerEngine eng, RunnerSlot s, long now, long until, String why) {
        String id = s.conf.id;
        Long prev = eng.skipUntil.get(id);
        if (prev != null && prev >= until) return;
        eng.skipUntil.put(id, until);
        eng.skipWhy.put(id, why);
        long mins = (until - now) / 60000L;
        String dur = mins >= 60L ? "bỏ qua hôm nay" : (Math.max(1L, mins) + " phút nữa thử lại");
        eng.logSlot(s, "Auto theo lô: " + why + " -> thoát, " + dur);
    }

    private static void wantOutside(RunnerEngine eng, List<WinDtLogic.Batch> batches, Map<String, RunnerSlot> byId, long now) {
        Set<String> wanted = new HashSet<>(eng.gear.wanted.keySet());
        for (GearPlan.Pack p : eng.gear.packs) {
            if (p.move != null || p.holder == null || p.holder.isEmpty() || byId.containsKey(p.holder)) continue;
            RunnerSlot h = eng.findSlot(p.holder);
            if (h == null || h.running() || h.queued) continue;
            for (WinDtLogic.Batch b : batches) {
                if (!b.waitGear || b.done || b.skip || b.running || wanted.contains(b.key)) continue;
                RunnerSlot ws = byId.get(b.key);
                if (ws != null && !eng.gear.wanted.containsKey(b.key)) {
                    eng.logSlot(ws, "Auto theo lô: " + p.name + " đang ở acc ngoài khoảng chạy (đang tắt) -> app mở acc đó lên giao gói cho acc này");
                }
                wanted.add(b.key);
                eng.gear.want(b.key, now);
                break;
            }
        }
    }
}
