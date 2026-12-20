let currentLiveId = "";
let currentLiveFps = 15;
let livePollTimer = null;
let liveBusy = false;
let liveInvTab = ""; // "" | "bag" | "box"
const liveTileCache = new Map(); // accId -> { mapSeq, tmw, tmh, bytes }
const liveLastCamera = new Map(); // accId -> { camX, camY, scale, payload }

function openLiveView(accId, label) {
  if (currentLiveId && currentLiveId !== accId) {
    detachWebLive(currentLiveId);
  }
  currentLiveId = accId;
  if (!label && typeof appState === "object" && appState && Array.isArray(appState.accounts)) {
    const found = appState.accounts.find((x) => x.id === accId);
    if (found) label = found.user || found.charName || accId;
  }
  const pane = document.getElementById("livePane");
  const title = document.getElementById("liveTitle");
  const sub = document.getElementById("liveSubtitle");
  pane.classList.remove("hidden");
  title.textContent = "👁 Live: " + (label || accId);
  sub.textContent = "Rust 2D Canvas • " + currentLiveFps + " FPS";
  syncLiveAccSelect();
  startLiveStream();
  const box = document.getElementById("liveBox");
  if (box) box.focus();
}

async function openNativeViewer(accId) {
  if (!accId) return;
  try {
    const res = await fetch("/api/live/open", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: accId }),
    });
    const j = await res.json().catch(() => null);
    if (!res.ok || (j && j.ok === false)) {
      alert((j && j.error) || "Không thể mở cửa sổ nro-viewer.exe");
    }
  } catch (e) {
    alert("Lỗi gọi /api/live/open: " + e);
  }
}

async function openNativeGrid() {
  try {
    await fetch("/api/live/grid", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: "{}",
    });
  } catch (e) {}
}

function detachWebLive(accId) {
  if (!accId) return;
  fetch("/api/live/close", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ id: accId }),
  }).catch(() => {});
}

function syncLiveAccSelect() {
  const sel = document.getElementById("liveAccSwitch");
  if (!sel || typeof appState !== "object" || !appState || !Array.isArray(appState.accounts)) return;
  const list = appState.accounts.filter((x) => x.running || x.id === currentLiveId);
  const sig = list.map((x) => `${x.id}:${x.charName}:${x.map}:${x.role}:${currentLiveId}`).join("|");
  if (sel.dataset.sig === sig) {
    sel.value = currentLiveId;
    return;
  }
  sel.dataset.sig = sig;
  sel.innerHTML = list
    .map((x) => {
      const nm = x.charName && x.charName !== x.user ? `${x.charName} (${x.user})` : (x.user || x.id);
      const tag = x.role === "sub" ? "[PHỤ]" : x.role === "gom" ? "[GOM]" : `[${x.runs}/${x.maxRuns}]`;
      const mp = x.map ? ` • ${x.map}` : "";
      return `<option value="${x.id}">${tag} ${nm}${mp}</option>`;
    })
    .join("");
  sel.value = currentLiveId;
}

function switchLiveAcc(accId) {
  if (!accId || accId === currentLiveId) return;
  openLiveView(accId);
}

function closeLiveView() {
  const prev = currentLiveId;
  currentLiveId = "";
  stopLiveStream();
  if (prev) detachWebLive(prev);
  document.getElementById("livePane").classList.add("hidden");
}

function changeLiveFps(fpsVal) {
  currentLiveFps = Math.max(2, Math.min(25, parseInt(fpsVal, 10) || 15));
  const sub = document.getElementById("liveSubtitle");
  if (sub) sub.textContent = "Rust 2D Canvas • " + currentLiveFps + " FPS";
  if (currentLiveId) startLiveStream();
}

function startLiveStream() {
  stopLiveStream();
  if (!currentLiveId) return;
  const overlay = document.getElementById("liveOverlay");
  if (overlay) overlay.classList.remove("hidden");
  const interval = Math.max(60, Math.floor(1000 / currentLiveFps));
  const tick = async () => {
    if (!currentLiveId || liveBusy || document.hidden) return;
    liveBusy = true;
    try {
      const res = await fetch(`/api/live/json?id=${encodeURIComponent(currentLiveId)}&t=${Date.now()}`, { cache: "no-store" });
      if (!res.ok) return;
      const data = await res.json();
      if (!currentLiveId) return;
      if (data && data.payload) {
        const canvas = document.getElementById("liveCanvas");
        if (canvas) renderLiveFrameOnCanvas(canvas, currentLiveId, data.payload);
        renderLiveMenuBar(currentLiveId, data.payload);
        renderLiveControls(currentLiveId, data.payload);
        if (overlay) overlay.classList.add("hidden");
      } else if (overlay) {
        overlay.classList.remove("hidden");
      }
    } catch (e) {
      if (overlay) overlay.classList.remove("hidden");
    } finally {
      liveBusy = false;
    }
  };
  tick();
  livePollTimer = setInterval(tick, interval);
}

