"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);

const STATE_LABEL = {
  resolving: "情報の取得中",
  checking: "確認中",
  downloading: "ダウンロード中",
  paused: "一時停止",
  completed: "完了",
  missing: "ファイルが見つからない",
  error: "エラー",
};

// ---- 表示の形 ----

function formatBytes(n) {
  if (!n) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 || i === 0 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}

function formatEta(secs) {
  if (secs == null) return "";
  if (secs < 60) return `${secs} 秒`;
  if (secs < 3600) return `${Math.floor(secs / 60)} 分`;
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  if (h < 48) return `${h} 時間 ${m} 分`;
  return `${Math.floor(h / 24)} 日`;
}

function formatDate(unixSecs) {
  if (!unixSecs) return "";
  const d = new Date(unixSecs * 1000);
  const p = (x) => String(x).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

let messageTimer = null;
function showMessage(text, info = false) {
  const el = $("message");
  el.textContent = text;
  el.classList.toggle("info", info);
  clearTimeout(messageTimer);
  if (text) messageTimer = setTimeout(() => (el.textContent = ""), 8000);
}

async function call(cmd, args) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    showMessage(String(e));
    throw e;
  }
}

function el(tag, props = {}, children = []) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "class") node.className = v;
    else if (k === "text") node.textContent = v;
    else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else node[k] = v;
  }
  for (const c of children) node.append(c);
  return node;
}

// ---- 一覧 ----

let rows = [];
const rowNodes = new Map(); // key -> { tr, cells, sig }

function actionButtons(row) {
  const buttons = [];
  const add = (label, handler, title) =>
    buttons.push(el("button", { type: "button", text: label, title: title || "", onclick: handler }));
  const pending = row.key.startsWith("pending-");
  if (row.state === "completed") {
    add("再生", () => play(row), "設定のアプリで開く");
  }
  if (row.state === "downloading" || row.state === "checking") {
    if (!pending) add("一時停止", () => call("pause", { key: row.key }).then(refresh));
  }
  if (row.state === "paused") {
    add("再開", () => call("resume", { key: row.key }).then(refresh));
  }
  if (!pending && row.file_count > 0 && row.state !== "missing" && row.state !== "error") {
    add("ファイル", () => openFiles(row), "落とすファイルを選ぶ");
    add("保存先", () => call("open_folder", { key: row.key }), "保存先を開く");
  }
  add("削除", () => openDelete(row));
  return buttons;
}

function renderRow(row) {
  let node = rowNodes.get(row.key);
  if (!node) {
    const cells = {
      name: el("td", { class: "name" }),
      size: el("td", { class: "num" }),
      progress: el("td", { class: "progress" }),
      speed: el("td", { class: "num" }),
      eta: el("td", { class: "num" }),
      completed: el("td"),
      state: el("td"),
      actions: el("td", { class: "actions" }),
    };
    node = { tr: el("tr", {}, Object.values(cells)), cells, sig: "" };
    rowNodes.set(row.key, node);
  }
  const c = node.cells;
  c.name.textContent = row.name;
  c.name.title = row.error || "";
  c.size.textContent = row.total_bytes ? formatBytes(row.total_bytes) : "";

  const pct = row.total_bytes ? Math.floor((row.progress_bytes / row.total_bytes) * 1000) / 10 : 0;
  const showBar = row.total_bytes > 0 && row.state !== "completed" && row.state !== "missing";
  c.progress.replaceChildren(
    ...(showBar
      ? [el("div", { class: "bar" }, [el("span", { style: `width:${pct}%` }), el("em", { text: `${pct.toFixed(1)}%` })])]
      : [])
  );
  c.speed.textContent =
    row.state === "downloading" ? `↓ ${formatBytes(row.down_bps)}/s  ↑ ${formatBytes(row.up_bps)}/s` : "";
  c.eta.textContent = row.state === "downloading" ? formatEta(row.eta_secs) : "";
  c.completed.textContent = formatDate(row.completed_at);
  c.state.textContent = STATE_LABEL[row.state] || row.state;
  c.state.className = `state-${row.state}`;
  if (row.state === "error" && row.error) c.state.title = row.error;

  // ボタンは、状態が変わったときだけ作り直す（押している最中に消えないように）
  const sig = `${row.state}|${row.file_count}`;
  if (sig !== node.sig) {
    node.sig = sig;
    c.actions.replaceChildren(...actionButtons(row));
  }
  return node.tr;
}

