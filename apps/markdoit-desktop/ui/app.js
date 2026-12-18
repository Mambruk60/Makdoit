"use strict";

const tauri = window.__TAURI__;
const invoke = tauri?.core?.invoke;
const listen = tauri?.event?.listen;

const SUPPORTED = new Set([
  "pdf", "epub", "docx", "pptx", "xlsx", "xls", "ods", "csv", "html", "htm",
  "txt", "md", "markdown", "json", "jsonl", "ndjson", "xml", "srt", "vtt",
  "png", "jpg", "jpeg", "bmp", "tif", "tiff",
]);

const SETTINGS_KEY = "markdoit.settings";

const els = {
  dropzone: document.getElementById("dropzone"),
  pickBtn: document.getElementById("pick-btn"),
  clearBtn: document.getElementById("clear-btn"),
  fileList: document.getElementById("file-list"),
  outBtn: document.getElementById("out-btn"),
  outLabel: document.getElementById("out-label"),
  ocrToggle: document.getElementById("ocr-toggle"),
  convertBtn: document.getElementById("convert-btn"),
  cancelBtn: document.getElementById("cancel-btn"),
  status: document.getElementById("status"),
  preview: document.getElementById("preview"),
  previewMeta: document.getElementById("preview-meta"),
  openBtn: document.getElementById("open-btn"),
  editBtn: document.getElementById("edit-btn"),
  saveBtn: document.getElementById("save-btn"),
  discardBtn: document.getElementById("discard-btn"),
  editor: document.getElementById("editor"),
  themeBtn: document.getElementById("theme-btn"),
};

const state = {
  files: new Map(),
  order: [],
  outputDir: null,
  busy: false,
  ocr: true,
  theme: "auto",
  reports: new Map(),
  selected: null,
  currentReport: null,
  currentMarkdown: "",
  currentOutputDir: "",
  editing: false,
  cancelRequested: false,
};

const numberFormat = new Intl.NumberFormat("id-ID");
const darkMedia = window.matchMedia("(prefers-color-scheme: dark)");
const reduceMotionMedia = window.matchMedia("(prefers-reduced-motion: reduce)");

/* ---------------- settings ---------------- */

function loadSettings() {
  try {
    return JSON.parse(localStorage.getItem(SETTINGS_KEY) || "{}") || {};
  } catch {
    return {};
  }
}

function persistSettings() {
  try {
    localStorage.setItem(
      SETTINGS_KEY,
      JSON.stringify({
        ocr: state.ocr,
        outputDir: state.outputDir,
        theme: state.theme,
      })
    );
  } catch {
    // localStorage bisa diblokir; abaikan.
  }
}

/* ---------------- theme ---------------- */

function resolvedTheme() {
  if (state.theme === "auto") return darkMedia.matches ? "dark" : "light";
  return state.theme;
}

function applyTheme() {
  const resolved = resolvedTheme();
  document.documentElement.dataset.theme = resolved;
  const labels = { auto: "otomatis", light: "terang", dark: "gelap" };
  els.themeBtn.textContent =
    state.theme === "auto" ? "◐" : state.theme === "dark" ? "☀" : "☾";
  els.themeBtn.title = `Tema: ${state.theme} — klik untuk ganti`;
  els.themeBtn.setAttribute(
    "aria-label",
    `Ganti tema (sekarang: ${labels[state.theme]}, tampilan ${labels[resolved]})`
  );
}

function cycleTheme() {
  const order = ["auto", "light", "dark"];
  const index = order.indexOf(state.theme);
  state.theme = order[(index + 1) % order.length];
  applyTheme();
  persistSettings();
}

/* ---------------- path helpers ---------------- */

