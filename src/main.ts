import { getApi, type Api, type FormField, type Hit, type PageInfo, type PageRect, type Rect } from "./api";
import { icons } from "./icons";

interface Tab {
  id: number; name: string; path: string; pages: PageInfo[]; zoom: number; scroll: number; dirty: boolean;
  cur: number; pending: PageRect[]; hits: Hit[]; hitIdx: number; query: string; fields: FormField[];
}
type Mode = "select" | "redact" | "sign";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const el = <K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", text = "") => {
  const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e;
};
const dpr = () => Math.min(window.devicePixelRatio || 1, 2);
const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));

let api: Api;
const tabs: Tab[] = [];
let active: Tab | null = null;
let mode: Mode = "select";
let signature: { png: Uint8Array; w: number; h: number } | null = null;

// per-render state
let pageEls: HTMLDivElement[] = [];
let thumbEls: HTMLDivElement[] = [];
let urls: (string | null)[] = [];
let gen = 0;
let pageObs: IntersectionObserver | null = null;
let thumbObs: IntersectionObserver | null = null;

/* ---------- helpers: toast, modal ---------- */
function toast(msg: string, err = false) {
  const t = el("div", "toast" + (err ? " err" : ""), msg); $("toasts").append(t);
  setTimeout(() => t.remove(), err ? 5000 : 2600);
}
function modal(title: string, text: string, buttons: { label: string; kind?: string; value: string }[], content?: HTMLElement): Promise<string> {
  return new Promise((resolve) => {
    const scrim = el("div", "scrim"); const m = el("div", "modal"); m.setAttribute("role", "dialog");
    m.append(el("h2", "", title)); if (text) m.append(el("p", "", text)); if (content) m.append(content);
    const row = el("div", "row");
    const done = (v: string) => { scrim.remove(); document.removeEventListener("keydown", onKey, true); resolve(v); };
    for (const b of buttons) { const btn = el("button", b.kind ?? "ghost", b.label); btn.onclick = () => done(b.value); row.append(btn); }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.stopPropagation(); done("cancel"); }
      else if (e.key === "Enter" && (e.target as HTMLElement).tagName !== "BUTTON") { e.preventDefault(); done(buttons[buttons.length - 1].value); }
    };
    document.addEventListener("keydown", onKey, true);
    m.append(row); scrim.append(m); scrim.onmousedown = (e) => { if (e.target === scrim) done("cancel"); };
    $("modal-root").append(scrim);
    (m.querySelector("input") as HTMLElement | null)?.focus();
  });
}
const confirmBox = async (title: string, text: string, ok: string, danger = false) =>
  (await modal(title, text, [{ label: "Cancel", value: "cancel" }, { label: ok, kind: danger ? "danger" : "primary", value: "ok" }])) === "ok";