function stopLiveStream() {
  if (livePollTimer) {
    clearInterval(livePollTimer);
    livePollTimer = null;
  }
  liveBusy = false;
  const bar = document.getElementById("liveMenuBar");
  if (bar) bar.innerHTML = "";
}

function decodeTilesB64(b64) {
  try {
    const bin = atob(b64);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  } catch (e) {
    return null;
  }
}

function renderLiveFrameOnCanvas(canvas, accId, p) {
  const ctx = canvas.getContext("2d");
  if (!ctx || !p) return;
  const W = canvas.width || 320;
  const H = canvas.height || 360;

  // Cache tilemap bytes per map_seq
  if (p.tiles_b64 && p.tmw > 0 && p.tmh > 0) {
    const bytes = decodeTilesB64(p.tiles_b64);
    if (bytes) {
      liveTileCache.set(accId, { mapSeq: p.map_seq, tmw: p.tmw, tmh: p.tmh, bytes });
    }
  }
  const tileEntry = liveTileCache.get(accId);
  const mapW = Math.max(480, (p.tmw || 50) * 24);
  const mapH = Math.max(360, (p.tmh || 18) * 24);
  const scale = Math.min(1, W / 420);
  const viewW = W / scale;
  const viewH = H / scale;
  const camX = Math.max(0, Math.min(Math.max(0, mapW - viewW), (p.cx || 0) - viewW * 0.5));
  const camY = Math.max(0, Math.min(Math.max(0, mapH - viewH), (p.cy || 0) - viewH * 0.62));
  liveLastCamera.set(accId, { camX, camY, scale, payload: p });

  // Sky background
  const grad = ctx.createLinearGradient(0, 0, 0, H);
  const inCamp = p.map_id >= 53 && p.map_id <= 62;
  grad.addColorStop(0, inCamp ? "#1b1428" : "#0b1a30");
  grad.addColorStop(1, inCamp ? "#2c1e38" : "#132944");
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, W, H);

  ctx.save();
  ctx.scale(scale, scale);
  ctx.translate(-camX, -camY);

  // Grid ground tiles (`ô kẻ` ultra-lightweight, zero sprite lag)
  if (tileEntry && tileEntry.mapSeq === p.map_seq && tileEntry.bytes) {
    const { tmw, tmh, bytes } = tileEntry;
    const c0 = Math.max(0, Math.floor(camX / 24));
    const c1 = Math.min(tmw - 1, Math.ceil((camX + viewW) / 24));
    const r0 = Math.max(0, Math.floor(camY / 24));
    const r1 = Math.min(tmh - 1, Math.ceil((camY + viewH) / 24));
    ctx.fillStyle = inCamp ? "#3b2e52" : "#284a3b";
    ctx.strokeStyle = inCamp ? "#2a1f3d" : "#1c362b";
    ctx.lineWidth = 1;
    for (let r = r0; r <= r1; r++) {
      const rowOff = r * tmw;
      for (let c = c0; c <= c1; c++) {
        if (bytes[rowOff + c] > 0) {
          ctx.fillRect(c * 24, r * 24, 24, 24);
          ctx.strokeRect(c * 24 + 0.5, r * 24 + 0.5, 23, 23);
        }
      }
    }
  } else {
    const floorY = (p.cy || 336) + 4;
    ctx.fillStyle = inCamp ? "#3c2f4f" : "#224536";
    ctx.fillRect(camX, floorY, viewW, mapH - floorY + 200);
    ctx.strokeStyle = "#4ade80";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(camX, floorY);
    ctx.lineTo(camX + viewW, floorY);
    ctx.stroke();
  }

  // Waypoints
  if (Array.isArray(p.waypoints)) {
    ctx.fillStyle = "rgba(56, 189, 248, 0.25)";
    ctx.strokeStyle = "#38bdf8";
    ctx.lineWidth = 1.5;
    for (const wp of p.waypoints) {
      const w = Math.max(18, (wp.max_x || 0) - (wp.min_x || 0));
      const h = Math.max(40, (wp.max_y || 0) - (wp.min_y || 0));
      ctx.fillRect(wp.min_x, wp.min_y, w, h);
      ctx.strokeRect(wp.min_x, wp.min_y, w, h);
    }
  }

  // NPCs
  if (Array.isArray(p.npcs)) {
    for (const n of p.npcs) {
      ctx.fillStyle = "#facc15";
      ctx.fillRect(n.x - 9, n.y - 30, 18, 30);
      ctx.font = "bold 11px Segoe UI, sans-serif";
      ctx.textAlign = "center";
      ctx.fillStyle = "#fef08a";
      ctx.fillText(n.name || `NPC#${n.id}`, n.x, n.y - 35);
    }
  }

  // Ground items / Dragon Balls
  if (Array.isArray(p.items)) {
    for (const it of p.items) {
      const isBall = it.tpl >= 14 && it.tpl <= 20;
      ctx.fillStyle = isBall ? "#fb923c" : "#fde047";
      ctx.beginPath();
      ctx.arc(it.x, it.y - 6, isBall ? 7 : 4.5, 0, Math.PI * 2);
      ctx.fill();
      if (isBall) {
        ctx.font = "bold 10px Segoe UI, sans-serif";
        ctx.textAlign = "center";
        ctx.fillStyle = "#fed7aa";
        ctx.fillText(`${it.tpl - 13}⭐`, it.x, it.y - 16);
      }
    }
  }

  // Mobs
  if (Array.isArray(p.mobs)) {
    for (const m of p.mobs) {
      if (m.is_die || m.hp <= 0) continue;
      const isTarget = p.target_mob_id === m.id;
      ctx.fillStyle = m.tpl === 22 ? "#f97316" : (isTarget ? "#ef4444" : "#fb7185");
      ctx.fillRect(m.x - 10, m.y - 24, 20, 24);
      if (m.max_hp > 0) {
        const pct = Math.max(0, Math.min(1, m.hp / m.max_hp));
        ctx.fillStyle = "#111827";
        ctx.fillRect(m.x - 14, m.y - 31, 28, 4);
        ctx.fillStyle = "#ef4444";
        ctx.fillRect(m.x - 14, m.y - 31, Math.round(28 * pct), 4);
      }
    }
  }

  // Other characters & Camp Bosses (`id < 0`)
  if (Array.isArray(p.others)) {
    for (const o of p.others) {
      if (o.is_die) continue;
      const isBoss = o.id < 0;
      ctx.fillStyle = isBoss ? "#d946ef" : "#60a5fa";
      ctx.fillRect(o.x - 10, o.y - 32, 20, 32);
      ctx.font = "bold 11px Segoe UI, sans-serif";
      ctx.textAlign = "center";
      ctx.fillStyle = isBoss ? "#f5d0fe" : "#bfdbfe";
      ctx.fillText(o.name || (isBoss ? "BOSS" : "Player"), o.x, o.y - 42);
      if (o.max_hp > 0) {
        const pct = Math.max(0, Math.min(1, o.hp / o.max_hp));
        ctx.fillStyle = "#111827";
        ctx.fillRect(o.x - 18, o.y - 38, 36, 4);
        ctx.fillStyle = isBoss ? "#e879f9" : "#38bdf8";
        ctx.fillRect(o.x - 18, o.y - 38, Math.round(36 * pct), 4);
      }
    }
  }

  // Local player
  ctx.fillStyle = p.is_die ? "#6b7280" : "#22c55e";
  ctx.fillRect(p.cx - 10, p.cy - 34, 20, 34);
  ctx.strokeStyle = "#ffffff";
  ctx.lineWidth = 1.5;
  ctx.strokeRect(p.cx - 10, p.cy - 34, 20, 34);
  ctx.font = "bold 12px Segoe UI, sans-serif";
  ctx.textAlign = "center";
  ctx.fillStyle = "#86efac";
  ctx.fillText(p.char_name || "Me", p.cx, p.cy - 40);

  ctx.restore();

  // Top HUD bar
  ctx.fillStyle = "rgba(8, 12, 24, 0.82)";
  ctx.fillRect(0, 0, W, 44);
  ctx.font = "bold 11px Segoe UI, sans-serif";
  ctx.textAlign = "left";
  ctx.fillStyle = "#38bdf8";
  ctx.fillText(`${p.map_name || ("Map " + p.map_id)} [M${p.map_id} K${p.zone_id}]`, 6, 14);
  ctx.fillStyle = "#e2e8f0";
  ctx.fillText(`(${p.cx},${p.cy}) • Hits:${p.total_hits || 0}`, 6, 28);

  // HP & KI bars
  const hpPct = p.hp_max > 0 ? Math.max(0, Math.min(1, p.hp / p.hp_max)) : 0;
  const mpPct = p.mp_max > 0 ? Math.max(0, Math.min(1, p.mp / p.mp_max)) : 0;
  ctx.fillStyle = "#1f2937";
  ctx.fillRect(W - 104, 6, 98, 10);
  ctx.fillStyle = "#ef4444";
  ctx.fillRect(W - 104, 6, Math.round(98 * hpPct), 10);
  ctx.fillStyle = "#1f2937";
  ctx.fillRect(W - 104, 20, 98, 8);
  ctx.fillStyle = "#3b82f6";
  ctx.fillRect(W - 104, 20, Math.round(98 * mpPct), 8);

  // Bottom status bar
  ctx.fillStyle = "rgba(8, 12, 24, 0.86)";
  ctx.fillRect(0, H - 24, W, 24);
  ctx.font = "11px Segoe UI, sans-serif";
  ctx.fillStyle = "#a5f3fc";
  const st = String(p.status_text || "");
  ctx.fillText(st.length > 44 ? st.slice(0, 43) + "…" : st, 6, H - 8);
}

