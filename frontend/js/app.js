const VUT_DEFAULT = "220,221,222,223,224,225,441,442,443,444,445,446,447,1526,1505";
let appState = null;
let selectedIds = new Set();
let addMode = "single";
let addingGom = false;
let featuresLoadedOnce = false;
let pollingState = false;

async function apiPost(url, data) {
  try {
    const res = await fetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(data || {}),
    });
    const json = await res.json().catch(() => null);
    if (!json) {
      return { ok: res.ok, error: res.ok ? "" : `HTTP ${res.status}` };
    }
    return json;
  } catch (e) {
    return { ok: false, error: (e && e.message) || "Không thể kết nối tới Runner" };
  }
}

function updateTableHtml(tb, html) {
  if (!tb || tb.dataset.lastHtml === html) return false;
  const wrap = tb.closest(".table-wrap");
  const prevTop = wrap ? wrap.scrollTop : 0;
  const prevLeft = wrap ? wrap.scrollLeft : 0;
  tb.innerHTML = html;
  tb.dataset.lastHtml = html;
  if (wrap) {
    wrap.scrollTop = prevTop;
    wrap.scrollLeft = prevLeft;
  }
  return true;
}

function syncAccountCheckboxes(visibleList) {
  const tb = document.getElementById("tbAccounts");
  if (tb) {
    tb.querySelectorAll("input.row-chk").forEach((el) => {
      el.checked = selectedIds.has(el.dataset.id);
    });
  }
  const chkAll = document.getElementById("chkAll");
  if (chkAll) {
    const list = visibleList || getFilteredAccounts();
    chkAll.checked = list.length > 0 && list.every((a) => selectedIds.has(a.id));
  }
}

function getFilteredAccounts() {
  if (!appState || !Array.isArray(appState.accounts)) return [];
  const q = ((document.getElementById("inSearch") && document.getElementById("inSearch").value) || "").trim().toLowerCase();
  const filter = (document.getElementById("selFilter") && document.getElementById("selFilter").value) || "all";
  return appState.accounts.filter((a) => {
    if (filter !== "sub" && a.role === "sub") return false;
    if (filter === "running" && !a.running) return false;
    if (filter === "pending" && (a.dayDone || a.role !== "main")) return false;
    if (filter === "done" && !a.dayDone) return false;
    if (filter === "warn" && !a.warn) return false;
    if (q) {
      const hay = `${a.id} ${a.user} ${a.charName} ${a.partnerUser} ${a.note} ${a.status} ${a.warn}`.toLowerCase();
      if (!hay.includes(q)) return false;
    }
    return true;
  });
}

function fmtNum(n) {
  return Number(n || 0).toLocaleString("vi-VN");
}