/* ---------- theme ---------- */
function applyTheme(t: "light" | "dark") {
  document.documentElement.dataset.theme = t;
  try { localStorage.setItem("theme", t); } catch { /* storage unavailable */ }
}
{
  let t: string | null = null;
  try { t = localStorage.getItem("theme"); } catch { /* ignore */ }
  applyTheme(t === "light" || t === "dark" ? t : matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
}

/* ---------- opening documents ---------- */
const baseName = (p: string) => p.split(/[\\/]/).pop() || p;

async function openWithPassword(fn: (pw?: string) => Promise<import("./api").DocInfo>, label: string) {
  let pw: string | undefined;
  for (;;) {
    try { return await fn(pw); }
    catch (e) {
      if (!String(e).toLowerCase().includes("password")) throw e;
      const input = el("input"); input.type = "password"; input.placeholder = "Password";
      const r = await modal("Password required", `“${label}” is protected.`, [{ label: "Cancel", value: "cancel" }, { label: "Open", kind: "primary", value: "ok" }], input);
      if (r !== "ok") return null;
      pw = input.value;
    }
  }
}

async function openPaths(paths: string[]) {
  for (const path of paths) {
    const existing = tabs.find((t) => t.path === path);
    if (existing) { activate(existing); continue; }
    try {
      const info = await openWithPassword((pw) => api.open(path, pw), baseName(path));
      if (!info) continue;
      const tab: Tab = { id: info.id, name: baseName(path), path, pages: info.pages, zoom: 1, scroll: 0, dirty: false, cur: 0, pending: [], hits: [], hitIdx: -1, query: "", fields: [] };
      tabs.push(tab); activate(tab, true); void refreshFields(tab, true);
    } catch (e) { toast(`Could not open ${baseName(path)}: ${e}`, true); }
  }
}

async function closeTab(tab: Tab) {
  if (tab.dirty && !(await confirmBox("Close without saving?", `“${tab.name}” has unsaved changes.`, "Discard", true))) return;
  const i = tabs.indexOf(tab); tabs.splice(i, 1);
  api.close(tab.id).catch(() => {});
  if (active === tab) { active = null; activate(tabs[Math.min(i, tabs.length - 1)] ?? null); } else renderTabs();
}

/* ---------- tabs & chrome ---------- */
function renderTabs() {
  const host = $("tabs"); host.replaceChildren();
  for (const t of tabs) {
    const b = el("div", "tab"); b.setAttribute("role", "tab"); b.setAttribute("aria-selected", String(t === active)); b.tabIndex = 0; b.title = t.path;
    if (t.dirty) b.append(el("span", "dot"));
    b.append(el("span", "name", t.name));
    const x = el("button", "x"); x.innerHTML = icons.close; x.setAttribute("aria-label", "Close tab");
    x.onclick = (e) => { e.stopPropagation(); closeTab(t); };
    b.append(x); b.onclick = () => activate(t);
    b.onauxclick = (e) => { if (e.button === 1) closeTab(t); };
    b.onkeydown = (e) => { if (e.key === "Enter") activate(t); };
    host.append(b);
  }
}

const toolDefs: { id: string; icon: string; label: string; needsDoc: boolean; sep?: boolean }[] = [
  { id: "select", icon: "select", label: "Select", needsDoc: false },
  { id: "search", icon: "search", label: "Search (Ctrl+F)", needsDoc: true },
  { id: "redact", icon: "redact", label: "Redact", needsDoc: true },
  { id: "sign", icon: "sign", label: "Sign", needsDoc: true, sep: true },
  { id: "rotate", icon: "rotate", label: "Rotate page", needsDoc: true },
  { id: "delete", icon: "trash", label: "Delete page", needsDoc: true },
  { id: "merge", icon: "merge", label: "Append PDF…", needsDoc: true, sep: true },
  { id: "save", icon: "save", label: "Save (Ctrl+S)", needsDoc: true },
];
function buildTools() {
  const host = $("tools");
  for (const d of toolDefs) {
    if (d.sep) { host.append(el("div", "div")); }
    const b = el("button", "icon-btn"); b.id = "tool-" + d.id; b.innerHTML = icons[d.icon]; b.title = d.label; b.setAttribute("aria-label", d.label);
    b.onclick = () => toolAction(d.id); host.append(b);
  }
}
function syncChrome() {
  const has = !!active;
  $("workspace").dataset.mode = mode;
  $("empty").hidden = has; $("tools").style.display = has ? "flex" : "none";
  $("dock").style.display = has ? "flex" : "none"; $("thumbs").style.display = has ? "" : "none";
  for (const m of ["select", "redact", "sign"] as Mode[]) $("tool-" + m).classList.toggle("active", mode === m);
  $("tool-search").classList.toggle("active", !$("searchbar").hidden);
  if (active) { $("z-label").textContent = Math.round(active.zoom * 100) + "%"; $("page-label").textContent = `${active.cur + 1} / ${active.pages.length}`; }
  const n = active?.pending.length ?? 0;
  $("redact-bar").hidden = !(mode === "redact" && has);
  $("redact-count").textContent = n ? `${n} area${n > 1 ? "s" : ""} marked` : "Drag on a page to mark content";
  ($("redact-apply") as HTMLButtonElement).disabled = n === 0; ($("redact-clear") as HTMLButtonElement).disabled = n === 0;
  document.title = active ? `${active.name}${active.dirty ? " •" : ""} – PDFer` : "PDFer";
  $("pages").querySelectorAll<HTMLElement>(".ov").forEach(setOverlayMode);
}
function setMode(m: Mode) { mode = m; syncChrome(); }

async function toolAction(id: string) {
  if (!active && id !== "select") return;
  switch (id) {
    case "select": setMode("select"); break;
    case "search": toggleSearch(); break;
    case "redact": setMode(mode === "redact" ? "select" : "redact"); break;
    case "sign": await startSign(); break;
    case "rotate": await mutate((t) => api.rotate(t.id, t.cur, 90), true); break;
    case "delete": await deleteCurrent(); break;
    case "merge": {
      const [p] = await api.pickOpen(false); if (!p || !active) break;
      await mutate(async (t) => (await openWithPassword((pw) => api.merge(t.id, p, pw), baseName(p))) ?? undefined, false);
      toast("Pages appended"); break;
    }
    case "save": await save(); break;
  }
}

/* ---------- document mutations ---------- */
async function mutate(fn: (t: Tab) => Promise<import("./api").DocInfo | undefined>, keepPage: boolean) {
  const t = active; if (!t) return;
  try {
    const info = await fn(t); if (!info) return;
    t.pages = info.pages; t.dirty = true; t.cur = clamp(t.cur, 0, t.pages.length - 1); t.hits = []; t.hitIdx = -1;
    try { t.fields = await api.listFields(t.id); } catch { t.fields = []; }
    buildPages(keepPage ? t.cur : undefined); renderTabs(); syncChrome(); updateSearchCount();
  } catch (e) { toast(String(e), true); }
}
async function deleteCurrent() {
  const t = active!;
  if (t.pages.length < 2) return toast("A PDF needs at least one page", true);
  if (!(await confirmBox(`Delete page ${t.cur + 1}?`, "You can still close without saving to undo this.", "Delete", true))) return;
  await mutate((x) => api.deletePages(x.id, [x.cur]), true);
}
async function save() {
  const t = active; if (!t) return;
  const path = await api.pickSave(t.name); if (!path) return;
  try { await api.save(t.id, path); t.dirty = false; t.path = path; t.name = baseName(path); renderTabs(); syncChrome(); toast("Saved"); }
  catch (e) { toast(`Save failed: ${e}`, true); }
}

/* ---------- page rendering ---------- */
function activate(t: Tab | null, fresh = false) {
  if (active) active.scroll = $("viewer").scrollTop;
  active = t; renderTabs();
  if (t) { buildPages(undefined, fresh ? undefined : t.scroll); if (fresh) fitWidth(); $("searchbar").hidden = true; }
  else { $("pages").replaceChildren(); $("thumbs").replaceChildren(); }
  if (mode !== "select" && !t) mode = "select";
  syncChrome();
}

function buildPages(scrollToPage?: number, scrollTop?: number) {
  const t = active!; gen++; pageObs?.disconnect(); thumbObs?.disconnect();
  urls.forEach((u) => u && URL.revokeObjectURL(u)); urls = t.pages.map(() => null);
  const host = $("pages"), th = $("thumbs"); host.replaceChildren(); th.replaceChildren(); pageEls = []; thumbEls = [];
  const viewer = $("viewer");
  const myGen = gen;
  pageObs = new IntersectionObserver((entries) => {
    for (const e of entries) {
      const i = Number((e.target as HTMLElement).dataset.i);
      if (e.isIntersecting) loadPage(i, myGen); else unloadPage(i);
    }
  }, { root: viewer, rootMargin: "1200px 0px" });
  thumbObs = new IntersectionObserver((entries) => {
    for (const e of entries) if (e.isIntersecting) { thumbObs!.unobserve(e.target); loadThumb(Number((e.target as HTMLElement).dataset.i), myGen); }
  }, { root: th, rootMargin: "400px 0px" });

  t.pages.forEach((p, i) => {
    const d = el("div", "page"); d.dataset.i = String(i); d.style.width = p.width_pt * t.zoom + "px"; d.style.height = p.height_pt * t.zoom + "px";
    d.setAttribute("aria-label", `Page ${i + 1}`);
    const ov = el("div", "ov"); d.append(ov); setOverlayMode(ov); attachOverlay(ov, i);
    d.append(el("div", "fl"));
    host.append(d); pageEls.push(d); pageObs!.observe(d); drawOverlay(i); drawFieldLayer(i);
    const tb = el("div", "thumb" + (i === t.cur ? " cur" : "")); tb.dataset.i = String(i);
    const box = el("div", "tbox"); box.style.aspectRatio = `${p.width_pt} / ${p.height_pt}`; tb.append(box, el("span", "", String(i + 1)));
    tb.onclick = () => { if (!suppressClick) goToPage(i); }; tb.onpointerdown = (ev) => startThumbDrag(ev, i);
    th.append(tb); thumbEls.push(tb); thumbObs!.observe(tb);
  });
  if (scrollTop !== undefined) viewer.scrollTop = scrollTop;
  else if (scrollToPage !== undefined) requestAnimationFrame(() => goToPage(scrollToPage, false));
  else viewer.scrollTop = 0;
}

async function loadPage(i: number, g: number) {
  const t = active; if (!t || g !== gen || urls[i]) return;
  const p = t.pages[i]; const scale = clamp(t.zoom * dpr(), 0.2, 6);
  urls[i] = "pending";
  try {
    const blob = await api.render(t.id, i, scale);
    if (g !== gen || urls[i] !== "pending") return;
    const url = URL.createObjectURL(blob); urls[i] = url;
    const img = new Image(); img.alt = ""; img.draggable = false; img.src = url;
    pageEls[i].querySelector("img")?.remove(); pageEls[i].prepend(img);
    void p;
  } catch (e) { urls[i] = null; if (g === gen) toast(`Render failed: ${e}`, true); }
}
function unloadPage(i: number) {
  const u = urls[i]; if (!u || u === "pending") { if (u === "pending") urls[i] = null; return; }
  URL.revokeObjectURL(u); urls[i] = null; pageEls[i]?.querySelector("img")?.remove();
}
async function loadThumb(i: number, g: number) {
  const t = active; if (!t || g !== gen) return;
  const p = t.pages[i]; const scale = (108 / p.width_pt) * dpr();
  try {
    const blob = await api.render(t.id, i, scale); if (g !== gen) return;
    const img = new Image(); img.alt = ""; img.draggable = false; img.src = URL.createObjectURL(blob); img.onload = () => URL.revokeObjectURL(img.src);
    thumbEls[i].querySelector(".tbox")!.replaceChildren(img);
  } catch { /* thumbnails are best-effort */ }
}
async function refreshPage(i: number) {
  unloadPage(i); await loadPage(i, gen);
  const t = active; if (!t) return;
  const p = t.pages[i]; const blob = await api.render(t.id, i, (108 / p.width_pt) * dpr());
  const img = new Image(); img.draggable = false; img.src = URL.createObjectURL(blob); thumbEls[i]?.querySelector(".tbox")?.replaceChildren(img);
}

function goToPage(i: number, smooth = true) {
  const t = active; if (!t) return; i = clamp(i, 0, t.pages.length - 1);
  const viewer = $("viewer"); const target = pageEls[i].offsetTop - 20;
  viewer.scrollTo({ top: target, behavior: smooth ? "smooth" : "auto" }); setCurrent(i);
}
function setCurrent(i: number) {
  const t = active; if (!t || t.cur === i && thumbEls[i]?.classList.contains("cur")) return;
  t.cur = i; thumbEls.forEach((e, k) => e.classList.toggle("cur", k === i));
  thumbEls[i]?.scrollIntoView({ block: "nearest" }); $("page-label").textContent = `${i + 1} / ${t.pages.length}`;
}
$("viewer").addEventListener("scroll", () => {
  const t = active; if (!t) return; const v = $("viewer"); const mid = v.scrollTop + v.clientHeight * 0.4;
  let best = 0; for (let i = 0; i < pageEls.length; i++) { if (pageEls[i].offsetTop <= mid) best = i; else break; }
  setCurrent(best);
}, { passive: true });

/* ---------- zoom ---------- */
function setZoom(z: number) {
  const t = active; if (!t) return; z = clamp(z, 0.25, 4); if (Math.abs(z - t.zoom) < 0.001) return;
  const v = $("viewer"); const ratio = v.scrollHeight ? v.scrollTop / v.scrollHeight : 0;
  t.zoom = z; buildPages(); v.scrollTop = ratio * v.scrollHeight; syncChrome();
}
function fitWidth() {
  const t = active; if (!t) return; const maxW = Math.max(...t.pages.map((p) => p.width_pt));
  setZoom(clamp(($("viewer").clientWidth - 64) / maxW, 0.25, 4)); syncChrome();
}
$("viewer").addEventListener("wheel", (e) => { if (e.ctrlKey) { e.preventDefault(); setZoom((active?.zoom ?? 1) * (e.deltaY < 0 ? 1.1 : 1 / 1.1)); } }, { passive: false });

/* ---------- overlays: search hits, redaction boxes, signature placement ---------- */
function pageCoords(ev: PointerEvent, ov: HTMLElement) {
  const r = ov.getBoundingClientRect(); return { x: ev.clientX - r.left, y: ev.clientY - r.top };
}
function setOverlayMode(ov: HTMLElement) {
  ov.classList.toggle("draw", mode === "redact"); ov.classList.toggle("place", mode === "sign");
}
function drawOverlay(i: number) {
  const t = active; if (!t) return; const ov = pageEls[i].querySelector(".ov")!; ov.replaceChildren();
  const h = t.pages[i].height_pt, z = t.zoom;
  const box = (r: Rect, cls: string) => {
    const b = el("div", cls); b.style.left = r.left * z + "px"; b.style.width = (r.right - r.left) * z + "px";
    b.style.top = (h - r.top) * z + "px"; b.style.height = (r.top - r.bottom) * z + "px"; ov.append(b);
  };
  t.hits.forEach((hit, k) => { if (hit.page === i) box(hit, "hit" + (k === t.hitIdx ? " cur" : "")); });
  t.pending.forEach((r) => { if (r.page === i) box(r, "rbox"); });
}
function drawAllOverlays() { pageEls.forEach((_, i) => drawOverlay(i)); }

function attachOverlay(ov: HTMLElement, i: number) {
  let start: { x: number; y: number } | null = null; let live: HTMLElement | null = null;
  ov.addEventListener("pointerdown", (ev) => {
    const t = active; if (!t) return;
    if (mode === "sign" && signature) { placeSignature(i, pageCoords(ev, ov)); return; }
    if (mode !== "redact") return;
    start = pageCoords(ev, ov); ov.setPointerCapture(ev.pointerId);
    live = el("div", "rbox live"); ov.append(live); ev.preventDefault();
  });
  ov.addEventListener("pointermove", (ev) => {
    if (!start || !live) return; const c = pageCoords(ev, ov);
    live.style.left = Math.min(start.x, c.x) + "px"; live.style.top = Math.min(start.y, c.y) + "px";
    live.style.width = Math.abs(c.x - start.x) + "px"; live.style.height = Math.abs(c.y - start.y) + "px";
  });
  const end = (ev: PointerEvent) => {
    if (!start || !live) return; const t = active!; const c = pageCoords(ev, ov); const z = t.zoom, h = t.pages[i].height_pt;
    const w = Math.abs(c.x - start.x), hh = Math.abs(c.y - start.y);
    if (w > 4 && hh > 4) {
      const x0 = Math.min(start.x, c.x), y0 = Math.min(start.y, c.y);
      t.pending.push({ page: i, left: x0 / z, right: (x0 + w) / z, top: h - y0 / z, bottom: h - (y0 + hh) / z });
    }
    start = null; live = null; drawOverlay(i); syncChrome();
  };
  ov.addEventListener("pointerup", end); ov.addEventListener("pointercancel", () => { start = null; live = null; drawOverlay(i); });
}

/* ---------- form fields ---------- */
async function refreshFields(t: Tab, announce = false) {
  try { t.fields = await api.listFields(t.id); } catch { t.fields = []; }
  if (active === t) pageEls.forEach((_, i) => drawFieldLayer(i));
  const fillable = t.fields.filter((f) => !f.read_only).length;
  if (announce && fillable && active === t) toast(`Fillable form · ${fillable} field${fillable > 1 ? "s" : ""}`);
}
const CHECK = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 5 5 9-10"/></svg>';
function drawFieldLayer(i: number) {
  const t = active; const layer = pageEls[i]?.querySelector(".fl"); if (!t || !layer) return;
  layer.replaceChildren(); const h = t.pages[i].height_pt, z = t.zoom;
  const place = (e: HTMLElement, f: FormField) => {
    e.style.left = f.left * z + "px"; e.style.top = (h - f.top) * z + "px";
    e.style.width = (f.right - f.left) * z + "px"; e.style.height = (f.top - f.bottom) * z + "px";
  };
  for (const f of t.fields) {
    if (f.page !== i) continue;
    const label = f.name || "field"; const fs = clamp((f.top - f.bottom) * z * 0.6, 9, 22) + "px";
    if (f.read_only) {
      const b = el("div", "f ro", f.value ?? ""); b.style.fontSize = fs; b.title = f.kind === "signature" ? "Signature field" : "This field type can't be edited yet"; place(b, f); layer.append(b);
    } else if (f.kind === "text") {
      const multi = (f.top - f.bottom) > 40;
      const inp = multi ? el("textarea", "f txt") : el("input", "f txt");
      if (!multi) (inp as HTMLInputElement).type = "text";
      inp.value = f.value ?? ""; inp.style.fontSize = multi ? clamp(12 * z, 9, 20) + "px" : fs; inp.spellcheck = false;
      inp.setAttribute("aria-label", label); place(inp, f);
      inp.addEventListener("change", async () => {
        try { await api.setFieldText(t.id, f.page, f.idx, inp.value); f.value = inp.value; t.dirty = true; renderTabs(); syncChrome(); }
        catch (e) { toast(`Could not set field: ${e}`, true); inp.value = f.value ?? ""; }
      });
      if (!multi) inp.addEventListener("keydown", (e) => { if ((e as KeyboardEvent).key === "Enter") (inp as HTMLInputElement).blur(); });
      layer.append(inp);
    } else if (f.kind === "checkbox" || f.kind === "radio") {
      const radio = f.kind === "radio"; const b = el("button", "f chk" + (radio ? " radio" : ""));
      b.setAttribute("role", radio ? "radio" : "checkbox"); b.setAttribute("aria-checked", String(!!f.checked)); b.setAttribute("aria-label", label);
      b.innerHTML = f.checked ? (radio ? "<i></i>" : CHECK) : ""; place(b, f);
      b.onclick = async () => {
        const next = radio ? true : !f.checked; if (radio && f.checked) return;
        try { await api.setFieldChecked(t.id, f.page, f.idx, next); t.dirty = true; renderTabs(); syncChrome(); await refreshFields(t); }
        catch (e) { toast(`Could not set field: ${e}`, true); }
      };
      layer.append(b);
    }
  }
}

/* ---------- drag to reorder pages ---------- */
let suppressClick = false;
function startThumbDrag(ev: PointerEvent, from: number) {
  if (ev.button !== 0 || !active || active.pages.length < 2) return;
  const t = active; const th = $("thumbs"); const startY = ev.clientY, startX = ev.clientX;
  let dragging = false; let ghost: HTMLElement | null = null; let line: HTMLElement | null = null; let slot = from; let raf = 0; let lastY = ev.clientY;
  const slotAt = (y: number) => {
    for (let k = 0; k < thumbEls.length; k++) { const r = thumbEls[k].getBoundingClientRect(); if (y < r.top + r.height / 2) return k; }
    return thumbEls.length;
  };
  const showLine = () => {
    if (!line) { line = el("div", "drop-line"); th.append(line); }
    const k = slot; const ref = thumbEls[Math.min(k, thumbEls.length - 1)];
    const y = k < thumbEls.length ? ref.offsetTop - 7 : ref.offsetTop + ref.offsetHeight + 5; line.style.top = y + "px";
  };
  const autoscroll = () => {
    if (!dragging) return; const r = th.getBoundingClientRect();
    if (lastY < r.top + 40) th.scrollTop -= 10; else if (lastY > r.bottom - 40) th.scrollTop += 10;
    slot = slotAt(lastY); showLine(); raf = requestAnimationFrame(autoscroll);
  };
  const move = (e: PointerEvent) => {
    lastY = e.clientY;
    if (!dragging) {
      if (Math.hypot(e.clientX - startX, e.clientY - startY) < 6) return;
      dragging = true; document.body.classList.add("reordering"); thumbEls[from].classList.add("dragging");
      ghost = el("div", "thumb drag-ghost"); const gb = el("div", "tbox"); gb.style.aspectRatio = `${t.pages[from].width_pt} / ${t.pages[from].height_pt}`;
      const src = thumbEls[from].querySelector("img");
      if (src && src.complete && src.naturalWidth) { // copy pixels; the blob URL may already be released
        const c = document.createElement("canvas"); c.width = src.naturalWidth; c.height = src.naturalHeight; c.style.cssText = "width:100%;height:100%;display:block";
        c.getContext("2d")!.drawImage(src, 0, 0); gb.append(c);
      }
      ghost.append(gb); document.body.append(ghost);
      raf = requestAnimationFrame(autoscroll);
    }
    ghost!.style.left = e.clientX + 8 + "px"; ghost!.style.top = e.clientY - 30 + "px";
    slot = slotAt(e.clientY); showLine();
  };
  const end = async (e: PointerEvent) => {
    window.removeEventListener("pointermove", move); window.removeEventListener("pointerup", end); window.removeEventListener("pointercancel", end);
    if (!dragging) return;
    cancelAnimationFrame(raf); ghost?.remove(); line?.remove(); document.body.classList.remove("reordering"); thumbEls[from]?.classList.remove("dragging");
    suppressClick = true; setTimeout(() => (suppressClick = false), 0);
    if (e.type === "pointercancel") return;
    slot = slotAt(e.clientY); const to = slot > from ? slot - 1 : slot; if (to === from) return;
    const order = t.pages.map((_, i) => i); order.splice(from, 1); order.splice(to, 0, from);
    t.cur = to; await mutate((x) => api.reorder(x.id, order), true);
  };
  window.addEventListener("pointermove", move); window.addEventListener("pointerup", end); window.addEventListener("pointercancel", end);
}

async function applyRedaction() {
  const t = active; if (!t || !t.pending.length) return;
  if (!(await confirmBox("Permanently redact?", "Marked areas are burned into the page and the original text beneath is destroyed. Redacted pages become flat images (text not selectable, form fields on them removed).", "Redact", true))) return;
  const rects = t.pending; t.pending = [];
  await mutate((x) => api.redact(x.id, rects), true); setMode("select"); toast("Redaction applied");
}
$("redact-apply").onclick = applyRedaction;
$("redact-clear").onclick = () => { if (active) { active.pending = []; drawAllOverlays(); syncChrome(); } };

/* ---------- signature ---------- */
async function startSign() {
  if (!signature) { const ok = await captureSignature(); if (!ok) return; }
  setMode("sign"); toast("Click a page to place your signature · Esc to stop");
}
async function placeSignature(i: number, c: { x: number; y: number }) {
  const t = active!; if (!signature) return; const z = t.zoom, h = t.pages[i].height_pt;
  const w = 160, hh = (w * signature.h) / signature.w; const cx = c.x / z, cy = h - c.y / z;
  const r: Rect = { left: cx - w / 2, right: cx + w / 2, top: cy + hh / 2, bottom: cy - hh / 2 };
  try { await api.stamp(t.id, i, signature.png, r); t.dirty = true; renderTabs(); syncChrome(); await refreshPage(i); setMode("select"); }
  catch (e) { toast(String(e), true); }
}
function trimCanvas(src: HTMLCanvasElement) {
  const g = src.getContext("2d")!; const { width: W, height: H } = src; const d = g.getImageData(0, 0, W, H).data;
  let x0 = W, y0 = H, x1 = 0, y1 = 0;
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) if (d[(y * W + x) * 4 + 3] > 8) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
  if (x1 <= x0 || y1 <= y0) return null; const pad = 6;
  x0 = Math.max(0, x0 - pad); y0 = Math.max(0, y0 - pad); x1 = Math.min(W - 1, x1 + pad); y1 = Math.min(H - 1, y1 + pad);
  const out = document.createElement("canvas"); out.width = x1 - x0 + 1; out.height = y1 - y0 + 1;
  out.getContext("2d")!.drawImage(src, x0, y0, out.width, out.height, 0, 0, out.width, out.height); return out;
}
async function captureSignature(): Promise<boolean> {
  const wrap = el("div"); wrap.style.cssText = "display:flex;flex-direction:column;gap:10px";
  const seg = el("div", "seg"); const bDraw = el("button", "", "Draw"), bType = el("button", "", "Type");
  seg.append(bDraw, bType);
  const pad = el("canvas", "sigpad"); const typed = el("input"); typed.type = "text"; typed.placeholder = "Type your name"; typed.hidden = true;
  wrap.append(seg, pad, typed);
  const W = 800, H = 320; pad.width = W; pad.height = H; const g = pad.getContext("2d")!;
  g.lineWidth = 5; g.lineCap = "round"; g.lineJoin = "round"; g.strokeStyle = "#101a4a";
  let drawing = false, last = { x: 0, y: 0 }; let useType = false;
  const pos = (e: PointerEvent) => { const r = pad.getBoundingClientRect(); return { x: ((e.clientX - r.left) / r.width) * W, y: ((e.clientY - r.top) / r.height) * H }; };
  pad.onpointerdown = (e) => { if (useType) return; drawing = true; last = pos(e); pad.setPointerCapture(e.pointerId); g.beginPath(); g.moveTo(last.x, last.y); g.lineTo(last.x + 0.01, last.y); g.stroke(); };
  pad.onpointermove = (e) => { if (!drawing) return; const p = pos(e); g.beginPath(); g.moveTo(last.x, last.y); g.lineTo(p.x, p.y); g.stroke(); last = p; };
  pad.onpointerup = () => (drawing = false);
  const renderTyped = () => { g.clearRect(0, 0, W, H); g.fillStyle = "#101a4a"; g.font = "italic 120px 'Segoe Script','Brush Script MT','Snell Roundhand',cursive"; g.textBaseline = "middle"; g.textAlign = "center"; g.fillText(typed.value, W / 2, H / 2, W - 40); };
  const setType = (v: boolean) => { useType = v; bDraw.setAttribute("aria-pressed", String(!v)); bType.setAttribute("aria-pressed", String(v)); typed.hidden = !v; g.clearRect(0, 0, W, H); if (v) { renderTyped(); typed.focus(); } };
  bDraw.onclick = () => setType(false); bType.onclick = () => setType(true); typed.oninput = renderTyped; setType(false);
  const r = await modal("Your signature", "Draw or type it. It stays on this device and is placed as an image.", [
    { label: "Cancel", value: "cancel" }, { label: "Clear", value: "clear" }, { label: "Use signature", kind: "primary", value: "ok" }], wrap);
  if (r === "clear") { g.clearRect(0, 0, W, H); if (useType) typed.value = ""; return captureSignature(); }
  if (r !== "ok") return false;
  const trimmed = trimCanvas(pad); if (!trimmed) { toast("Signature is empty", true); return false; }
  const blob: Blob = await new Promise((res) => trimmed.toBlob((b) => res(b!), "image/png"));
  signature = { png: new Uint8Array(await blob.arrayBuffer()), w: trimmed.width, h: trimmed.height }; return true;
}