function fileName(path) {
  const parts = String(path).split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

function dirName(path) {
  const parts = String(path).split(/[\\/]/);
  parts.pop();
  return parts.join("\\");
}

function extensionOf(path) {
  const name = fileName(path);
  const index = name.lastIndexOf(".");
  return index >= 0 ? name.slice(index + 1).toLowerCase() : "";
}

/* ---------------- status & busy ---------------- */

function setStatus(text, kind = "") {
  els.status.textContent = text;
  els.status.className = `status ${kind}`.trim();
}

function setBusy(value) {
  state.busy = value;
  document.body.classList.toggle("busy", value);
  els.convertBtn.disabled = value || state.files.size === 0;
  els.cancelBtn.hidden = !value;
  els.cancelBtn.disabled = false;
  els.cancelBtn.textContent = "Batalkan Konversi";
  if (value) state.cancelRequested = false;
}

function updateConvertButton() {
  els.convertBtn.disabled = state.busy || state.files.size === 0;
}

/* ---------------- file collection ---------------- */

function addPaths(paths) {
  if (!Array.isArray(paths) || paths.length === 0) return;
  let added = 0;
  for (const raw of paths) {
    if (typeof raw !== "string") continue;
    const path = raw.trim();
    if (!path || state.files.has(path)) continue;
    if (!SUPPORTED.has(extensionOf(path))) {
      setStatus(`Format tidak didukung: ${fileName(path)}`, "warn");
      continue;
    }
    state.files.set(path, { path, name: fileName(path), dir: dirName(path) });
    state.order.push(path);
    added += 1;
  }
  if (added > 0) setStatus(`${added} dokumen ditambahkan.`);
  renderFiles();
  updateConvertButton();
}

function removeFile(path) {
  if (state.busy) return;
  state.files.delete(path);
  state.order = state.order.filter((item) => item !== path);
  state.reports.delete(path);
  if (state.selected === path) {
    state.selected = null;
    state.currentReport = null;
    state.currentMarkdown = "";
    stopEditing();
    resetPreview();
  }
  renderFiles();
  updateConvertButton();
}

function clearFiles() {
  if (state.busy) return;
  state.files.clear();
  state.order = [];
  state.reports.clear();
  state.selected = null;
  state.currentReport = null;
  state.currentMarkdown = "";
  stopEditing();
  renderFiles();
  updateConvertButton();
  resetPreview();
  setStatus("");
}

// Node baris file dipakai ulang per path agar daftar tidak dibangun ulang
// (dan scroll tidak melompat) pada setiap event progres konversi.
const fileRows = new Map();

function createFileRow(path) {
  const li = document.createElement("li");
  li.className = "file-item";

  const badge = document.createElement("span");
  badge.className = "file-badge";

  const info = document.createElement("span");
  info.className = "file-info";
  const name = document.createElement("span");
  name.className = "file-name";
  const dir = document.createElement("span");
  dir.className = "file-dir";
  info.append(name, dir);

  const stateBadge = document.createElement("span");
  stateBadge.className = "file-state";

  const remove = document.createElement("button");
  remove.type = "button";
  remove.className = "icon-btn";
  remove.textContent = "×";
  remove.addEventListener("click", (event) => {
    event.stopPropagation();
    removeFile(path);
  });

  li.append(badge, info, stateBadge, remove);
  li.addEventListener("click", () => {
    const report = state.reports.get(path);
    if (report?.ok) previewReport(report);
  });
  li.addEventListener("keydown", (event) => {
    // Jangan bajak Enter/Space saat fokus ada di tombol hapus di dalam baris.
    if (event.target !== li) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      const report = state.reports.get(path);
      if (report?.ok) previewReport(report);
    }
  });

  return { li, badge, name, dir, stateBadge, remove };
}

function updateFileRow(row, path, file) {
  const report = state.reports.get(path);

  row.badge.textContent = (extensionOf(path) || "?").toUpperCase().slice(0, 4);
  row.name.textContent = file.name;
  row.name.title = file.name;
  row.dir.textContent = report?.output_path ? `→ ${report.output_path}` : file.dir;
  row.dir.title = report?.output_path || file.dir;
  row.remove.setAttribute("aria-label", `Hapus ${file.name}`);

  const selectable = Boolean(report?.ok);
  row.li.classList.toggle("clickable", selectable);
  row.li.classList.toggle("selected", state.selected === path);
  if (selectable) {
    row.li.tabIndex = 0;
    row.li.setAttribute("role", "button");
    row.li.setAttribute("aria-label", `Pratinjau ${file.name}`);
  } else {
    row.li.removeAttribute("tabindex");
    row.li.removeAttribute("role");
    row.li.removeAttribute("aria-label");
  }

  row.stateBadge.className = "file-state";
  row.stateBadge.title = "";
  if (!report) {
    row.stateBadge.textContent = "SIAP";
  } else if (report.pending) {
    row.stateBadge.textContent = "PROSES";
    row.stateBadge.classList.add("converting");
  } else if (report.ok) {
    row.stateBadge.textContent = "SELESAI";
    row.stateBadge.classList.add("done");
  } else {
    const cancelled = (report.error || "").toLowerCase().includes("dibatalkan");
    row.stateBadge.textContent = cancelled ? "BATAL" : "GAGAL";
    row.stateBadge.classList.add("error");
    row.stateBadge.title = report.error || "Konversi gagal";
  }
}