function renderLiveMenuBar(accId, p) {
  const bar = document.getElementById("liveMenuBar");
  if (!bar) return;
  const opts = Array.isArray(p.menu_options) ? p.menu_options : [];
  if (!opts.length) {
    if (bar.innerHTML) bar.innerHTML = "";
    return;
  }
  const sig = `${p.menu_npc_id}|${opts.join("|")}`;
  if (bar.dataset.sig === sig) return;
  bar.dataset.sig = sig;
  bar.innerHTML = opts
    .map((o, i) => `<button type="button" class="btn btn-sm btn-outline" onclick="sendLiveMenu('${accId}',${p.menu_npc_id || 0},${i})">${i + 1}. ${escHtml(o)}</button>`)
    .join("");
}

function sendLiveMenu(accId, npcId, idx) {
  fetch("/api/live/input", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ id: accId, type: "menu", npc_id: npcId, select: idx }),
  }).catch(() => {});
}

function handleCanvasClick(accId, canvas, ev) {
  const cam = liveLastCamera.get(accId);
  if (!cam) return;
  const rect = canvas.getBoundingClientRect();
  const cx = ((ev.clientX - rect.left) / (rect.width || canvas.width)) * canvas.width;
  const cy = ((ev.clientY - rect.top) / (rect.height || canvas.height)) * canvas.height;
  const wx = Math.round(cx / cam.scale + cam.camX);
  const wy = Math.round(cy / cam.scale + cam.camY);

  // Click near an NPC opens NPC menu directly
  const npcs = (cam.payload && cam.payload.npcs) || [];
  for (const n of npcs) {
    if (Math.abs(wx - n.x) <= 22 && Math.abs(wy - (n.y - 16)) <= 26) {
      fetch("/api/live/input", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: accId, type: "npc", npc_id: n.id }),
      }).catch(() => {});
      return;
    }
  }
  fetch("/api/live/input", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ id: accId, type: "click", x: wx, y: wy }),
  }).catch(() => {});
}

