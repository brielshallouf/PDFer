// Dev-only stand-in for the Rust backend so the UI can be developed and tested in a plain browser.
import type { Api, DocInfo, FormField, Hit, PageInfo, PageRect, PageSize, Rect, Rgb } from "./api";

type Mark =
  | { page: number; kind: "redact"; rect: Rect }
  | { page: number; kind: "sig"; rect: Rect; img: ImageBitmap }
  | { page: number; kind: "highlight" | "underline" | "strikeout"; rect: Rect; color: Rgb }
  | { page: number; kind: "note"; x: number; y: number; text: string; color: Rgb }
  | { page: number; kind: "ink"; pts: [number, number][]; color: Rgb; width: number }
  | { page: number; kind: "text"; x: number; y: number; text: string; size: number; color: Rgb };
interface MDoc { pages: PageInfo[]; fields: FormField[]; marks: Mark[] }
interface Snap { pages: PageInfo[]; fields: FormField[]; marks: Mark[] }

export async function mockApi(): Promise<Api> {
  const docs = new Map<number, MDoc>();
  const hist = new Map<number, { undo: Snap[]; redo: Snap[] }>();
  let next = 1;
  const snap = (d: MDoc): Snap => ({ pages: d.pages.map((p) => ({ ...p })), fields: d.fields.map((f) => ({ ...f })), marks: [...d.marks] });
  const restore = (d: MDoc, s: Snap) => { d.pages = s.pages; d.fields = s.fields; d.marks = s.marks; };
  const info = (id: number): DocInfo => {
    const h = hist.get(id)!;
    return { id, pages: docs.get(id)!.pages, can_undo: h.undo.length > 0, can_redo: h.redo.length > 0 };
  };
  const cp = (id: number) => { const h = hist.get(id)!; h.undo.push(snap(docs.get(id)!)); h.redo = []; };
  const fld = (idx: number, name: string, kind: FormField["kind"], top: number, left = 56, w = 260, h = 24, extra: Partial<FormField> = {}): FormField =>
    ({ page: 0, idx, name, kind, left, right: left + w, top, bottom: top - h, value: null, checked: null, read_only: false, ...extra });
  const fresh = (n: number): MDoc => ({
    pages: Array.from({ length: n }, () => ({ width_pt: 595, height_pt: 842 })), marks: [],
    fields: [
      fld(0, "full_name", "text", 620, 56, 260, 24, { value: "" }), fld(1, "email", "text", 580, 56, 260, 24, { value: "" }),
      fld(2, "notes", "text", 540, 56, 360, 70, { value: "" }), fld(3, "agree", "checkbox", 440, 56, 18, 18, { checked: false }),
      fld(4, "plan", "radio", 400, 56, 16, 16, { checked: true }), fld(5, "plan", "radio", 400, 160, 16, 16, { checked: false }),
      fld(6, "country", "combo", 360, 56, 200, 24, { value: "Canada", read_only: true }),
    ],
  });
  const remap = (d: MDoc, map: (number | null)[]) => {
    d.marks = d.marks.flatMap((m) => (map[m.page] == null ? [] : [{ ...m, page: map[m.page]! } as Mark]));
    d.fields = d.fields.flatMap((f) => (map[f.page] == null ? [] : [{ ...f, page: map[f.page]! }]));
  };
  const dims = (s: PageSize): PageInfo => ({ legal: { width_pt: 612, height_pt: 1008 }, letter: { width_pt: 612, height_pt: 792 }, a4: { width_pt: 595, height_pt: 842 } })[s];
  const made = (pages: PageInfo[]): DocInfo => { const id = next++; docs.set(id, { pages, fields: [], marks: [] }); hist.set(id, { undo: [], redo: [] }); return info(id); };
  const lines = ["Quarterly report", "The quick brown fox jumps over the lazy dog.", "Confidential: account 4471-2290-88"];
  const css = (c: Rgb, a = 1) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;
  const edit = (id: number, f: (d: MDoc) => void) => { cp(id); f(docs.get(id)!); return info(id); };

  return {
    async pickFiles(kind) { return kind === "image" ? ["C:/Pictures/scan-1.jpg", "C:/Pictures/scan-2.png"] : kind === "text" ? ["C:/Docs/notes.txt"] : ["C:/Documents/Annual report 2026.pdf"]; },
    async createBlank(size, count) { return made(Array.from({ length: count }, () => dims(size))); },
    async createFromImages(paths, size) { return made(paths.map((_, i) => (size ? dims(size) : i % 2 ? { width_pt: 300, height_pt: 450 } : { width_pt: 450, height_pt: 300 }))); },
    async createFromText(_p, size) { return made([dims(size), dims(size)]); },
    pickOpen: async () => ["C:/Documents/Annual report 2026.pdf"],
    pickSave: async (n) => "C:/Documents/" + n,
    async open() { const id = next++; docs.set(id, fresh(6)); hist.set(id, { undo: [], redo: [] }); return info(id); },
    async close(id) { docs.delete(id); hist.delete(id); },
    async render(id, page, scale) {
      const d = docs.get(id)!; const p = d.pages[page];
      const c = document.createElement("canvas"); c.width = Math.round(p.width_pt * scale); c.height = Math.round(p.height_pt * scale);
      const g = c.getContext("2d")!; g.fillStyle = "#fff"; g.fillRect(0, 0, c.width, c.height); g.scale(scale, scale);
      g.fillStyle = "#1a1b1e"; g.font = "600 26px sans-serif"; g.fillText(lines[0], 56, 90);
      for (let i = 0; i < 28; i++) { g.fillStyle = "#cfd0d4"; g.fillRect(56, 130 + i * 24, 300 + ((i * 53 + page * 17) % 180), 8); }
      g.fillStyle = "#1a1b1e"; g.font = "14px sans-serif"; g.fillText(lines[1], 56, 150); g.fillText(lines[2], 56, 190);
      g.fillStyle = "#888"; g.font = "11px sans-serif"; g.fillText(`${page + 1}`, p.width_pt / 2, p.height_pt - 30);
      const H = p.height_pt;
      for (const m of d.marks.filter((m) => m.page === page)) {
        if (m.kind === "redact") { g.fillStyle = "#000"; g.fillRect(m.rect.left, H - m.rect.top, m.rect.right - m.rect.left, m.rect.top - m.rect.bottom); }
        else if (m.kind === "sig") g.drawImage(m.img, m.rect.left, H - m.rect.top, m.rect.right - m.rect.left, m.rect.top - m.rect.bottom);
        else if (m.kind === "highlight") { g.globalCompositeOperation = "multiply"; g.fillStyle = css(m.color, 0.45); g.fillRect(m.rect.left, H - m.rect.top, m.rect.right - m.rect.left, m.rect.top - m.rect.bottom); g.globalCompositeOperation = "source-over"; }
        else if (m.kind === "underline" || m.kind === "strikeout") {
          const y = m.kind === "underline" ? H - m.rect.bottom : H - (m.rect.top + m.rect.bottom) / 2;
          g.strokeStyle = css(m.color); g.lineWidth = 1.2; g.beginPath(); g.moveTo(m.rect.left, y); g.lineTo(m.rect.right, y); g.stroke();
        } else if (m.kind === "note") {
          g.fillStyle = css(m.color); g.strokeStyle = "rgba(0,0,0,.45)"; g.lineWidth = 0.8; g.beginPath(); g.roundRect(m.x, H - m.y, 20, 20, 3); g.fill(); g.stroke();
          g.strokeStyle = "rgba(0,0,0,.55)"; for (const dy of [6, 10, 14]) { g.beginPath(); g.moveTo(m.x + 4, H - m.y + dy); g.lineTo(m.x + 16, H - m.y + dy); g.stroke(); }
        } else if (m.kind === "ink") {
          g.strokeStyle = css(m.color); g.lineWidth = m.width; g.lineCap = "round"; g.lineJoin = "round"; g.beginPath();
          m.pts.forEach(([x, y], i) => (i ? g.lineTo(x, H - y) : g.moveTo(x, H - y))); g.stroke();
        } else if (m.kind === "text") {
          g.fillStyle = css(m.color); g.font = `${m.size}px Helvetica, Arial, sans-serif`;
          m.text.split("\n").forEach((l, i) => g.fillText(l, m.x, H - m.y + m.size * 0.9 + i * m.size * 1.2));
        }
      }
      return new Promise((res) => c.toBlob((b) => res(b!), "image/png"));
    },
    async search(id, q) {
      if (q.trim().length < 2) return [];
      const out: Hit[] = [];
      docs.get(id)!.pages.forEach((p, i) => {
        out.push({ page: i, left: 56, right: 56 + 8 * q.length, top: p.height_pt - 138, bottom: p.height_pt - 152 });
        out.push({ page: i, left: 56, right: 56 + 8 * q.length, top: p.height_pt - 178, bottom: p.height_pt - 192 });
      });
      return out;
    },
    async listFields(id) { return docs.get(id)!.fields.map((f) => ({ ...f })); },
    async setFieldText(id, page, idx, value) { cp(id); const f = docs.get(id)!.fields.find((f) => f.page === page && f.idx === idx); if (f) f.value = value; },
    async setFieldChecked(id, page, idx, checked) {
      cp(id); const d = docs.get(id)!; const f = d.fields.find((f) => f.page === page && f.idx === idx); if (!f) return;
      if (f.kind === "radio") { if (checked) d.fields.filter((o) => o.name === f.name).forEach((o) => (o.checked = o === f)); } else f.checked = checked;
    },
    async reorder(id, order) { return edit(id, (d) => { const map: (number | null)[] = []; order.forEach((old, k) => (map[old] = k)); d.pages = order.map((o) => d.pages[o]); remap(d, map); }); },
    async rotate(id, page) { return edit(id, (d) => { const p = d.pages[page]; [p.width_pt, p.height_pt] = [p.height_pt, p.width_pt]; }); },
    async deletePages(id, pages) {
      return edit(id, (d) => { let k = 0; const map = d.pages.map((_, i) => (pages.includes(i) ? null : k++)); d.pages = d.pages.filter((_, i) => !pages.includes(i)); remap(d, map); });
    },
    async redact(id, rects: PageRect[]) { return edit(id, (d) => { for (const r of rects) d.marks.push({ page: r.page, rect: r, kind: "redact" }); }); },
    async merge(id) { return edit(id, (d) => { d.pages = d.pages.concat(fresh(2).pages); }); },
    async stamp(id, page, png, rect) {
      const img = await createImageBitmap(new Blob([png as BlobPart], { type: "image/png" }));
      return edit(id, (d) => { d.marks.push({ page, kind: "sig", rect, img }); });
    },
    async markup(id, page, kind, rect, color) { return edit(id, (d) => { d.marks.push({ page, kind, rect, color }); }); },
    async note(id, page, x, y, text, color) { return edit(id, (d) => { d.marks.push({ page, kind: "note", x, y, text, color }); }); },
    async ink(id, page, pts, color, width) { if (!pts.length) throw new Error("invalid stroke"); return edit(id, (d) => { d.marks.push({ page, kind: "ink", pts, color, width }); }); },
    async text(id, page, x, y, text, size, color) { return edit(id, (d) => { d.marks.push({ page, kind: "text", x, y, text, size, color }); }); },
    async undo(id) { const h = hist.get(id)!; const s = h.undo.pop(); if (!s) throw new Error("nothing to undo"); h.redo.push(snap(docs.get(id)!)); restore(docs.get(id)!, s); return info(id); },
    async redo(id) { const h = hist.get(id)!; const s = h.redo.pop(); if (!s) throw new Error("nothing to redo"); h.undo.push(snap(docs.get(id)!)); restore(docs.get(id)!, s); return info(id); },
    async save() {},
    onDrop() {},
  };
}
