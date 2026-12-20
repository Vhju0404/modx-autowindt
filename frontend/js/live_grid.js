let multiLiveActive = false;
let gridPaused = false;
let gridSizeW = parseInt(localStorage.getItem("windt.gridSize") || "260", 10) || 260;
let gridFps = parseInt(localStorage.getItem("windt.gridFps") || "6", 10) || 6;
let gridFilter = localStorage.getItem("windt.gridFilter") || "all";
let gridPollTimer = null;
let gridCursor = 0;
let gridInflight = 0;
const GRID_MAX_INFLIGHT = 4;
const gridLastFetchAt = new Map();
const gridCards = new Map();

function getGridAccounts() {
  if (!appState || !Array.isArray(appState.accounts)) return [];
  const running = appState.accounts.filter((a) => a.running);
  if (gridFilter === "main") {
    return running.filter((a) => a.role !== "sub");
  }
  const byId = new Map(running.map((a) => [a.id, a]));
  const ordered = [];
  const used = new Set();
  for (const a of running) {
    if (a.role === "sub" || used.has(a.id)) continue;
    ordered.push(a);
    used.add(a.id);
    if (a.partnerId && byId.has(a.partnerId) && !used.has(a.partnerId)) {
      ordered.push(byId.get(a.partnerId));
      used.add(a.partnerId);
    }
  }
  for (const a of running) {
    if (!used.has(a.id)) ordered.push(a);
  }
  return ordered;
}

function onLiveGridTabChange(active) {
  multiLiveActive = !!active;
  const grid = document.getElementById("multiLiveGrid");
  if (!multiLiveActive) {
    stopMultiLiveLoop();
    Array.from(gridCards.keys()).forEach((id) => {
      if (id !== currentLiveId && typeof detachWebLive === "function") detachWebLive(id);
    });
    return;
  }
  applyGridSelectDefaults();
  syncMultiLiveGrid();
  startMultiLiveLoop();
  if (grid) grid.scrollTop = 0;
}

function applyGridSelectDefaults() {
  const sf = document.getElementById("selGridFilter");
  const ss = document.getElementById("selGridSize");
  const sp = document.getElementById("selGridFps");
  if (sf) sf.value = gridFilter;
  if (ss) ss.value = String(gridSizeW);
  if (sp) sp.value = String(gridFps);
}

function setGridFilter(v) {
  gridFilter = v === "main" ? "main" : "all";
  localStorage.setItem("windt.gridFilter", gridFilter);
  syncMultiLiveGrid();
}

function setGridSize(v) {
  gridSizeW = Math.max(180, Math.min(340, parseInt(v, 10) || 260));
  localStorage.setItem("windt.gridSize", String(gridSizeW));
  const h = Math.round((gridSizeW * 360) / 320);
  gridCards.forEach((entry) => {
    entry.card.style.width = `${gridSizeW + 14}px`;
    entry.screenBox.style.width = `${gridSizeW}px`;
    entry.screenBox.style.height = `${h}px`;
  });
}

function setGridFps(v) {
  gridFps = Math.max(2, Math.min(20, parseInt(v, 10) || 6));
  localStorage.setItem("windt.gridFps", String(gridFps));
  if (multiLiveActive && !gridPaused) startMultiLiveLoop();
}

function toggleGridPause() {
  gridPaused = !gridPaused;
  const btn = document.getElementById("btnGridPause");
  if (btn) {
    btn.textContent = gridPaused ? "▶ Tiếp Tục Hình" : "⏸ Tạm Dừng Hình";
    btn.className = gridPaused ? "btn btn-sm btn-success" : "btn btn-sm btn-outline";
  }
  if (multiLiveActive && !gridPaused) startMultiLiveLoop();
}

