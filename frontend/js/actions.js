function fillFeaturesForm(g) {
  const setChk = (id, key) => {
    const el = document.getElementById(id);
    if (el) el.checked = g[key] === "1";
  };
  const setVal = (id, key, def) => {
    const el = document.getElementById(id);
    if (el) el.value = g[key] !== undefined ? g[key] : def;
  };
  setChk("f_ngoc", "windt.f.ngoc");
  setChk("f_phu", "windt.f.phu");
  setChk("f_khien", "windt.f.khien");
  setVal("f_shieldhp", "windt.shieldhp", "50");
  setChk("f_bom", "windt.f.bom");
  setVal("f_finish", "windt.finish", "0");
  setVal("f_zone", "windt.zone", "-1");
  setChk("f_hs", "windt.f.hs");
  setVal("f_healmode", "windt.healmode", "0");
  setChk("f_an", "windt.f.an");
  setChk("f_item_cn", "windt.item.cn");
  setChk("f_item_bh", "windt.item.bh");
  setChk("f_item_gx", "windt.item.gx");
  setChk("f_item_adv", "windt.item.adv");
  setVal("f_item_ids", "windt.item.ids", "");
  setChk("f_tdlt", "windt.f.tdlt");
  setVal("f_tdlt_tier", "windt.tdlt.tier", "0");
  setVal("f_tdlt_qty", "windt.tdlt.qty", "1");
  const tdltRubyEl = document.getElementById("f_tdlt_ruby");
  if (tdltRubyEl) tdltRubyEl.checked = g["windt.tdlt.ruby"] !== "0";
  setChk("f_muacap", "windt.f.muacap");
  setChk("f_clear", "windt.f.clear");
  setChk("f_nogd", "windt.f.nogd");
  setVal("f_vut", "windt.vut", VUT_DEFAULT);
  setChk("f_ep", "windt.f.ep");
  setVal("f_ep_tiers", "windt.ep.tiers", "7,6,5,4,3,2");
  setVal("f_ep_min", "windt.ep.min", "300");
  setChk("f_giao", "windt.f.giao");
  setVal("f_giao_ids", "windt.giao.ids", "20:100,19:100,18:100,17:100,16:100,15:100,14:100");
  const capOnEl = document.getElementById("f_cap_on");
  if (capOnEl) capOnEl.checked = g["cap.on"] !== "0";
  setVal("f_cap_key", "cap.key", "");
  setVal("f_cap_url", "cap.url", "");
}

async function saveFeaturesConfig(forceAll) {
  const b = (id) => (document.getElementById(id).checked ? "1" : "0");
  const v = (id) => document.getElementById(id).value.trim();
  const payload = {
    "windt.f.ngoc": b("f_ngoc"),
    "windt.f.phu": b("f_phu"),
    "windt.f.khien": b("f_khien"),
    "windt.shieldhp": v("f_shieldhp"),
    "windt.f.bom": b("f_bom"),
    "windt.finish": v("f_finish"),
    "windt.zone": v("f_zone"),
    "windt.f.hs": b("f_hs"),
    "windt.healmode": v("f_healmode"),
    "windt.f.an": b("f_an"),
    "windt.item.cn": b("f_item_cn"),
    "windt.item.bh": b("f_item_bh"),
    "windt.item.gx": b("f_item_gx"),
    "windt.item.adv": b("f_item_adv"),
    "windt.item.ids": v("f_item_ids"),
    "windt.f.tdlt": b("f_tdlt"),
    "windt.tdlt.tier": v("f_tdlt_tier"),
    "windt.tdlt.qty": v("f_tdlt_qty") || "1",
    "windt.tdlt.ruby": b("f_tdlt_ruby"),
    "windt.f.muacap": b("f_muacap"),
    "windt.f.clear": b("f_clear"),
    "windt.f.nogd": b("f_nogd"),
    "windt.vut": v("f_vut"),
    "windt.f.ep": b("f_ep"),
    "windt.ep.tiers": v("f_ep_tiers"),
    "windt.ep.min": v("f_ep_min"),
    "windt.f.giao": b("f_giao"),
    "windt.giao.ids": v("f_giao_ids"),
    "cap.on": b("f_cap_on"),
    "cap.key": v("f_cap_key"),
    "cap.url": v("f_cap_url"),
    force_all: forceAll ? "1" : "0",
  };
  const r = await apiPost("/api/config/features", payload);
  if (!r || r.ok === false) {
    alert((r && r.error) || "Không thể lưu cấu hình 13 chức năng!");
    return;
  }
  await pollState();
  alert(forceAll ? "Đã áp dụng cấu hình 13 chức năng cho toàn bộ Acc Chính!" : "Đã lưu cấu hình mặc định chung!");
}