function sendLiveKey(keyCode) {
  if (!currentLiveId) return;
  const cam = liveLastCamera.get(currentLiveId);
  if (!cam || !cam.payload) return;
  let dx = 0, dy = 0;
  if (keyCode === -3) dx = -80;
  else if (keyCode === -4) dx = 80;
  else if (keyCode === -1) dy = -60;
  else if (keyCode === -2) dy = 60;
  if (dx || dy) {
    fetch("/api/live/input", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: currentLiveId, type: "click", x: (cam.payload.cx || 0) + dx, y: (cam.payload.cy || 0) + dy }),
    }).catch(() => {});
  }
}

function sendLiveCmd(type, extra) {
  if (!currentLiveId) return;
  fetch("/api/live/input", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(Object.assign({ id: currentLiveId, type }, extra || {})),
  }).catch(() => {});
}

function toggleLiveInv(tab) {
  liveInvTab = liveInvTab === tab ? "" : tab;
  const cam = liveLastCamera.get(currentLiveId);
  if (cam && cam.payload) renderLiveControls(currentLiveId, cam.payload);
}

function toggleLivePause() {
  const cam = liveLastCamera.get(currentLiveId);
  const paused = !!(cam && cam.payload && cam.payload.paused);
  sendLiveCmd(paused ? "resume" : "pause", {});
}

function toggleLiveFlag() {
  const cam = liveLastCamera.get(currentLiveId);
  const fl = (cam && cam.payload && cam.payload.c_flag) || 0;
  sendLiveCmd("flag", { flag: fl === 8 ? 0 : 8 });
}