function createGridCard(acc) {
  const h = Math.round((gridSizeW * 360) / 320);
  const card = document.createElement("div");
  card.className = "grid-card";
  card.style.width = `${gridSizeW + 14}px`;
  card.dataset.accId = acc.id;

  const head = document.createElement("div");
  head.className = "grid-card-head";
  const titleWrap = document.createElement("div");
  titleWrap.className = "grid-card-title";
  const nameEl = document.createElement("strong");
  const metaEl = document.createElement("small");
  titleWrap.appendChild(nameEl);
  titleWrap.appendChild(metaEl);

  const badgeEl = document.createElement("span");
  badgeEl.className = "badge";
  head.appendChild(titleWrap);
  head.appendChild(badgeEl);

  const screenBox = document.createElement("div");
  screenBox.className = "grid-screen";
  screenBox.tabIndex = 0;
  screenBox.style.width = `${gridSizeW}px`;
  screenBox.style.height = `${h}px`;

  const canvas = document.createElement("canvas");
  canvas.width = 320;
  canvas.height = 360;
  canvas.style.width = "100%";
  canvas.style.height = "100%";
  canvas.style.display = "block";
  canvas.style.cursor = "crosshair";
  canvas.addEventListener("mousedown", (ev) => {
    ev.preventDefault();
    if (typeof handleCanvasClick === "function") handleCanvasClick(acc.id, canvas, ev);
  });
  canvas.addEventListener("dblclick", () => openLiveView(acc.id));

  const overlay = document.createElement("div");
  overlay.className = "grid-overlay";
  overlay.textContent = "Đang tải dữ liệu Rust Live...";
  screenBox.appendChild(canvas);
  screenBox.appendChild(overlay);

  const foot = document.createElement("div");
  foot.className = "grid-card-foot";
  const statusEl = document.createElement("div");
  statusEl.className = "grid-status";
  const actionsEl = document.createElement("div");
  actionsEl.className = "grid-actions";
  actionsEl.innerHTML =
    `<button type="button" class="btn btn-sm btn-primary" title="Phóng to Live Canvas">🔍 Phóng</button>` +
    `<button type="button" class="btn btn-sm btn-cyan" title="Mở cửa sổ game GDI gốc (nro-viewer.exe)">🖥</button>` +
    `<button type="button" class="btn btn-sm" title="Xem nhật ký">📜</button>` +
    `<button type="button" class="btn btn-sm btn-danger" title="Tắt acc này">⏹</button>`;
  const btns = actionsEl.querySelectorAll("button");
  btns[0].onclick = () => openLiveView(acc.id);
  btns[1].onclick = () => openNativeViewer(acc.id);
  btns[2].onclick = () => inspectLog(acc.id);
  btns[3].onclick = () => accAction(acc.id, "stop");

  foot.appendChild(statusEl);
  foot.appendChild(actionsEl);
  card.appendChild(head);
  card.appendChild(screenBox);
  card.appendChild(foot);

  return { card, nameEl, metaEl, badgeEl, screenBox, canvas, overlay, statusEl, busy: false };
}

function updateGridCard(entry, acc) {
  const roleTxt = acc.role === "sub" ? "PHỤ" : acc.role === "gom" ? "GOM" : `${acc.runs}/${acc.maxRuns}`;
  const title = acc.charName && acc.charName !== acc.user ? `${acc.charName} (${acc.user})` : (acc.user || acc.id);
  entry.nameEl.textContent = title;
  entry.nameEl.title = title;
  const mapPart = acc.map ? `${acc.map} K${acc.zone >= 0 ? acc.zone : "?"}` : (acc.serverName || "");
  entry.metaEl.textContent = mapPart ? `📍 ${mapPart}` : acc.serverName || "";
  entry.badgeEl.textContent = roleTxt;
  entry.badgeEl.className = `badge ${acc.role === "sub" ? "grid-badge-sub" : acc.role === "gom" ? "grid-badge-gom" : "grid-badge-main"}`;
  entry.statusEl.textContent = acc.status || "Đang chạy";
  entry.statusEl.title = acc.status || "";
}

function disposeGridCard(id) {
  const entry = gridCards.get(id);
  if (!entry) return;
  entry.card.remove();
  gridCards.delete(id);
  gridLastFetchAt.delete(id);
}