function renderFiles() {
  const seen = new Set();
  let previous = null;
  for (const path of state.order) {
    const file = state.files.get(path);
    if (!file) continue;
    seen.add(path);
    let row = fileRows.get(path);
    if (!row) {
      row = createFileRow(path);
      fileRows.set(path, row);
    }
    updateFileRow(row, path, file);

    // Urutkan ulang dengan memindah node yang ada, bukan membuat ulang.
    const expected = previous ? previous.nextSibling : els.fileList.firstChild;
    if (row.li !== expected) els.fileList.insertBefore(row.li, expected);
    previous = row.li;
  }
  for (const [path, row] of fileRows) {
    if (!seen.has(path)) {
      row.li.remove();
      fileRows.delete(path);
    }
  }
}

function markConverting() {
  for (const path of state.order) {
    if (!state.reports.has(path)) {
      state.reports.set(path, {
        input_path: path,
        output_path: null,
        source_format: "",
        title: "",
        headings: 0,
        words: 0,
        ocr_pages: 0,
        ok: false,
        error: null,
        pending: true,
      });
    }
  }
  renderFiles();
}

/* ---------------- dialogs ---------------- */

async function pickFiles() {
  if (state.busy) return;
  if (!invoke) {
    setStatus("Buka aplikasi lewat Markdoit.exe (mode desktop).", "error");
    return;
  }
  try {
    const paths = await invoke("pick_input_files");
    addPaths(paths);
  } catch (error) {
    setStatus(`Gagal membuka dialog: ${error}`, "error");
  }
}

async function pickOutputDir() {
  if (state.busy) return;
  if (!invoke) return;
  try {
    const dir = await invoke("pick_output_dir");
    if (dir) {
      state.outputDir = dir;
      els.outLabel.textContent = dir;
      els.outLabel.title = dir;
      persistSettings();
    }
  } catch (error) {
    setStatus(`Gagal memilih folder: ${error}`, "error");
  }
}

/* ---------------- conversion ---------------- */

async function convertAll() {
  if (state.busy || state.files.size === 0 || !invoke) return;
  setBusy(true);
  setStatus("Mengonversi…");
  state.reports.clear();
  markConverting();

  try {
    const reports = await invoke("convert_files", {
      paths: state.order.slice(),
      outputDir: state.outputDir,
      ocr: state.ocr,
    });
    state.reports.clear();
    for (const report of reports) {
      state.reports.set(report.input_path, report);
    }
    renderFiles();

    const failed = reports.filter((report) => !report.ok);
    const cancelled = failed.some((report) =>
      (report.error || "").toLowerCase().includes("dibatalkan")
    );
    const firstOk = reports.find((report) => report.ok);
    if (firstOk) await previewReport(firstOk);

    if (cancelled) {
      setStatus("Konversi dibatalkan.", "warn");
    } else if (failed.length > 0) {
      setStatus(
        `${reports.length - failed.length} berhasil, ${failed.length} gagal. ${failed[0].error || ""}`.trim(),
        "warn"
      );
    } else {
      setStatus(`${reports.length} dokumen berhasil dikonversi.`, "ok");
    }
  } catch (error) {
    setStatus(`Konversi gagal: ${error}`, "error");
    state.reports.clear();
    renderFiles();
  } finally {
    setBusy(false);
  }
}

async function cancelConversion() {
  if (!state.busy || state.cancelRequested) return;
  state.cancelRequested = true;
  els.cancelBtn.disabled = true;
  els.cancelBtn.textContent = "Membatalkan…";
  setStatus("Membatalkan konversi…", "warn");
  try {
    await invoke("cancel_conversion");
  } catch (error) {
    setStatus(`Gagal membatalkan: ${error}`, "error");
  }
}

function onProgress(report) {
  if (!report || !report.input_path) return;
  state.reports.set(report.input_path, report);
  renderFiles();
}

/* ---------------- preview & editor ---------------- */

function resetPreview() {
  els.previewMeta.textContent = "";
  els.openBtn.hidden = true;
  els.openBtn.dataset.path = "";
  els.editBtn.hidden = true;
  els.preview.innerHTML = `
    <div class="preview-empty">
      <div class="preview-empty-mark" aria-hidden="true">M↓</div>
      <p><strong>Belum ada pratinjau</strong></p>
      <p>Konversi dokumen, lalu klik salah satu hasil untuk melihat Markdown-nya di sini.</p>
    </div>`;
}