function escHtml(s) {
  return String(s || "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function switchTab(tabId) {
  document.querySelectorAll(".tab-btn").forEach((b) => {
    b.classList.toggle("active", b.dataset.tab === tabId);
  });
  document.querySelectorAll(".tab-panel").forEach((p) => {
    p.classList.toggle("active", p.id === tabId);
  });
  if (typeof onLiveGridTabChange === "function") {
    onLiveGridTabChange(tabId === "tab-multilive");
  }
}

async function pollState() {
  if (pollingState) return;
  pollingState = true;
  try {
    const res = await fetch("/api/state", { cache: "no-store" });
    if (!res.ok) return;
    const data = await res.json();
    if (!data || data.ok === false) return;
    appState = data;
    const validIds = new Set((appState.accounts || []).map((a) => a.id));
    Array.from(selectedIds).forEach((id) => {
      if (!validIds.has(id)) selectedIds.delete(id);
    });
    renderTopMetrics();
    renderAccountsTable();
    renderNrStatsTable();
    renderGearTable();
    if (typeof syncMultiLiveGrid === "function") syncMultiLiveGrid();
    if (typeof syncLiveAccSelect === "function") syncLiveAccSelect();
    if (!featuresLoadedOnce && appState.global) {
      fillFeaturesForm(appState.global);
      featuresLoadedOnce = true;
    }
  } catch (e) {
  } finally {
    pollingState = false;
  }
}

function renderTopMetrics() {
  if (!appState) return;
  document.getElementById("mToday").textContent = appState.today || "--";
  const mains = (appState.accounts || []).filter((a) => a.role !== "sub");
  const runM = appState.runningMainCount !== undefined ? appState.runningMainCount : mains.filter((a) => a.running).length;
  const runS = appState.runningSubCount !== undefined ? appState.runningSubCount : (appState.accounts || []).filter((a) => a.role === "sub" && a.running).length;
  const mainTot = appState.mainCount !== undefined ? appState.mainCount : mains.length;
  document.getElementById("mRunning").textContent = `${runM} Chính${runS > 0 ? ` (+${runS} Phụ)` : ""} / ${mainTot}`;
  document.getElementById("badgeAccCount").textContent = mains.length;
  document.getElementById("badgeGearCount").textContent = (appState.gearPacks || []).length;
  const badgeLive = document.getElementById("badgeLiveCount");
  if (badgeLive) badgeLive.textContent = appState.runningCount || 0;

  const tot = appState.totals || {};
  document.getElementById("mTotalBalls").textContent = `${fmtNum(tot.ballTotal || 0)} viên`;

  const qltkMb = appState.qltkRamMb !== undefined ? appState.qltkRamMb : (appState.goRamMb || 0);
  const swarmMb = appState.swarmRamMb !== undefined ? appState.swarmRamMb : (appState.jvmWorkingSetMb || appState.jvmProcessMb || 0);
  document.getElementById("mRam").textContent = `QLTK ${qltkMb}M + Swarm ${swarmMb}M`;

  const btnBatch = document.getElementById("btnBatchToggle");
  if (appState.batchOn) {
    btnBatch.textContent = "⏹ DỪNG CHẠY CUỐN CHIẾU";
    btnBatch.className = "btn btn-danger btn-lg";
  } else {
    btnBatch.textContent = "🚀 BẬT CHẠY CUỐN CHIẾU";
    btnBatch.className = "btn btn-primary btn-lg";
  }
  const bTxt = appState.batchText || (appState.batchOn ? "Đang điều phối luồng..." : "Đang tắt cuốn chiếu");
  const lblBatch = document.getElementById("lblBatchStatus");
  if (appState.batchOn && !(appState.gearPacks || []).length && bTxt.includes("chưa có gói trang bị")) {
    lblBatch.innerHTML =
      `${escHtml(bTxt)} ` +
      `<button type="button" class="btn btn-sm btn-success" style="margin-left:6px;" onclick="quickEnableNoGdAndRun()">⚡ Bật tự mặc đồ &amp; Chạy luôn</button>`;
  } else {
    lblBatch.textContent = bTxt;
  }

  const g = appState.global || {};
  if (document.activeElement !== document.getElementById("inThreads")) {
    document.getElementById("inThreads").value = g["windt.threads"] || "3";
  }
  if (document.activeElement !== document.getElementById("inFrom")) {
    document.getElementById("inFrom").value = g["windt.from"] || "1";
  }
  if (document.activeElement !== document.getElementById("inTo")) {
    document.getElementById("inTo").value = g["windt.to"] || "0";
  }
  const optOn = g["windt.opt"] === "1";
  const btnOpt = document.getElementById("btnOptMode");
  btnOpt.textContent = optOn ? "🍃 Chế độ Siêu Nhẹ VPS: BẬT" : "🍃 Chế độ Siêu Nhẹ VPS: TẮT";
  btnOpt.className = optOn ? "btn btn-cyan" : "btn btn-outline";

  const capStatsEl = document.getElementById("lblCapStats");
  if (capStatsEl && appState.captcha) {
    const c = appState.captcha;
    const parts = [`Đã giải: ${c.right || 0} đúng`, `${c.wrong || 0} sai`];
    if (c.errors) parts.push(`${c.errors} lỗi`);
    if (c.lastNote) parts.push(c.lastNote);
    capStatsEl.textContent = parts.join(" • ");
  }

  populateServerSelect(appState.servers || []);
}

function populateServerSelect(servers) {
  const sel = document.getElementById("inServer");
  if (!sel || sel.options.length === servers.length) return;
  sel.innerHTML = servers.map((s, idx) => `<option value="${idx}">${escHtml(s)}</option>`).join("");
}

function renderAccountsTable() {
  if (!appState) return;
  const tb = document.getElementById("tbAccounts");
  const list = getFilteredAccounts();

  const html = list
    .map((a, idx) => {
      const rowCls = a.running ? "row-running" : a.dayDone ? "row-done" : "";
      const roleTag =
        a.role === "gom"
          ? `<span class="vip-tag">ACC GOM</span>`
          : a.role === "sub"
          ? `<span class="badge">PHỤ</span>`
          : "";
      const partnerHtml =
        a.role === "main"
          ? a.partnerUser
            ? `<div><strong>${escHtml(a.partnerUser)}</strong> ${
                a.partnerRunning ? '<span class="text-green">● Online</span>' : '<span class="text-muted">○ Chờ</span>'
              }</div><small class="text-muted">${escHtml(a.partnerPhase || "")}</small>`
            : `<span class="text-muted">Không dùng</span>`
          : a.partnerUser
          ? `<small>Phụ của ${escHtml(a.partnerUser)}</small>`
          : "-";

      const balls = a.balls || [0, 0, 0, 0, 0, 0, 0];
      const ballBadges = balls
        .map((cnt, i) => (cnt > 0 ? `<span class="badge text-gold">${i + 1}⭐:${cnt}</span>` : ""))
        .filter(Boolean)
        .join(" ");

      const warnHtml = a.warn
        ? `<div class="text-danger" title="${escHtml(a.warnHint || a.warn)}">⚠ ${escHtml(a.warn)}</div>`
        : "";
      const mapText = a.map ? `<div><small class="text-cyan">📍 ${escHtml(a.map)} (Khu ${escHtml(a.zone)})</small></div>` : "";
      const gomEpBtn =
        a.role === "gom"
          ? `<button class="btn btn-sm ${a.epBusy ? "btn-warn" : "btn-cyan"}" onclick="accAction('${a.id}','gom_ep')" title="Rút rương & Ép Ngọc Rồng tại Bà Hạt Mít">${
              a.epBusy ? "⏹ Dừng Ép" : "🔮 Ép NR"
            }</button>`
          : "";

      return `<tr class="${rowCls}">
        <td><input type="checkbox" class="row-chk" data-id="${escHtml(a.id)}" onchange="toggleSelectOne('${a.id}', this.checked)" /></td>
        <td>${idx + 1}</td>
        <td>
          <div><strong>${escHtml(a.user || a.id)}</strong> ${roleTag}</div>
          <small class="text-muted">${escHtml(a.charName)} • ${escHtml(a.serverName)}</small>
          ${a.note ? `<div><small class="text-gold">📝 ${escHtml(a.note)}</small></div>` : ""}
        </td>
        <td>${partnerHtml}</td>
        <td>${a.gearPack ? `<span class="badge text-cyan">🛡️ ${escHtml(a.gearPack)}</span>` : '<span class="text-muted">-</span>'}</td>
        <td><strong class="${a.dayDone ? "text-green" : "text-gold"}">${a.runs}/${a.maxRuns}</strong></td>
        <td>
          <div><strong>${escHtml(a.status)}</strong></div>
          ${mapText}
          ${warnHtml}
        </td>
        <td>
          <div><strong class="text-gold">${fmtNum(a.ballTotal)} viên</strong></div>
          <div>${ballBadges || '<small class="text-muted">Chưa có</small>'}</div>
        </td>
        <td>
          <div class="text-green">💎 ${fmtNum(a.gem)} | <span class="text-pink">🌺 ${fmtNum(a.ruby)}</span></div>
          <small class="text-gold">🪙 ${fmtNum(a.gold)}</small>
        </td>
        <td><small>${escHtml(a.proxy || "Mạng gốc")}</small></td>
        <td>
          <div class="btn-group">
            ${
              a.running
                ? `<button class="btn btn-sm btn-warn" onclick="accAction('${a.id}','stop')">⏹ Tắt</button>`
                : `<button class="btn btn-sm btn-success" onclick="accAction('${a.id}','start')">▶ Mở</button>`
            }
            ${gomEpBtn}
            <button class="btn btn-sm btn-primary" onclick="openLiveView('${a.id}')" title="Xem Live 2D Canvas trên web">👁 Live</button>
            <button class="btn btn-sm btn-cyan" onclick="openNativeViewer('${a.id}')" title="Mở cửa sổ game 2D GDI gốc (nro-viewer.exe)">🖥</button>
            <button class="btn btn-sm" onclick="inspectBag('${a.id}')" title="Xem Túi & Rương">🎒</button>
            <button class="btn btn-sm" onclick="inspectLog('${a.id}')" title="Xem Nhật Ký">📜</button>
            <button class="btn btn-sm" onclick="openEditModal('${a.id}')" title="Sửa">✏</button>
          </div>
        </td>
      </tr>`;
    })
    .join("");
  updateTableHtml(tb, html);
  syncAccountCheckboxes(list);
}

function renderNrStatsTable() {
  if (!appState) return;
  const tb = document.getElementById("tbNrStats");
  const tot = appState.totals || {};
  const tbBalls = tot.balls || [0, 0, 0, 0, 0, 0, 0];
  let html = `<tr style="background:#1c2b47;font-weight:700;">
    <td colspan="5">∑ TỔNG TOÀN DÀN</td>
    ${tbBalls.map((c) => `<td class="text-gold">${fmtNum(c)}</td>`).join("")}
    <td class="text-gold">${fmtNum(tot.ballTotal)}</td>
    <td class="text-green">${fmtNum(tot.gem)}</td>
    <td class="text-pink">${fmtNum(tot.ruby)}</td>
    <td class="text-gold">${fmtNum(tot.gold)}</td>
    <td>-</td>
  </tr>`;

  const mains = (appState.accounts || []).filter((a) => a.role !== "sub");
  html += mains
    .map((a, idx) => {
      const b = a.balls || [0, 0, 0, 0, 0, 0, 0];
      const roleCell =
        a.role === "gom"
          ? `<span class="vip-tag">GOM</span> <button class="btn btn-sm ${a.epBusy ? "btn-warn" : "btn-cyan"}" onclick="accAction('${a.id}','gom_ep')">${
              a.epBusy ? "⏹ Dừng Ép" : "🔮 Ép NR"
            }</button>`
          : "CHÍNH";
      return `<tr>
        <td>${idx + 1}</td>
        <td><strong>${escHtml(a.user)}</strong></td>
        <td>${escHtml(a.charName)}</td>
        <td>${escHtml(a.serverName)}</td>
        <td>${roleCell}</td>
        ${b.map((c) => `<td>${fmtNum(c)}</td>`).join("")}
        <td class="text-gold"><strong>${fmtNum(a.ballTotal)}</strong></td>
        <td class="text-green">${fmtNum(a.gem)}</td>
        <td class="text-pink">${fmtNum(a.ruby)}</td>
        <td class="text-gold">${fmtNum(a.gold)}</td>
        <td>${a.bagUsed}/${a.bagMax} • R:${a.boxUsed}/${a.boxMax}</td>
      </tr>`;
    })
    .join("");
  updateTableHtml(tb, html);
}

function renderGearTable() {
  if (!appState) return;
  const sel = document.getElementById("selGearHolder");
  const runningMains = (appState.accounts || []).filter((a) => a.role === "main" && a.inGame);
  const sig = runningMains.map((a) => `${a.id}:${a.user}:${a.charName}`).join("|");
  if (sel.dataset.sig !== sig) {
    const prevVal = sel.value;
    sel.innerHTML =
      `<option value="">-- Chọn acc đang trong game để quét đồ --</option>` +
      runningMains.map((a) => `<option value="${a.id}">${escHtml(a.user)} (${escHtml(a.charName)})</option>`).join("");
    sel.dataset.sig = sig;
    if (prevVal && runningMains.some((a) => a.id === prevVal)) {
      sel.value = prevVal;
    }
  }

  const tb = document.getElementById("tbGearPacks");
  const packs = appState.gearPacks || [];
  let html;
  if (!packs.length) {
    html = `<tr><td colspan="8" class="text-muted">Chưa có gói trang bị nào. Hãy mở 1 acc đang mặc sét đồ vào game rồi bấm "Tạo Gói Đồ".</td></tr>`;
  } else {
    const genders = ["Trái Đất", "Namek", "Xayda"];
    html = packs
      .map(
        (p) => `<tr>
        <td>#${p.id}</td>
        <td><strong>${escHtml(p.name)}</strong></td>
        <td>${escHtml(p.server)}</td>
        <td>${genders[p.gender] || "Mọi hệ"}</td>
        <td><span class="badge text-cyan">${escHtml(p.holder)}</span></td>
        <td>${escHtml(p.state || "Sẵn sàng")}</td>
        <td><small>${escHtml(p.itemsText)}</small></td>
        <td><button class="btn btn-sm btn-danger" onclick="removeGearPack(${p.id})">🗑 Xóa gói</button></td>
      </tr>`
      )
      .join("");
  }
  updateTableHtml(tb, html);
}

document.addEventListener("DOMContentLoaded", () => {
  pollState();
  setInterval(pollState, 1000);
});