async function saveCaptchaConfig(silent) {
  const payload = {
    "cap.on": document.getElementById("f_cap_on").checked ? "1" : "0",
    "cap.key": document.getElementById("f_cap_key").value.trim(),
    "cap.url": document.getElementById("f_cap_url").value.trim(),
  };
  const r = await apiPost("/api/config/features", payload);
  if (!r || r.ok === false) {
    if (!silent) alert((r && r.error) || "Không thể lưu cấu hình Captcha!");
    return false;
  }
  await pollState();
  if (!silent) {
    const st = document.getElementById("lblCapStatus");
    if (st) {
      st.style.color = "var(--success)";
      st.textContent = "✓ Đã lưu cấu hình Captcha";
    }
  }
  return true;
}

async function checkCaptchaKey() {
  const btn = document.getElementById("btnCheckCap");
  const st = document.getElementById("lblCapStatus");
  const rawUrl = document.getElementById("f_cap_url").value.trim();
  const rawKey = document.getElementById("f_cap_key").value.trim();
  if (btn) btn.disabled = true;
  if (st) {
    st.style.color = "var(--gold)";
    st.textContent = "Đang kiểm tra...";
  }
  try {
    await saveCaptchaConfig(true);
    const res = await apiPost("/api/captcha/check", { url: rawUrl, api_key: rawKey });
    if (!res || res.ok === false) {
      if (st) {
        st.style.color = "var(--danger)";
        st.textContent = `✕ ${(res && res.error) || "Lỗi kiểm tra key"}`;
      }
      return;
    }
    const txt = res.detail ? `${res.message} · ${res.detail}` : (res.message || "Không rõ");
    if (st) {
      st.style.color = res.alive ? "var(--success)" : "var(--danger)";
      st.textContent = `${res.alive ? "✓" : "✕"} ${txt}`;
    }
  } catch (err) {
    if (st) {
      st.style.color = "var(--danger)";
      st.textContent = `✕ ${String(err)}`;
    }
  } finally {
    if (btn) btn.disabled = false;
  }
}

function resetDefaultVut() {
  document.getElementById("f_vut").value = VUT_DEFAULT;
}

async function toggleBatchAuto() {
  const next = !(appState && appState.batchOn);
  if (next && appState) {
    const packs = appState.gearPacks || [];
    const mains = (appState.accounts || []).filter((a) => a.role === "main");
    const needGear = packs.length === 0 && mains.some((a) => !a.opts || a.opts["windt.f.nogd"] !== "1");
    if (needGear) {
      const ok = confirm(
        "Hiện chưa có Gói Trang Bị nào ở Tab 4, nhưng các acc đang bật chờ luân chuyển gói đồ nên Chạy cuốn chiếu sẽ đứng ở 0 luồng!\n\n" +
        "Bấm OK để tự bật 'Không giao dịch gói đồ' (mỗi acc tự mặc đồ sẵn có) và CHẠY CUỐN CHIẾU NGAY.\nBấm Cancel để qua Tab 4 tạo Gói Trang Bị trước."
      );
      if (!ok) return;
      await apiPost("/api/config/features", { "windt.f.nogd": "1", force_all: "1" });
      const chk = document.getElementById("f_nogd");
      if (chk) chk.checked = true;
    }
  }
  const r = await apiPost("/api/batch", {
    batchOn: next ? "1" : "0",
    threads: document.getElementById("inThreads").value,
    from: document.getElementById("inFrom").value,
    to: document.getElementById("inTo").value,
  });
  if (!r || r.ok === false) {
    alert((r && r.error) || "Không thể đổi trạng thái chạy cuốn chiếu!");
    return;
  }
  await pollState();
}