async function previewReport(report) {
  if (!report?.output_path || !invoke) return;
  stopEditing();
  state.selected = report.input_path;
  state.currentReport = report;
  state.currentOutputDir = dirName(report.output_path);
  renderFiles();
  updatePreviewMeta(report);
  els.openBtn.hidden = false;
  els.openBtn.dataset.path = dirName(report.output_path);
  els.editBtn.hidden = false;

  try {
    const markdown = await invoke("read_text_file", { path: report.output_path });
    state.currentMarkdown = markdown;
    renderMarkdown(markdown);
  } catch (error) {
    setStatus(`Gagal membaca hasil: ${error}`, "error");
  }
}

function updatePreviewMeta(report) {
  els.previewMeta.textContent = `${fileName(report.output_path)} · ${numberFormat.format(report.headings)} heading · ${numberFormat.format(report.words)} kata${report.ocr_pages > 0 ? ` · ${numberFormat.format(report.ocr_pages)} hlm OCR` : ""}`;
}

function renderMarkdown(markdown) {
  const { frontmatter, body } = splitFrontmatter(markdown);
  const html = marked.parse(body, { gfm: true, breaks: false });
  const clean = DOMPurify.sanitize(html, {
    USE_PROFILES: { html: true },
    ADD_ATTR: ["id", "target", "rel"],
  });
  els.preview.innerHTML = `<article class="markdown">${clean}</article>`;
  const article = els.preview.querySelector(".markdown");
  if (frontmatter) {
    const card = renderFrontmatter(frontmatter);
    if (card) article.prepend(card);
  }
  decorateHeadings(article);
  decorateLinks(article);
  decorateImages(article, state.currentOutputDir);
  els.preview.scrollTop = 0;
}

function splitFrontmatter(markdown) {
  const match = String(markdown).match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?/);
  if (!match) return { frontmatter: null, body: markdown };
  return { frontmatter: match[1], body: markdown.slice(match[0].length) };
}

