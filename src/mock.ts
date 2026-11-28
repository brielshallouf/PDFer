// Dev-only stand-in for the Rust backend so the UI can be developed and tested in a plain browser.
import type { Api, DocInfo, FormField, Hit, PageInfo, PageRect, Rect } from "./api";

interface MDoc { pages: PageInfo[]; fields: FormField[]; marks: { page: number; rect: Rect; kind: "redact" | "sig"; img?: ImageBitmap }[] }

export async function mockApi(): Promise<Api> {
  const docs = new Map<number, MDoc>();
  let next = 1;
  const info = (id: number): DocInfo => ({ id, pages: docs.get(id)!.pages });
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
    d.marks = d.marks.flatMap((m) => (map[m.page] == null ? [] : [{ ...m, page: map[m.page]! }]));
    d.fields = d.fields.flatMap((f) => (map[f.page] == null ? [] : [{ ...f, page: map[f.page]! }]));
  };
  const lines = ["Quarterly report", "The quick brown fox jumps over the lazy dog.", "Confidential: account 4471-2290-88", "Lorem ipsum dolor sit amet, consectetur adipiscing elit."];
  return {
    pickOpen: async () => ["C:/Documents/Annual report 2026.pdf"],
    pickSave: async (n) => "C:/Documents/" + n,
    async open(path) { const id = next++; docs.set(id, fresh(6)); return info(id); },
    async close(id) { docs.delete(id); },
    async render(id, page, scale) {
      const d = docs.get(id)!; const p = d.pages[page];
      const c = document.createElement("canvas"); c.width = Math.round(p.width_pt * scale); c.height = Math.round(p.height_pt * scale);
      const g = c.getContext("2d")!; g.fillStyle = "#fff"; g.fillRect(0, 0, c.width, c.height); g.scale(scale, scale);
      g.fillStyle = "#1a1b1e"; g.font = "600 26px sans-serif"; g.fillText(lines[0], 56, 90);
      g.font = "14px sans-serif"; g.fillStyle = "#444";
      for (let i = 0; i < 28; i++) { g.fillStyle = "#cfd0d4"; g.fillRect(56, 130 + i * 24, 300 + ((i * 53 + page * 17) % 180), 8); }
      g.fillStyle = "#1a1b1e"; g.fillText(lines[1], 56, 790 - 640); g.fillText(lines[2], 56, 790 - 600);
      g.fillStyle = "#888"; g.font = "11px sans-serif"; g.fillText(`${page + 1}`, p.width_pt / 2, p.height_pt - 30);
      for (const m of d.marks.filter((m) => m.page === page)) {
        const r = m.rect;
        if (m.kind === "redact") { g.fillStyle = "#000"; g.fillRect(r.left, p.height_pt - r.top, r.right - r.left, r.top - r.bottom); }
        else if (m.img) g.drawImage(m.img, r.left, p.height_pt - r.top, r.right - r.left, r.top - r.bottom);
      }
      return new Promise((res) => c.toBlob((b) => res(b!), "image/png"));
    },
    async search(id, q) {
      if (q.trim().length < 2) return [];
      const out: Hit[] = [];
      docs.get(id)!.pages.forEach((p, i) => {
        out.push({ page: i, left: 56, right: 56 + 12 * q.length, top: p.height_pt - 640 - 12, bottom: p.height_pt - 640 + 4 });
        out.push({ page: i, left: 56, right: 56 + 12 * q.length, top: p.height_pt - 600 - 12, bottom: p.height_pt - 600 + 4 });
      });
      return out;
    },
    async listFields(id) { return docs.get(id)!.fields.map((f) => ({ ...f })); },
    async setFieldText(id, page, idx, value) { const f = docs.get(id)!.fields.find((f) => f.page === page && f.idx === idx); if (f) f.value = value; },
    async setFieldChecked(id, page, idx, checked) {
      const d = docs.get(id)!; const f = d.fields.find((f) => f.page === page && f.idx === idx); if (!f) return;
      if (f.kind === "radio") { if (checked) d.fields.filter((o) => o.name === f.name).forEach((o) => (o.checked = o === f)); } else f.checked = checked;
    },
    async reorder(id, order) {
      const d = docs.get(id)!; const map: (number | null)[] = []; order.forEach((old, k) => (map[old] = k));
      d.pages = order.map((o) => d.pages[o]); remap(d, map); return info(id);
    },
    async rotate(id, page) { const p = docs.get(id)!.pages[page]; [p.width_pt, p.height_pt] = [p.height_pt, p.width_pt]; return info(id); },
    async deletePages(id, pages) {
      const d = docs.get(id)!; let k = 0; const map = d.pages.map((_, i) => (pages.includes(i) ? null : k++));
      d.pages = d.pages.filter((_, i) => !pages.includes(i)); remap(d, map); return info(id);
    },
    async redact(id, rects: PageRect[]) { const d = docs.get(id)!; for (const r of rects) d.marks.push({ page: r.page, rect: r, kind: "redact" }); return info(id); },
    async merge(id) { const d = docs.get(id)!; d.pages = d.pages.concat(fresh(2).pages); return info(id); },
    async stamp(id, page, png, rect) {
      const img = await createImageBitmap(new Blob([png as BlobPart], { type: "image/png" }));
      docs.get(id)!.marks.push({ page, rect, kind: "sig", img });
    },
    async save() {},
    onDrop() {},
  };
}