async function quickEnableNoGdAndRun() {
  const r1 = await apiPost("/api/config/features", { "windt.f.nogd": "1", force_all: "1" });
  if (!r1 || r1.ok === false) return alert((r1 && r1.error) || "Không thể cập nhật cài đặt!");
  const chk = document.getElementById("f_nogd");
  if (chk) chk.checked = true;
  if (!(appState && appState.batchOn)) {
    await apiPost("/api/batch", {
      batchOn: "1",
      threads: document.getElementById("inThreads").value,
      from: document.getElementById("inFrom").value,
      to: document.getElementById("inTo").value,
    });
  }
  await pollState();
}

async function saveBatchSettings() {
  const r = await apiPost("/api/batch", {
    threads: document.getElementById("inThreads").value,
    from: document.getElementById("inFrom").value,
    to: document.getElementById("inTo").value,
  });
  if (!r || r.ok === false) {
    alert((r && r.error) || "Không thể lưu thông số cuốn chiếu!");
    return;
  }
  await pollState();
}

async function toggleOptMode() {
  const cur = appState && appState.global && appState.global["windt.opt"] === "1";
  const r = await apiPost("/api/batch", { opt: cur ? "0" : "1" });
  if (!r || r.ok === false) {
    alert((r && r.error) || "Không thể đổi chế độ tối ưu VPS!");
    return;
  }
  await pollState();
}

async function trimSystemRam() {
  await apiPost("/api/sys/trim", {});
  await pollState();
}

function toggleSelectOne(id, checked) {
  if (checked) selectedIds.add(id);
  else selectedIds.delete(id);
  if (typeof syncAccountCheckboxes === "function") syncAccountCheckboxes();
}

function toggleSelectAll(checked) {
  const list = typeof getFilteredAccounts === "function" ? getFilteredAccounts() : [];
  if (!checked) {
    if (list.length) list.forEach((a) => selectedIds.delete(a.id));
    else selectedIds.clear();
  } else {
    list.forEach((a) => selectedIds.add(a.id));
  }
  if (typeof syncAccountCheckboxes === "function") syncAccountCheckboxes(list);
}

async function accAction(id, action) {
  const r = await apiPost("/api/accounts/action", { action, ids: [id] });
  if (!r || r.ok === false) {
    alert((r && r.error) || "Thao tác tài khoản thất bại!");
    return;
  }
  await pollState();
}

async function actSelected(action) {
  const ids = Array.from(selectedIds);
  if (!ids.length) return alert("Hãy tích chọn ít nhất 1 tài khoản!");
  const r = await apiPost("/api/accounts/action", { action, ids });
  if (!r || r.ok === false) {
    alert((r && r.error) || "Thao tác thất bại!");
    return;
  }
  await pollState();
}

async function actAll(action) {
  const r = await apiPost("/api/accounts/action", { action });
  if (!r || r.ok === false) {
    alert((r && r.error) || "Thao tác thất bại!");
    return;
  }
  await pollState();
}

async function deleteSelected() {
  const ids = Array.from(selectedIds);
  if (!ids.length) return alert("Hãy tích chọn tài khoản cần xóa!");
  if (!confirm(`Xóa ${ids.length} cặp tài khoản đã chọn?`)) return;
  const r = await apiPost("/api/accounts/delete", { ids });
  if (!r || r.ok === false) {
    alert((r && r.error) || "Không thể xóa tài khoản!");
    return;
  }
  selectedIds.clear();
  await pollState();
}