function renderFrontmatter(raw) {
  const card = document.createElement("dl");
  card.className = "frontmatter-card";
  let count = 0;
  for (const line of raw.split(/\r?\n/)) {
    const index = line.indexOf(":");
    if (index <= 0) continue;
    const key = line.slice(0, index).trim();
    let value = line.slice(index + 1).trim();
    if (value.startsWith('"') && value.endsWith('"')) {
      value = value.slice(1, -1).replace(/\\"/g, '"').replace(/\\\\/g, "\\");
    }
    const dt = document.createElement("dt");
    dt.textContent = key;
    const dd = document.createElement("dd");
    dd.textContent = value;
    card.append(dt, dd);
    count += 1;
  }
  return count > 0 ? card : null;
}

function slugify(text) {
  let out = "";
  for (const ch of text) {
    if (/[\p{L}\p{N}]/u.test(ch)) {
      out += ch.toLowerCase();
    } else if (ch === "-" || ch === "_") {
      out += ch;
    } else if (/\s/u.test(ch)) {
      out += "-";
    }
  }
  return out;
}

function decorateHeadings(container) {
  if (!container) return;
  const counts = new Map();
  container.querySelectorAll("h1, h2, h3, h4, h5, h6").forEach((heading) => {
    const base = slugify(heading.textContent || "");
    const count = counts.get(base) || 0;
    counts.set(base, count + 1);
    heading.id = count === 0 ? base : `${base}-${count}`;
  });
}

function decorateLinks(container) {
  if (!container) return;
  container.querySelectorAll("a[href]").forEach((link) => {
    const href = link.getAttribute("href") || "";
    if (/^https?:/i.test(href)) link.classList.add("external");
  });
}

function decorateImages(container, baseDir) {
  const convert = window.__TAURI__?.core?.convertFileSrc;
  if (!container || !convert) return;
  container.querySelectorAll("img[src]").forEach((img) => {
    const src = img.getAttribute("src") || "";
    if (!src || /^(https?:|data:|asset:|blob:)/i.test(src)) return;
    const absolute = /^[A-Za-z]:[\\/]/.test(src)
      ? src
      : `${baseDir}\\${src.replace(/\//g, "\\")}`;
    img.src = convert(absolute);
    img.loading = "lazy";
  });
}

async function handlePreviewClick(event) {
  const link = event.target.closest("a");
  if (!link) return;
  const href = link.getAttribute("href") || "";
  event.preventDefault();
  if (href.startsWith("#")) {
    const id = decodeURIComponent(href.slice(1));
    const target = document.getElementById(id);
    if (target)
      target.scrollIntoView({
        behavior: reduceMotionMedia.matches ? "auto" : "smooth",
        block: "start",
      });
  } else if (/^https?:/i.test(href) && invoke) {
    try {
      await invoke("open_path", { path: href });
    } catch (error) {
      setStatus(`Gagal membuka tautan: ${error}`, "warn");
    }
  }
}

function startEditing() {
  if (!state.currentReport || !state.currentMarkdown) return;
  state.editing = true;
  els.editor.value = state.currentMarkdown;
  els.editor.hidden = false;
  els.preview.hidden = true;
  els.editBtn.hidden = true;
  els.saveBtn.hidden = false;
  els.discardBtn.hidden = false;
  els.editor.focus();
}

function stopEditing() {
  state.editing = false;
  els.editor.hidden = true;
  els.preview.hidden = false;
  els.saveBtn.hidden = true;
  els.discardBtn.hidden = true;
  if (state.currentReport) els.editBtn.hidden = false;
}

async function saveEditing() {
  if (!state.currentReport?.output_path || !invoke) return;
  const content = els.editor.value;
  try {
    await invoke("save_text_file", {
      path: state.currentReport.output_path,
      content,
    });
    state.currentMarkdown = content;
    renderMarkdown(content);
    stopEditing();
    setStatus("Perubahan Markdown disimpan.", "ok");
  } catch (error) {
    setStatus(`Gagal menyimpan: ${error}`, "error");
  }
}

/* ---------------- events ---------------- */

function wireEvents() {
  els.pickBtn.addEventListener("click", (event) => {
    event.stopPropagation();
    pickFiles();
  });
  els.dropzone.addEventListener("click", (event) => {
    if (event.target.closest("button")) return;
    pickFiles();
  });
  els.clearBtn.addEventListener("click", clearFiles);
  els.outBtn.addEventListener("click", pickOutputDir);
  els.ocrToggle.addEventListener("change", () => {
    state.ocr = els.ocrToggle.checked;
    persistSettings();
  });
  els.convertBtn.addEventListener("click", convertAll);
  els.cancelBtn.addEventListener("click", cancelConversion);
  els.themeBtn.addEventListener("click", cycleTheme);
  els.preview.addEventListener("click", handlePreviewClick);
  els.editBtn.addEventListener("click", startEditing);
  els.saveBtn.addEventListener("click", saveEditing);
  els.discardBtn.addEventListener("click", () => {
    stopEditing();
    if (state.currentMarkdown) renderMarkdown(state.currentMarkdown);
  });
  els.openBtn.addEventListener("click", () => {
    const path = els.openBtn.dataset.path;
    if (path && invoke) {
      invoke("open_path", { path }).catch((error) =>
        setStatus(`Gagal membuka folder: ${error}`, "warn")
      );
    }
  });

  darkMedia.addEventListener?.("change", () => {
    if (state.theme === "auto") applyTheme();
  });

  window.addEventListener("keydown", (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "o") {
      event.preventDefault();
      pickFiles();
    } else if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
      event.preventDefault();
      convertAll();
    } else if (event.key === "Escape" && state.editing) {
      stopEditing();
      if (state.currentMarkdown) renderMarkdown(state.currentMarkdown);
    }
  });
}

async function wireTauriEvents() {
  if (!listen) return;
  await listen("convert-progress", (event) => onProgress(event.payload));
  await listen("tauri://drag-enter", () => els.dropzone.classList.add("dragging"));
  await listen("tauri://drag-leave", () => els.dropzone.classList.remove("dragging"));
  await listen("tauri://drag-drop", (event) => {
    els.dropzone.classList.remove("dragging");
    addPaths(event.payload?.paths || []);
  });
}

function init() {
  const saved = loadSettings();
  if (typeof saved.ocr === "boolean") state.ocr = saved.ocr;
  els.ocrToggle.checked = state.ocr;
  if (typeof saved.outputDir === "string" && saved.outputDir) {
    state.outputDir = saved.outputDir;
    els.outLabel.textContent = saved.outputDir;
    els.outLabel.title = saved.outputDir;
  }
  if (["auto", "light", "dark"].includes(saved.theme)) state.theme = saved.theme;
  applyTheme();

  wireEvents();
  wireTauriEvents().catch(() => {});
  updateConvertButton();
  if (!invoke) {
    setStatus("Mode browser: jalankan lewat aplikasi desktop Markdoit untuk mengonversi.", "warn");
  }
}

init();
