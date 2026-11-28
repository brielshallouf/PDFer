export interface PageInfo { width_pt: number; height_pt: number }
export interface DocInfo { id: number; pages: PageInfo[]; can_undo: boolean; can_redo: boolean }
export interface Rect { left: number; bottom: number; right: number; top: number }
export interface Hit extends Rect { page: number }
export interface PageRect extends Rect { page: number }

export interface FormField extends Rect {
  page: number; idx: number; name: string; kind: "text" | "checkbox" | "radio" | "combo" | "list" | "signature";
  value: string | null; checked: boolean | null; read_only: boolean;
}

export type MarkupKind = "highlight" | "underline" | "strikeout";
export type Rgb = [number, number, number];

export type PageSize = "a4" | "letter" | "legal";
export type FileKind = "pdf" | "image" | "text";

export interface Api {
  pickFiles(kind: FileKind, multiple: boolean): Promise<string[]>;
  createBlank(size: PageSize, count: number): Promise<DocInfo>;
  createFromImages(paths: string[], size: PageSize | null): Promise<DocInfo>;
  createFromText(path: string, size: PageSize, fontSize: number): Promise<DocInfo>;
  markup(id: number, page: number, kind: MarkupKind, rect: Rect, color: Rgb): Promise<DocInfo>;
  note(id: number, page: number, x: number, y: number, text: string, color: Rgb): Promise<DocInfo>;
  ink(id: number, page: number, points: [number, number][], color: Rgb, width: number): Promise<DocInfo>;
  text(id: number, page: number, x: number, y: number, text: string, size: number, color: Rgb): Promise<DocInfo>;
  undo(id: number): Promise<DocInfo>;
  redo(id: number): Promise<DocInfo>;
  listFields(id: number): Promise<FormField[]>;
  setFieldText(id: number, page: number, idx: number, value: string): Promise<void>;
  setFieldChecked(id: number, page: number, idx: number, checked: boolean): Promise<void>;
  reorder(id: number, order: number[]): Promise<DocInfo>;
  pickOpen(multiple: boolean): Promise<string[]>;
  pickSave(defaultName: string): Promise<string | null>;
  open(path: string, password?: string): Promise<DocInfo>;
  close(id: number): Promise<void>;
  render(id: number, page: number, scale: number): Promise<Blob>;
  search(id: number, query: string, matchCase: boolean): Promise<Hit[]>;
  rotate(id: number, page: number, degrees: number): Promise<DocInfo>;
  deletePages(id: number, pages: number[]): Promise<DocInfo>;
  redact(id: number, rects: PageRect[]): Promise<DocInfo>;
  merge(id: number, path: string, password?: string): Promise<DocInfo>;
  stamp(id: number, page: number, png: Uint8Array, rect: Rect): Promise<DocInfo>;
  save(id: number, path: string): Promise<void>;
  onDrop(cb: (paths: string[]) => void, hover: (over: boolean) => void): void;
}

async function tauriApi(): Promise<Api> {
  const { invoke } = await import("@tauri-apps/api/core");
  const dialog = await import("@tauri-apps/plugin-dialog");
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  const filters = [{ name: "PDF", extensions: ["pdf"] }];
  const kindFilters = {
    pdf: filters,
    image: [{ name: "Images", extensions: ["png", "jpg", "jpeg"] }],
    text: [{ name: "Text", extensions: ["txt", "md", "log", "csv", "text"] }],
  };
  return {
    async pickOpen(multiple) {
      const r = await dialog.open({ multiple, filters });
      return r == null ? [] : Array.isArray(r) ? r : [r];
    },
    async pickFiles(kind, multiple) {
      const r = await dialog.open({ multiple, filters: kindFilters[kind] });
      return r == null ? [] : Array.isArray(r) ? r : [r];
    },
    createBlank: (size, count) => invoke("create_blank", { size, count }),
    createFromImages: (paths, size) => invoke("create_from_images", { paths, size }),
    createFromText: (path, size, fontSize) => invoke("create_from_text", { path, size, fontSize }),
    pickSave: (defaultPath) => dialog.save({ defaultPath, filters }),
    open: (path, password) => invoke("open_pdf", { path, password }),
    close: (id) => invoke("close_pdf", { id }),
    async render(id, page, scale) {
      const buf = await invoke<ArrayBuffer>("render_page", { id, page, scale });
      return new Blob([buf], { type: "image/png" });
    },
    search: (id, query, matchCase) => invoke("search", { id, query, case: matchCase }),
    rotate: (id, page, degrees) => invoke("rotate_page", { id, page, degrees }),
    deletePages: (id, pages) => invoke("delete_pages", { id, pages }),
    redact: (id, rects) => invoke("redact", { id, rects }),
    merge: (id, path, password) => invoke("merge_pdf", { id, path, password }),
    stamp: (id, page, png, rect) => invoke("stamp_signature", { id, page, png: Array.from(png), rect }),
    save: (id, path) => invoke("save_pdf", { id, path }),
    markup: (id, page, kind, rect, color) => invoke("add_markup", { id, page, kind, rect, color }),
    note: (id, page, x, y, text, color) => invoke("add_note", { id, page, x, y, text, color }),
    ink: (id, page, points, color, width) => invoke("add_ink", { id, page, points, color, width }),
    text: (id, page, x, y, text, size, color) => invoke("add_text", { id, page, x, y, text, size, color }),
    undo: (id) => invoke("undo", { id }),
    redo: (id) => invoke("redo", { id }),
    listFields: (id) => invoke("list_fields", { id }),
    setFieldText: (id, page, idx, value) => invoke("set_field_text", { id, page, idx, value }),
    setFieldChecked: (id, page, idx, checked) => invoke("set_field_checked", { id, page, idx, checked }),
    reorder: (id, order) => invoke("reorder_pages", { id, order }),
    onDrop(cb, hover) {
      getCurrentWebview().onDragDropEvent((e) => {
        const t = e.payload.type;
        if (t === "enter" || t === "over") hover(true);
        else if (t === "leave") hover(false);
        else if (t === "drop") {
          hover(false);
          const paths = e.payload.paths.filter((p) => p.toLowerCase().endsWith(".pdf"));
          if (paths.length) cb(paths);
        }
      });
    },
  };
}

export async function getApi(): Promise<Api> {
  if ("__TAURI_INTERNALS__" in window) return tauriApi();
  if (import.meta.env.DEV) return (await import("./mock")).mockApi();
  throw new Error("PDFer must run inside the desktop app.");
}