function render() {
  const tbody = $("rows");
  const keys = new Set(rows.map((r) => r.key));
  for (const [key, node] of rowNodes) {
    if (!keys.has(key)) {
      node.tr.remove();
      rowNodes.delete(key);
    }
  }
  rows.forEach((row, i) => {
    const tr = renderRow(row);
    if (tbody.children[i] !== tr) tbody.insertBefore(tr, tbody.children[i] || null);
  });
  $("empty").hidden = rows.length > 0;
  $("list").hidden = rows.length === 0;

  const onDisk = rows.reduce((sum, r) => sum + r.progress_bytes, 0);
  const done = rows.filter((r) => r.state === "completed").length;
  $("summary").textContent = rows.length
    ? `${rows.length} 件（完了 ${done} 件） / ディスクの上の合計 ${formatBytes(onDisk)}`
    : "";
}

let refreshing = false;
async function refresh() {
  if (refreshing) return;
  refreshing = true;
  try {
    rows = await invoke("list_torrents");
    render();
  } catch (e) {
    showMessage(String(e));
  } finally {
    refreshing = false;
  }
}

// ---- 追加 ----

$("add-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const input = $("magnet");
  const url = input.value.trim();
  if (!url) return;
  await call("add_magnet", { url });
  input.value = "";
  refresh();
});

$("pick-torrent").addEventListener("click", async () => {
  await call("pick_torrent_files");
  refresh();
});

listen("tauri://drag-enter", () => document.body.classList.add("dragging"));
listen("tauri://drag-leave", () => document.body.classList.remove("dragging"));
listen("tauri://drag-drop", async (ev) => {
  document.body.classList.remove("dragging");
  const paths = (ev.payload && ev.payload.paths) || [];
  const torrents = paths.filter((p) => p.toLowerCase().endsWith(".torrent"));
  if (paths.length && !torrents.length) {
    showMessage(".torrent のファイルだけ受け取れます");
    return;
  }
  for (const path of torrents) {
    await call("add_torrent_file", { path }).catch(() => {});
  }
  refresh();
});

// ---- 再生 ----

async function play(row, index = null) {
  const warning = await call("play", { key: row.key, index });
  if (warning) showMessage(warning);
}

// ---- 削除 ----

let deleteTarget = null;

function updateDeleteNote() {
  $("delete-note").textContent = $("keep-files").checked
    ? "一覧から外します。落としたファイルは残します。"
    : "一覧から外し、落としたファイルも消します。";
}

function openDelete(row) {
  deleteTarget = row;
  $("delete-name").textContent = row.name;
  const noFiles = row.key.startsWith("pending-") || row.state === "missing" || row.file_count === 0;
  $("keep-files").checked = false;
  $("keep-files").parentElement.hidden = noFiles;
  if (noFiles) $("delete-note").textContent = "一覧から外します。";
  else updateDeleteNote();
  $("delete-dialog").showModal();
}

$("keep-files").addEventListener("change", updateDeleteNote);

$("delete-dialog").addEventListener("close", async () => {
  const row = deleteTarget;
  deleteTarget = null;
  if ($("delete-dialog").returnValue !== "ok" || !row) return;
  // ファイルが見つからない項目は、残っているものを消さないよう、一覧から外すだけにする
  const keepFiles = $("keep-files").checked || row.state === "missing";
  await call("remove", { key: row.key, keepFiles });
  refresh();
});

// ---- ファイルの選択 ----

let filesTarget = null;

async function openFiles(row) {
  const files = await call("get_files", { key: row.key });
  filesTarget = row;
  $("files-title").textContent = row.name;
  const completed = row.state === "completed";
  $("play-all").hidden = !completed || files.length < 2;
  $("file-rows").replaceChildren(
    ...files.map((f) => {
      const box = el("input", { type: "checkbox", checked: f.selected, value: String(f.index) });
      const done = f.size > 0 && f.have_bytes >= f.size;
      const playButton = el("button", {
        type: "button",
        text: "再生",
        disabled: !done,
        title: done ? "" : "まだ落とし終わっていない",
        onclick: () => play(row, f.index),
      });
      return el("tr", {}, [
        el("td", { class: "path" }, [el("label", {}, [box, el("span", { text: f.path })])]),
        el("td", { class: "size", text: formatBytes(f.size) }),
        el("td", {}, [playButton]),
      ]);
    })
  );
  $("files-dialog").showModal();
}