/* ---------- search ---------- */
let searchTimer = 0;
function toggleSearch(force?: boolean) {
  const bar = $("searchbar"); bar.hidden = force !== undefined ? !force : !bar.hidden;
  if (!bar.hidden) { ($("search-input") as HTMLInputElement).focus(); ($("search-input") as HTMLInputElement).select(); }
  else if (active) { active.hits = []; active.hitIdx = -1; drawAllOverlays(); }
  syncChrome();
}
async function runSearch() {
  const t = active; if (!t) return; const q = ($("search-input") as HTMLInputElement).value; t.query = q;
  if (!q) { t.hits = []; t.hitIdx = -1; drawAllOverlays(); updateSearchCount(); return; }
  try { t.hits = await api.search(t.id, q, false); } catch (e) { toast(String(e), true); return; }
  t.hitIdx = t.hits.length ? 0 : -1; drawAllOverlays(); updateSearchCount(); if (t.hitIdx >= 0) revealHit();
}
function updateSearchCount() {
  const t = active; $("search-count").textContent = !t || !t.query ? "" : t.hits.length ? `${t.hitIdx + 1} / ${t.hits.length}` : "No results";
}
function stepHit(d: number) {
  const t = active; if (!t || !t.hits.length) return; t.hitIdx = (t.hitIdx + d + t.hits.length) % t.hits.length;
  drawAllOverlays(); updateSearchCount(); revealHit();
}
function revealHit() {
  const t = active!; const h = t.hits[t.hitIdx]; const v = $("viewer");
  const y = pageEls[h.page].offsetTop + (t.pages[h.page].height_pt - h.top) * t.zoom;
  v.scrollTo({ top: y - v.clientHeight * 0.35, behavior: "smooth" });
}
$("search-input").addEventListener("input", () => { clearTimeout(searchTimer); searchTimer = window.setTimeout(runSearch, 200); });
$("search-input").addEventListener("keydown", (e) => {
  if (e.key === "Enter") { e.preventDefault(); const t = active; if (t && ($("search-input") as HTMLInputElement).value === t.query && t.hits.length) stepHit(e.shiftKey ? -1 : 1); else runSearch(); }
  if (e.key === "Escape") { toggleSearch(false); $("viewer").focus(); }
});
$("search-next").onclick = () => stepHit(1); $("search-prev").onclick = () => stepHit(-1); $("search-close").onclick = () => toggleSearch(false);

