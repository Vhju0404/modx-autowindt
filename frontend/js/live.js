let currentLiveId = "";
let currentLiveFps = 25;
let livePointerDown = false;
let liveFallbackTimer = null;
let lastMoveSentAt = 0;

function openLiveView(accId, label) {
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
  sub.textContent = "320×360 • " + currentLiveFps + " FPS";
  startLiveStream();
  const box = document.getElementById("liveBox");
  if (box) box.focus();
}

function closeLiveView() {
  currentLiveId = "";
  stopLiveStream();
  document.getElementById("livePane").classList.add("hidden");
}

function changeLiveFps(fpsVal) {
  currentLiveFps = parseInt(fpsVal, 10) || 25;
  const sub = document.getElementById("liveSubtitle");
  if (sub) sub.textContent = "320×360 • " + currentLiveFps + " FPS";
  if (currentLiveId) startLiveStream();
}

function startLiveStream() {
  stopLiveStream();
  if (!currentLiveId) return;
  const img = document.getElementById("liveImg");
  const overlay = document.getElementById("liveOverlay");
  overlay.classList.add("hidden");

  img.onload = () => {
    overlay.classList.add("hidden");
  };
  img.onerror = () => {
    startFramePollingFallback();
  };
  img.src = `/api/live/stream?id=${encodeURIComponent(currentLiveId)}&fps=${currentLiveFps}&t=${Date.now()}`;
}

function startFramePollingFallback() {
  if (liveFallbackTimer) clearInterval(liveFallbackTimer);
  const interval = Math.max(40, Math.floor(1000 / currentLiveFps));
  const img = document.getElementById("liveImg");
  const overlay = document.getElementById("liveOverlay");
  let busy = false;
  liveFallbackTimer = setInterval(async () => {
    if (!currentLiveId || busy) return;
    busy = true;
    try {
      const res = await fetch(`/api/live/frame?id=${encodeURIComponent(currentLiveId)}&t=${Date.now()}`, { cache: "no-store" });
      if (res.status === 200) {
        const blob = await res.blob();
        const url = URL.createObjectURL(blob);
        const old = img.dataset.blobUrl;
        img.src = url;
        img.dataset.blobUrl = url;
        if (old) URL.revokeObjectURL(old);
        overlay.classList.add("hidden");
      } else {
        overlay.classList.remove("hidden");
      }
    } catch (e) {
      overlay.classList.remove("hidden");
    } finally {
      busy = false;
    }
  }, interval);
}

function stopLiveStream() {
  livePointerDown = false;
  if (liveFallbackTimer) {
    clearInterval(liveFallbackTimer);
    liveFallbackTimer = null;
  }
  const img = document.getElementById("liveImg");
  if (img) {
    img.onload = null;
    img.onerror = null;
    if (img.dataset.blobUrl) {
      URL.revokeObjectURL(img.dataset.blobUrl);
      delete img.dataset.blobUrl;
    }
    img.src = "";
    img.removeAttribute("src");
  }
}

function calcGameCoords(ev, img) {
  const rect = img.getBoundingClientRect();
  const w = rect.width || 320;
  const h = rect.height || 360;
  const natW = img.naturalWidth || 320;
  const natH = img.naturalHeight || 360;
  const x = Math.max(0, Math.min(natW - 1, Math.round(((ev.clientX - rect.left) / w) * natW)));
  const y = Math.max(0, Math.min(natH - 1, Math.round(((ev.clientY - rect.top) / h) * natH)));
  return { x, y };
}

async function postLiveInput(payload) {
  if (!currentLiveId) return;
  payload.id = currentLiveId;
  try {
    await fetch("/api/live/input", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
  } catch (e) {}
}

function sendLiveKey(keyCode) {
  postLiveInput({ type: "key", key: String(keyCode) });
}

function sendLiveText() {
  const inp = document.getElementById("inLiveText");
  const txt = (inp.value || "").trim();
  if (!txt) return;
  postLiveInput({ type: "text", text: txt });
  inp.value = "";
}

function mapDomKeyToJ2me(ev) {
  if (ev.ctrlKey || ev.altKey || ev.metaKey) return null;
  switch (ev.key) {
    case "ArrowUp": return -1;
    case "ArrowDown": return -2;
    case "ArrowLeft": return -3;
    case "ArrowRight": return -4;
    case "Enter": return -5;
    case "F1": return -6;
    case "F2": return -7;
    case "Backspace": return -8;
    case "Escape": return 27;
    default:
      if (ev.key && ev.key.length === 1) return ev.key.charCodeAt(0);
      return null;
  }
}

window.addEventListener("beforeunload", () => {
  stopLiveStream();
});

document.addEventListener("DOMContentLoaded", () => {
  const img = document.getElementById("liveImg");
  const box = document.getElementById("liveBox");
  if (!img || !box) return;

  img.addEventListener("mousedown", (ev) => {
    if (!currentLiveId) return;
    ev.preventDefault();
    box.focus();
    livePointerDown = true;
    const pt = calcGameCoords(ev, img);
    postLiveInput({ type: "down", x: String(pt.x), y: String(pt.y) });
  });

  window.addEventListener("mousemove", (ev) => {
    if (!livePointerDown || !currentLiveId) return;
    const now = Date.now();
    if (now - lastMoveSentAt < 45) return;
    lastMoveSentAt = now;
    const pt = calcGameCoords(ev, img);
    postLiveInput({ type: "move", x: String(pt.x), y: String(pt.y) });
  });

  window.addEventListener("mouseup", (ev) => {
    if (!livePointerDown || !currentLiveId) return;
    livePointerDown = false;
    const pt = calcGameCoords(ev, img);
    postLiveInput({ type: "up", x: String(pt.x), y: String(pt.y) });
  });

  box.addEventListener("keydown", (ev) => {
    if (!currentLiveId) return;
    const k = mapDomKeyToJ2me(ev);
    if (k !== null) {
      ev.preventDefault();
      sendLiveKey(k);
    }
  });
});