function fileBoxes() {
  return [...$("file-rows").querySelectorAll('input[type="checkbox"]')];
}

$("files-all").addEventListener("click", () => fileBoxes().forEach((b) => (b.checked = true)));
$("files-none").addEventListener("click", () => fileBoxes().forEach((b) => (b.checked = false)));
$("play-all").addEventListener("click", () => filesTarget && play(filesTarget));

$("files-ok").addEventListener("click", (ev) => {
  if (!fileBoxes().some((b) => b.checked)) {
    ev.preventDefault();
    showMessage("ファイルを 1 つは選んでください");
  }
});

$("files-dialog").addEventListener("close", async () => {
  const row = filesTarget;
  filesTarget = null;
  if ($("files-dialog").returnValue !== "ok" || !row) return;
  const indices = fileBoxes()
    .filter((b) => b.checked)
    .map((b) => Number(b.value));
  await call("set_files", { key: row.key, indices });
  refresh();
});

// ---- 設定 ----

function showSettings(s) {
  $("download-dir").value = s.download_dir;
  $("download-dir").placeholder = s.default_download_dir;
  const effective = s.download_dir || s.default_download_dir;
  $("download-dir-hint").textContent =
    effective === s.active_download_dir
      ? "空にすると、Windows の「ダウンロード」に保存します。"
      : "保存先の変更は、アプリを終了して開き直したあとに追加したものから使います。";
  $("player-exe").value = s.player_exe;
  $("player-exe-hint").textContent = s.player_exe_missing
    ? "このアプリが見つかりません。再生は Windows の既定のアプリで開きます。"
    : "";
  $("player-exe-hint").classList.toggle("warn", s.player_exe_missing);
  showAssoc(s.assoc);
}

// 関連付け。ボタンは、押したときにすぐ効く（「保存」を待たない）
function showAssoc(a) {
  $("assoc-register").textContent = a.registered ? "登録し直す" : "登録";
  $("assoc-unregister").disabled = !a.registered;
  $("assoc-open-settings").disabled = !a.registered;
  const mark = (ok) => (ok ? "このアプリで開く" : "ほかのアプリか、未設定");
  const needsChoice = a.registered && !(a.magnet_default && a.torrent_default);
  $("assoc-hint").textContent = !a.registered
    ? "登録すると、ブラウザーで magnet のリンクや .torrent を開いたときに、このアプリが受け取ってすぐ落とし始めます。"
    : `magnet: ${mark(a.magnet_default)} / .torrent: ${mark(a.torrent_default)}` +
      (needsChoice ? "。Windows の「既定のアプリ」で、このアプリを選んでください。" : "");
  $("assoc-hint").classList.toggle("warn", needsChoice);
}

$("assoc-register").addEventListener("click", async () => {
  showAssoc((await call("register_assoc")).assoc);
});

$("assoc-unregister").addEventListener("click", async () => {
  showAssoc((await call("unregister_assoc")).assoc);
});

$("assoc-open-settings").addEventListener("click", () => call("open_default_apps"));

$("open-settings").addEventListener("click", async () => {
  showSettings(await call("get_settings"));
  $("settings-dialog").showModal();
});

$("pick-download-dir").addEventListener("click", async () => {
  const p = await call("pick_folder");
  if (p) $("download-dir").value = p;
});

$("pick-player-exe").addEventListener("click", async () => {
  const p = await call("pick_exe");
  if (p) $("player-exe").value = p;
});

$("settings-dialog").addEventListener("close", async () => {
  if ($("settings-dialog").returnValue !== "ok") return;
  const s = await call("set_settings", {
    downloadDir: $("download-dir").value,
    playerExe: $("player-exe").value,
  });
  if ((s.download_dir || s.default_download_dir) !== s.active_download_dir) {
    showMessage("保存先の変更は、アプリを終了して開き直したあとから使います。", true);
  }
});

// ---- 起動 ----

// 関連付けから渡されたものを足せなかったとき
listen("notice", (ev) => showMessage(String(ev.payload)));

refresh();
setInterval(refresh, 1000);
window.addEventListener("focus", refresh);