/* ---------- global wiring ---------- */
async function pickAndOpen() { const p = await api.pickOpen(true); if (p.length) await openPaths(p); }
document.addEventListener("keydown", (e) => {
  const mod = e.ctrlKey || e.metaKey; const k = e.key.toLowerCase();
  if (mod && k === "o") { e.preventDefault(); pickAndOpen(); }
  else if (mod && k === "s") { e.preventDefault(); save(); }
  else if (mod && k === "f" && active) { e.preventDefault(); toggleSearch(true); }
  else if (mod && k === "w" && active) { e.preventDefault(); closeTab(active); }
  else if (mod && (k === "=" || k === "+")) { e.preventDefault(); setZoom((active?.zoom ?? 1) * 1.15); }
  else if (mod && k === "-") { e.preventDefault(); setZoom((active?.zoom ?? 1) / 1.15); }
  else if (mod && k === "0") { e.preventDefault(); fitWidth(); }
  else if (mod && k === "z" && mode === "redact" && active?.pending.length) { e.preventDefault(); active.pending.pop(); drawAllOverlays(); syncChrome(); }
  else if (e.key === "Escape" && mode !== "select") setMode("select");
  else if (!mod && !(e.target as HTMLElement).matches("input") && active) {
    if (e.key === "PageDown") goToPage(active.cur + 1); else if (e.key === "PageUp") goToPage(active.cur - 1);
  }
});

