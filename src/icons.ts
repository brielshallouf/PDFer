const p = (d: string) =>
  `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
export const icons: Record<string, string> = {
  open: p('<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>'),
  sun: p('<circle cx="12" cy="12" r="4"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6l1.4 1.4M17 17l1.4 1.4M5.6 18.4 7 17M17 7l1.4-1.4"/>'),
  select: p('<path d="m5 4 14 7-6 2-2 6z"/>'),
  search: p('<circle cx="11" cy="11" r="6"/><path d="m20 20-4.2-4.2"/>'),
  redact: p('<rect x="4" y="9" width="16" height="6" rx="1" fill="currentColor"/><path d="M4 5h10M4 19h14"/>'),
  sign: p('<path d="M3 17c3-6 5-9 6-9s-1 8 1 8 3-5 4-5 .5 3 2 3 2-1 5-2"/><path d="M3 21h18"/>'),
  rotate: p('<path d="M20 11a8 8 0 1 0-2.3 6"/><path d="M20 4v7h-7"/>'),
  trash: p('<path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3"/>'),
  merge: p('<path d="M6 4v6a4 4 0 0 0 4 4h4a4 4 0 0 1 4 4v2"/><path d="M18 4v6M15 17l3 3 3-3" transform="translate(-3 0)"/>'),
  save: p('<path d="M5 4h11l3 3v13H5z"/><path d="M8 4v5h7V4M8 20v-6h8v6"/>'),
  up: p('<path d="m6 14 6-6 6 6"/>'),
  down: p('<path d="m6 10 6 6 6-6"/>'),
  close: p('<path d="M6 6l12 12M18 6 6 18"/>'),
  plus: p('<path d="M12 5v14M5 12h14"/>'),
  minus: p('<path d="M5 12h14"/>'),
  fit: p('<path d="M4 9V5h4M20 9V5h-4M4 15v4h4M20 15v4h-4"/>'),
  doc: p('<path d="M7 3h7l5 5v13H7z"/><path d="M14 3v5h5"/>'),
};