function syncMultiLiveGrid() {
  if (!multiLiveActive) return;
  const grid = document.getElementById("multiLiveGrid");
  if (!grid) return;
  const list = getGridAccounts();
  const activeIds = new Set(list.map((a) => a.id));

  Array.from(gridCards.keys()).forEach((id) => {
    if (!activeIds.has(id)) disposeGridCard(id);
  });

  if (!list.length) {
    if (!grid.querySelector(".grid-empty")) {
      grid.innerHTML =
        `<div class="grid-empty">` +
        `<h3>Chưa có tab game nào đang mở</h3>` +
        `<p>Bấm <strong>🚀 BẬT CHẠY CUỐN CHIẾU</strong> ở trên hoặc bấm <strong>▶ Mở</strong> ở Tab 1 để các màn hình game hiện thành lưới tại đây.</p>` +
        `<div class="btn-group" style="justify-content:center;margin-top:8px;">` +
        `<button class="btn btn-primary" onclick="toggleBatchAuto()">🚀 Bật Chạy Cuốn Chiếu Ngay</button>` +
        `<button class="btn btn-outline" onclick="switchTab('tab-accounts')">📋 Về Tab Danh Sách</button>` +
        `</div></div>`;
    }
    return;
  }

  const emptyEl = grid.querySelector(".grid-empty");
  if (emptyEl) emptyEl.remove();

  list.forEach((acc) => {
    let entry = gridCards.get(acc.id);
    if (!entry) {
      entry = createGridCard(acc);
      gridCards.set(acc.id, entry);
      grid.appendChild(entry.card);
    }
    updateGridCard(entry, acc);
  });

  const info = document.getElementById("lblGridInfo");
  if (info) {
    info.textContent = `Đang xem ${list.length} tab • ${gridSizeW}px • ${gridFps} FPS (Bấm vào ô để điều khiển, 🖥 mở cửa sổ GDI)`;
  }
}

function startMultiLiveLoop() {
  stopMultiLiveLoop();
  const tickMs = Math.max(40, Math.floor(1000 / Math.max(2, gridFps) / 2));
  gridPollTimer = setInterval(pumpGridFrames, tickMs);
  pumpGridFrames();
}

function stopMultiLiveLoop() {
  if (gridPollTimer) {
    clearInterval(gridPollTimer);
    gridPollTimer = null;
  }
}

function pumpGridFrames() {
  if (!multiLiveActive || gridPaused || document.hidden) return;
  const ids = Array.from(gridCards.keys());
  if (!ids.length) return;
  const minGap = Math.max(80, Math.floor(1000 / Math.max(2, gridFps)));
  const now = Date.now();
  let tried = 0;
  while (gridInflight < GRID_MAX_INFLIGHT && tried < ids.length) {
    const id = ids[gridCursor % ids.length];
    gridCursor = (gridCursor + 1) % ids.length;
    tried++;
    const last = gridLastFetchAt.get(id) || 0;
    if (now - last < minGap) continue;
    fetchOneGridFrame(id);
  }
}

async function fetchOneGridFrame(accId) {
  const entry = gridCards.get(accId);
  if (!entry || entry.busy) return;
  entry.busy = true;
  gridInflight++;
  gridLastFetchAt.set(accId, Date.now());
  try {
    const res = await fetch(`/api/live/json?id=${encodeURIComponent(accId)}&t=${Date.now()}`, { cache: "no-store" });
    if (!multiLiveActive || !gridCards.has(accId)) return;
    if (res.ok) {
      const data = await res.json();
      if (data && data.payload && typeof renderLiveFrameOnCanvas === "function") {
        renderLiveFrameOnCanvas(entry.canvas, accId, data.payload);
        entry.overlay.classList.add("hidden");
      } else {
        entry.overlay.classList.remove("hidden");
      }
    } else {
      entry.overlay.classList.remove("hidden");
    }
  } catch (e) {
    if (entry && entry.overlay) entry.overlay.classList.remove("hidden");
  } finally {
    entry.busy = false;
    gridInflight = Math.max(0, gridInflight - 1);
  }
}

window.addEventListener("beforeunload", () => {
  stopMultiLiveLoop();
  Array.from(gridCards.keys()).forEach(disposeGridCard);
});