async function main() {
  try { api = await getApi(); } catch (e) { document.body.textContent = String(e); return; }
  $("btn-open").innerHTML = icons.open; $("btn-theme").innerHTML = icons.sun; $("z-out").innerHTML = icons.minus; $("z-in").innerHTML = icons.plus;
  $("z-fit").innerHTML = icons.fit; $("search-prev").innerHTML = icons.up; $("search-next").innerHTML = icons.down; $("search-close").innerHTML = icons.close;
  document.querySelector(".drop-icon")!.innerHTML = icons.doc;
  buildTools(); syncChrome(); renderTabs();
  $("btn-open").onclick = pickAndOpen; $("btn-open-big").onclick = pickAndOpen;
  $("btn-theme").onclick = () => applyTheme(document.documentElement.dataset.theme === "dark" ? "light" : "dark");
  $("z-in").onclick = () => setZoom((active?.zoom ?? 1) * 1.15); $("z-out").onclick = () => setZoom((active?.zoom ?? 1) / 1.15); $("z-fit").onclick = fitWidth;
  api.onDrop((paths) => openPaths(paths), (over) => document.querySelector(".drop")?.classList.toggle("over", over));
  if (import.meta.env.DEV) (window as unknown as { __pdfer: unknown }).__pdfer = { openPaths };
}
main();