function setAddMode(mode) {
  addMode = mode;
  document.getElementById("btnModeSingle").classList.toggle("active", mode === "single");
  document.getElementById("btnModeBatch").classList.toggle("active", mode === "batch");
  document.getElementById("formSingle").classList.toggle("hidden", mode !== "single");
  document.getElementById("formBatch").classList.toggle("hidden", mode !== "batch");
}

function openAddModal() {
  addingGom = false;
  document.getElementById("editAccId").value = "";
  document.getElementById("modalAccTitle").textContent = "➕ Thêm Cặp Tài Khoản Win Doanh Trại";
  document.getElementById("wrapSubUser").classList.remove("hidden");
  document.getElementById("wrapSubPass").classList.remove("hidden");
  document.getElementById("inMainUser").value = "";
  document.getElementById("inMainPass").value = "";
  document.getElementById("inSubUser").value = "";
  document.getElementById("inSubPass").value = "";
  document.getElementById("inProxy").value = "";
  document.getElementById("inNote").value = "";
  document.getElementById("inBatchLines").value = "";
  setAddMode("single");
  document.getElementById("modalAcc").classList.remove("hidden");
}

function openAddGomModal() {
  openAddModal();
  addingGom = true;
  document.getElementById("modalAccTitle").textContent = "🐉 Thêm Tài Khoản GOM Ngọc Rồng";
  document.getElementById("wrapSubUser").classList.add("hidden");
  document.getElementById("wrapSubPass").classList.add("hidden");
}

function openEditModal(id) {
  const a = (appState.accounts || []).find((x) => x.id === id);
  if (!a) return;
  openAddModal();
  if (a.role === "gom") {
    addingGom = true;
    document.getElementById("wrapSubUser").classList.add("hidden");
    document.getElementById("wrapSubPass").classList.add("hidden");
  }
  document.getElementById("editAccId").value = a.id;
  document.getElementById("modalAccTitle").textContent = "✏ Sửa Tài Khoản: " + a.user;
  document.getElementById("inMainUser").value = a.user || "";
  document.getElementById("inMainPass").value = "";
  document.getElementById("inSubUser").value = a.partnerUser || "";
  document.getElementById("inServer").value = String(a.server >= 0 ? a.server : 0);
  const px = String(a.proxyPlain || a.proxy || "");
  document.getElementById("inProxyMode").value = a.proxySocks || String(a.proxy || "").toLowerCase().startsWith("socks") ? "2" : "1";
  document.getElementById("inProxy").value = px;
  document.getElementById("inNote").value = a.note || "";
}

function closeModal(id) {
  document.getElementById(id).classList.add("hidden");
}

async function submitAccModal() {
  const editId = document.getElementById("editAccId").value;
  const server = document.getElementById("inServer").value;
  const proxyMode = document.getElementById("inProxyMode").value;
  let r;
  if (editId) {
    r = await apiPost("/api/accounts/update", {
      id: editId,
      user: document.getElementById("inMainUser").value,
      pass: document.getElementById("inMainPass").value,
      subUser: document.getElementById("inSubUser").value,
      subPass: document.getElementById("inSubPass").value,
      server,
      proxyMode,
      proxy: document.getElementById("inProxy").value,
      note: document.getElementById("inNote").value,
    });
  } else if (addMode === "batch") {
    r = await apiPost("/api/accounts/add", {
      batch: document.getElementById("inBatchLines").value,
      server,
      proxyMode,
    });
  } else {
    r = await apiPost("/api/accounts/add", {
      mainUser: document.getElementById("inMainUser").value,
      mainPass: document.getElementById("inMainPass").value,
      subUser: document.getElementById("inSubUser").value,
      subPass: document.getElementById("inSubPass").value,
      server,
      proxyMode,
      proxy: document.getElementById("inProxy").value,
      note: document.getElementById("inNote").value,
      isGom: addingGom ? "1" : "0",
    });
  }
  if (!r || !r.ok) {
    alert((r && r.error) || "Không thể lưu tài khoản!");
    return;
  }
  closeModal("modalAcc");
  await pollState();
}