function stepLiveZone(delta) {
  const cam = liveLastCamera.get(currentLiveId);
  const z = (cam && cam.payload && typeof cam.payload.zone_id === "number") ? cam.payload.zone_id : 0;
  const nextZ = Math.max(0, Math.min(24, z + delta));
  sendLiveCmd("zone", { zone_id: nextZ });
}

function renderLiveControls(accId, p) {
  const skBar = document.getElementById("liveSkillBar");
  if (skBar) {
    const slots = Array.isArray(p.skill_slots) ? p.skill_slots.slice(0, 6) : [];
    const skSig = slots.map((s) => `${s.tpl_id}:${s.point}:${s.active}:${Math.ceil((s.cd_left_ms || 0) / 1000)}`).join("|");
    if (skBar.dataset.sig !== skSig) {
      skBar.dataset.sig = skSig;
      skBar.innerHTML = slots
        .map((s, i) => {
          const cd = s.cd_left_ms > 200 ? ` (${Math.ceil(s.cd_left_ms / 1000)}s)` : "";
          const cls = s.active ? "btn btn-sm btn-primary" : "btn btn-sm btn-outline";
          return `<button type="button" class="${cls}" onclick="sendLiveCmd('skill',{tpl_id:${s.tpl_id}})">[${i + 1}] ${escHtml(s.name)} lv${s.point}${cd}</button>`;
        })
        .join("");
    }
  }
  const bagItems = Array.isArray(p.bag_items) ? p.bag_items : [];
  const boxItems = Array.isArray(p.box_items) ? p.box_items : [];
  const bBag = document.getElementById("btnLiveBag");
  if (bBag) bBag.textContent = `🎒 Túi ${bagItems.length}/${p.bag_max || 20}`;
  const bBox = document.getElementById("btnLiveBox");
  if (bBox) bBox.textContent = `📦 Rương ${boxItems.length}/${p.box_max || 20}`;
  const bBean = document.getElementById("btnLiveBean");
  if (bBean) bBean.textContent = `🫘 Đậu (${p.beans || 0})`;
  const bPause = document.getElementById("btnLivePause");
  if (bPause) bPause.textContent = p.paused ? "▶ Chạy" : "⏸ Dừng";
  const bFlag = document.getElementById("btnLiveFlag");
  if (bFlag) bFlag.textContent = p.c_flag === 8 ? "🏴 Cờ Đen ON" : "🏴 Cờ Đen";

  const panel = document.getElementById("liveInvPanel");
  if (!panel) return;
  if (!liveInvTab) {
    panel.classList.add("hidden");
    return;
  }
  panel.classList.remove("hidden");
  const list = liveInvTab === "box" ? boxItems : bagItems;
  const title = liveInvTab === "box" ? `Rương (${list.length}/${p.box_max || 20})` : `Hành trang (${list.length}/${p.bag_max || 20}) — bấm để dùng`;
  const invSig = `${liveInvTab}|${list.map((it) => `${it.index}:${it.tpl}:${it.qty}`).join(",")}`;
  if (panel.dataset.sig === invSig) return;
  panel.dataset.sig = invSig;
  if (!list.length) {
    panel.innerHTML = `<div style="color:#94a3b8;">${escHtml(title)}: (Trống)</div>`;
    return;
  }
  const rows = list
    .map((it) => {
      const isBall = it.tpl >= 14 && it.tpl <= 20;
      const col = isBall ? "#fdba74" : "#e2e8f0";
      const click = liveInvTab === "bag" ? `onclick="sendLiveCmd('use_item',{index:${it.index}})"` : "";
      const name = it.name || `#${it.tpl}`;
      return `<button type="button" class="btn btn-sm btn-outline" style="color:${col};font-size:11px;padding:2px 6px;" ${click}>${escHtml(name)} x${it.qty}</button>`;
    })
    .join("");
  panel.innerHTML = `<div style="color:#7dd3fc;font-weight:700;margin-bottom:4px;">${escHtml(title)}</div><div style="display:flex;flex-wrap:wrap;gap:4px;">${rows}</div>`;
}

function sendLiveText() {
  const inp = document.getElementById("inLiveText");
  if (!inp) return;
  const txt = inp.value.trim();
  if (txt && currentLiveId) {
    sendLiveCmd("chat", { text: txt });
  }
  inp.value = "";
}

window.addEventListener("beforeunload", () => {
  if (currentLiveId) detachWebLive(currentLiveId);
  stopLiveStream();
});

document.addEventListener("DOMContentLoaded", () => {
  const canvas = document.getElementById("liveCanvas");
  if (!canvas) return;
  canvas.addEventListener("mousedown", (ev) => {
    if (!currentLiveId) return;
    ev.preventDefault();
    handleCanvasClick(currentLiveId, canvas, ev);
  });
});
