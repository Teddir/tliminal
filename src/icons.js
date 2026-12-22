// Minimal rounded-stroke geometric icons matched to the Banana Grotesk system.

const svg = (paths, size = 20) =>
  `<svg class="ico" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;

export const icons = {
  logo: `<svg class="brand-mark" width="28" height="28" viewBox="0 0 64 64" fill="none" aria-hidden="true">
    <rect width="64" height="64" rx="18" fill="#000000"/>
    <circle cx="25" cy="27" r="11.5" stroke="#c2f4ff" stroke-width="4.4"/>
    <circle cx="39" cy="27" r="11.5" stroke="#c6c0ff" stroke-width="4.4"/>
    <circle cx="32" cy="39" r="9.5" stroke="#b1ffc2" stroke-width="4"/>
    <circle cx="32" cy="30.5" r="3" fill="#ffffff"/>
  </svg>`,
  trackpad: svg(
    `<rect x="3" y="4" width="18" height="16" rx="4"/><line x1="3" y1="15" x2="21" y2="15"/><line x1="12" y1="15" x2="12" y2="20"/>`
  ),
  dock: svg(
    `<rect x="3" y="3" width="7" height="7" rx="2"/><rect x="14" y="3" width="7" height="7" rx="2"/><rect x="3" y="14" width="7" height="7" rx="2"/><rect x="14" y="14" width="7" height="7" rx="2"/>`
  ),
  media: svg(
    `<circle cx="9" cy="18" r="3"/><circle cx="19" cy="16" r="3"/><path d="M12 18V6l10-2v12"/>`
  ),
  settings: svg(
    `<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M4.93 4.93l2.12 2.12M16.95 16.95l2.12 2.12M2 12h3M19 12h3M4.93 19.07l2.12-2.12M16.95 7.05l2.12-2.12"/>`
  ),
  overview: svg(
    `<rect x="3" y="3" width="8" height="10" rx="2.5"/><rect x="13" y="3" width="8" height="6" rx="2.5"/><rect x="13" y="11" width="8" height="10" rx="2.5"/><rect x="3" y="15" width="8" height="6" rx="2.5"/>`
  ),
  keyboard: svg(
    `<rect x="2" y="5" width="20" height="14" rx="3"/><path d="M6 9h.01M10 9h.01M14 9h.01M18 9h.01M6 12.5h.01M10 12.5h.01M14 12.5h.01M18 12.5h.01M8 16h8"/>`
  ),
  play: svg(`<polygon points="6,4 20,12 6,20" fill="currentColor" stroke="none"/>`, 22),
  pause: svg(
    `<rect x="6" y="4" width="4.5" height="16" rx="1.5" fill="currentColor" stroke="none"/><rect x="13.5" y="4" width="4.5" height="16" rx="1.5" fill="currentColor" stroke="none"/>`,
    22
  ),
  prev: svg(
    `<polygon points="19,5 9,12 19,19" fill="currentColor" stroke="none"/><rect x="5" y="5" width="2.5" height="14" rx="1" fill="currentColor" stroke="none"/>`,
    20
  ),
  next: svg(
    `<polygon points="5,5 15,12 5,19" fill="currentColor" stroke="none"/><rect x="16.5" y="5" width="2.5" height="14" rx="1" fill="currentColor" stroke="none"/>`,
    20
  ),
  vol: svg(
    `<polygon points="11,5 6,9 2,9 2,15 6,15 11,19"/><path d="M15.5 8.5a5 5 0 0 1 0 7M19 5a10 10 0 0 1 0 14"/>`
  ),
  volMute: svg(
    `<polygon points="11,5 6,9 2,9 2,15 6,15 11,19"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/>`
  ),
  wake: svg(
    `<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/>`
  ),
  moon: svg(
    `<path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/>`
  ),
  lock: svg(
    `<rect x="4" y="11" width="16" height="10" rx="3"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>`
  ),
  refresh: svg(
    `<path d="M21 12a9 9 0 1 1-2.64-6.36"/><polyline points="21 3 21 9 15 9"/>`,
    18
  ),
  copy: svg(
    `<rect x="9" y="9" width="11" height="11" rx="2.5"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>`,
    18
  ),
  wifi: svg(
    `<path d="M5 12.55a11 11 0 0 1 14.08 0"/><path d="M8.53 16.11a6 6 0 0 1 6.95 0"/><circle cx="12" cy="20" r="1" fill="currentColor" stroke="none"/>`,
    18
  ),
  power: svg(
    `<path d="M12 2v10"/><path d="M18.36 6.64a9 9 0 1 1-12.73 0"/>`,
    18
  ),
  shield: svg(
    `<path d="M12 3l8 3v6c0 5-3.5 8.5-8 9-4.5-.5-8-4-8-9V6l8-3z"/><path d="M9 12l2 2 4-4"/>`,
    18
  ),
  rotate: svg(
    `<rect x="4" y="7" width="16" height="10" rx="2.5"/><path d="M19 3l2 2-2 2M5 21l-2-2 2-2"/>`,
    18
  ),
  disconnect: svg(
    `<path d="M18 6L6 18M6 6l12 12"/>`,
    18
  ),
  chevronRight: svg(`<polyline points="9 18 15 12 9 6"/>`, 18),
  plus: svg(`<line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/>`, 18),
  qr: svg(
    `<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><path d="M14 14h3v3h-3zM18 18h3v3h-3zM18 14h3M14 18v3"/>`,
    18
  ),
  search: svg(
    `<circle cx="11" cy="11" r="7"/><line x1="20" y1="20" x2="16.2" y2="16.2"/>`,
    18
  ),
  terminal: svg(
    `<polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/>`,
    18
  ),
  sun: svg(
    `<circle cx="12" cy="12" r="4"/><path d="M12 2v3M12 19v3M4.22 4.22l2.12 2.12M17.66 17.66l2.12 2.12M2 12h3M19 12h3M4.22 19.78l2.12-2.12M17.66 6.34l2.12-2.12"/>`,
    18
  ),
};