async function inspectBag(id) {
  try {
    const res = await fetch(`/api/bag?id=${encodeURIComponent(id)}`, { cache: "no-store" });
    const d = await res.json().catch(() => null);
    if (!res.ok || !d || d.ok === false) {
      alert((d && d.error) || "Không thể tải dữ liệu hành trang!");
      return;
    }
    document.getElementById("modalInspectTitle").textContent = `🎒 Hành Trang & Rương Đồ: ${d.user} (${d.charName})`;
    const renderTbl = (title, items) => `
      <h4>${title} (${items.length} món)</h4>
      <table class="data-table" style="margin-bottom:10px;">
        <thead><tr><th>Ô</th><th>ID</th><th>Tên Vật Phẩm</th><th>SL</th></tr></thead>
        <tbody>${
          items.length
            ? items.map((it) => `<tr><td>${escHtml(it.slot)}</td><td>${escHtml(it.id)}</td><td><strong>${escHtml(it.name)}</strong></td><td>${escHtml(it.qty)}</td></tr>`).join("")
            : `<tr><td colspan="4" class="text-muted">Trống hoặc acc chưa vào game</td></tr>`
        }</tbody>
      </table>`;
    document.getElementById("modalInspectBody").innerHTML =
      renderTbl("Đang mặc trên người", d.body || []) +
      renderTbl(`Hành trang (${d.bagUsed}/${d.bagMax})`, d.bag || []) +
      renderTbl(`Rương đồ (${d.boxUsed}/${d.boxMax})`, d.box || []);
    document.getElementById("modalInspect").classList.remove("hidden");
  } catch (e) {
    alert("Lỗi kết nối khi tải hành trang!");
  }
}

async function inspectLog(id) {
  try {
    const res = await fetch(`/api/logs?id=${encodeURIComponent(id)}`, { cache: "no-store" });
    const d = await res.json().catch(() => null);
    if (!res.ok || !d || d.ok === false) {
      alert((d && d.error) || "Không thể tải nhật ký tài khoản!");
      return;
    }
    document.getElementById("modalInspectTitle").textContent = `📜 Nhật Ký Hoạt Động: ${id}`;
    document.getElementById("modalInspectBody").innerHTML = `<pre style="background:#080c14;padding:12px;border-radius:6px;max-height:55vh;overflow:auto;font-family:Consolas,monospace;font-size:12px;color:#a5f3fc;">${escHtml(
      d.log || "Chưa có nhật ký."
    )}</pre>`;
    document.getElementById("modalInspect").classList.remove("hidden");
  } catch (e) {
    alert("Lỗi kết nối khi tải nhật ký!");
  }
}

async function createGearPack() {
  const holderId = document.getElementById("selGearHolder").value;
  if (!holderId) return alert("Hãy chọn 1 Acc Chính đang ở trong game!");
  const r = await apiPost("/api/gear", { action: "create", holderId });
  if (!r || r.ok === false) return alert((r && r.error) || "Không tạo được gói đồ");
  if (appState && appState.global && appState.global["windt.f.nogd"] === "1") {
    if (confirm("Đã tạo Gói Trang Bị thành công!\n\nHiện đang bật 'Không giao dịch gói đồ'. Bấm OK để tắt nó đi để các acc tự động luân chuyển gói đồ mới tạo này.")) {
      await apiPost("/api/config/features", { "windt.f.nogd": "0", force_all: "1" });
      const chk = document.getElementById("f_nogd");
      if (chk) chk.checked = false;
    }
  }
  await pollState();
}

async function removeGearPack(packId) {
  const r = await apiPost("/api/gear", { action: "remove", packId: String(packId) });
  if (!r || r.ok === false) return alert((r && r.error) || "Không xóa được gói đồ");
  await pollState();
}

async function setGearHolder(packId, holderId) {
  if (!holderId) return;
  const r = await apiPost("/api/gear", { action: "set_holder", packId: String(packId), holderId: String(holderId) });
  if (!r || r.ok === false) return alert((r && r.error) || "Không đổi được acc giữ gói đồ");
  await pollState();
}
