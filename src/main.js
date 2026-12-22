import { icons } from "./icons.js";
import { attachTrackpadSurface } from "./trackpad.js";

const tauri = window.__TAURI__;
const IS_TAURI = Boolean(tauri?.core?.invoke);
const invoke = IS_TAURI ? tauri.core.invoke : null;
const listen = IS_TAURI ? tauri.event?.listen : null;

// =====================================================================
// Helpers
// =====================================================================

function esc(value) {
  return String(value ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function fmtPin(pin) {
  const s = String(pin || "").replace(/\s+/g, "");
  return s.length === 6 ? `${s.slice(0, 3)} ${s.slice(3)}` : s;
}

function fmtTime(ms) {
  if (!ms) return "";
  try {
    return new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  } catch {
    return "";
  }
}

let toastTimer = null;
function showToast(msg) {
  const el = document.getElementById("toast");
  if (!el) return;
  el.textContent = msg;
  el.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove("show"), 2200);
}

function haptic(ms = 8) {
  if (!state.client?.preferences?.haptics) return;
  const bridge = getAndroidBridge();
  if (bridge?.vibrate) {
    try {
      bridge.vibrate(ms);
      return;
    } catch {}
  }
  try {
    navigator.vibrate?.(ms);
  } catch {}
}

// =====================================================================
// Preview mock (ONLY used when opened in a regular browser outside Tauri)
// =====================================================================

const DEMO_DOCK = [
  { name: "Finder", bundle_id: "com.apple.finder", running: true, monogram: "F", accent: "#c2f4ff" },
  { name: "Safari", bundle_id: "com.apple.Safari", running: true, monogram: "S", accent: "#c2f4ff" },
  { name: "Mail", bundle_id: "com.apple.mail", running: false, monogram: "@", accent: "#c2f4ff" },
  { name: "Messages", bundle_id: "com.apple.MobileSMS", running: true, monogram: "M", accent: "#b1ffc2" },
  { name: "Notes", bundle_id: "com.apple.Notes", running: false, monogram: "N", accent: "#ffffff" },
  { name: "Music", bundle_id: "com.apple.Music", running: true, monogram: "♪", accent: "#c6c0ff" },
  { name: "Terminal", bundle_id: "com.apple.Terminal", running: true, monogram: ">_", accent: "#000000" },
  { name: "VS Code", bundle_id: "com.microsoft.VSCode", running: true, monogram: "<>", accent: "#c2f4ff" },
  { name: "Slack", bundle_id: "com.tinyspeck.slackmacgap", running: false, monogram: "#", accent: "#c6c0ff" },
  { name: "Linear", bundle_id: "com.linear", running: false, monogram: "L", accent: "#c6c0ff" },
  { name: "Figma", bundle_id: "com.figma.Desktop", running: true, monogram: "F", accent: "#ffffff" },
  { name: "Discord", bundle_id: "com.hnc.Discord", running: false, monogram: "D", accent: "#c6c0ff" },
];

const DEMO_QR = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 21 21" shape-rendering="geometricPrecision"><rect width="21" height="21" rx="2" fill="#fff"/><g fill="#000"><rect x="2" y="2" width="5" height="5" rx="1"/><rect x="3" y="3" width="3" height="3" rx=".5" fill="#fff"/><rect x="3.8" y="3.8" width="1.4" height="1.4" rx=".3"/><rect x="14" y="2" width="5" height="5" rx="1"/><rect x="15" y="3" width="3" height="3" rx=".5" fill="#fff"/><rect x="15.8" y="3.8" width="1.4" height="1.4" rx=".3"/><rect x="2" y="14" width="5" height="5" rx="1"/><rect x="3" y="15" width="3" height="3" rx=".5" fill="#fff"/><rect x="3.8" y="15.8" width="1.4" height="1.4" rx=".3"/><rect x="9" y="3" width="1" height="1" rx=".25"/><rect x="11" y="3" width="1" height="1" rx=".25"/><rect x="9" y="5" width="2" height="1" rx=".25"/><rect x="8" y="8" width="1" height="2" rx=".25"/><rect x="10" y="9" width="2" height="2" rx=".4"/><rect x="13" y="8" width="2" height="1" rx=".25"/><rect x="16" y="9" width="2" height="1" rx=".25"/><rect x="3" y="9" width="2" height="1" rx=".25"/><rect x="6" y="10" width="1" height="2" rx=".25"/><rect x="9" y="13" width="1" height="2" rx=".25"/><rect x="11" y="12" width="2" height="1" rx=".25"/><rect x="14" y="12" width="2" height="2" rx=".4"/><rect x="17" y="13" width="1" height="2" rx=".25"/><rect x="10" y="16" width="2" height="2" rx=".4"/><rect x="14" y="16" width="1" height="2" rx=".25"/><rect x="16" y="17" width="2" height="1" rx=".25"/></g></svg>`;

// =====================================================================
// App State
// =====================================================================

const params = new URLSearchParams(window.location.search);
const previewMode = params.get("preview"); // "mobile" | "desktop" | "tablet" | null
const previewState = params.get("state"); // "discover" | "connected" | null

const state = {
  platform: "macos",
  mode: "desktop", // "desktop" | "mobile"
  desktopTab: "overview", // "overview" | "dock" | "media" | "settings"
  mobileTab: "trackpad", // "trackpad" | "dock" | "media" | "settings"
  keyboardOpen: false,
  passwordMode: false,
  modifiers: new Set(),
  dragLock: false,
  landscape: false,
  scanning: false,
  manualModalOpen: false,
  discovered: [],
  server: null,
  desktopDock: [],
  desktopMedia: { volume: 62, muted: false, playing: true, title: "Focus Mix", artist: "tliminal Radio", source_app: "Music" },
  client: {
    status: "disconnected",
    device_id: "demo-phone",
    device_name: "Pixel Phone",
    connected_host: null,
    rtt_ms: 2,
    accessibility_granted: true,
    status_message: null,
    error: null,
    dock_apps: [],
    media: { volume: 62, muted: false, playing: false, title: null, artist: null, source_app: null },
    saved_hosts: [],
    preferences: {
      pointer_speed: 1.35,
      pointer_accel: true,
      scroll_speed: 1.25,
      natural_scroll: true,
      tap_to_click: true,
      two_finger_right_click: true,
      drag_lock: false,
      haptics: true,
      landscape_trackpad: false,
      keep_screen_awake: true,
      theme: "dark",
    },
  },
};

let activeTrackpad = null;
let volDebounce = null;
let wakeLock = null;

function applyTheme(theme) {
  document.documentElement.dataset.theme = theme === "light" ? "light" : "dark";
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) meta.setAttribute("content", theme === "light" ? "#ececf0" : "#28292e");
}

let lastWakeLockApplied = null;
let lastLandscapeApplied = null;
let lastClientStatus = "disconnected";
let lastRenderedViewKey = "";
let lastScrollTabKey = "";
let lastRenderedDockSig = "";
let isDraggingVol = false;
let lastLocalMediaWriteMs = 0;
let lastIsTablet = window.innerWidth >= 720 || previewMode === "tablet";

function formatRttText(rtt) {
  return rtt !== null && rtt !== undefined ? `${rtt}ms` : "open";
}

function formatMediaSub(m) {
  if (!m) return "Controls Music, Spotify, or browser";
  if (m.artist) return m.source_app ? `${m.source_app} · ${m.artist}` : m.artist;
  if (m.source_app) return `${m.source_app} · ${m.playing ? "Playing" : "Paused"}`;
  return "Controls Music, Spotify, or browser";
}

function setLandscapeMode(active, { switchToTrackpad = false } = {}) {
  const next = Boolean(active);
  state.landscape = next;
  if (next && switchToTrackpad) {
    state.mobileTab = "trackpad";
    state.keyboardOpen = false;
  }
  if (lastLandscapeApplied !== next) {
    lastLandscapeApplied = next;
    try {
      getAndroidBridge()?.setLandscape?.(next);
    } catch {}
  }
}

async function syncWakeLock() {
  const wantAwake = Boolean(
    state.client?.preferences?.keep_screen_awake && state.client.status === "connected"
  );
  if (lastWakeLockApplied !== wantAwake) {
    lastWakeLockApplied = wantAwake;
    try {
      getAndroidBridge()?.setKeepScreenOn?.(wantAwake);
    } catch {}
  }
  try {
    if (wantAwake && "wakeLock" in navigator) {
      if (!wakeLock) wakeLock = await navigator.wakeLock.request("screen");
    } else if (wakeLock) {
      await wakeLock.release();
      wakeLock = null;
    }
  } catch {}
}

function computeViewKey() {
  const isTablet = window.innerWidth >= 720 || previewMode === "tablet";
  return JSON.stringify({
    m: state.mode,
    s: state.client.status,
    h: state.client.connected_host?.host_id || null,
    mt: state.mobileTab,
    dt: state.desktopTab,
    l: state.landscape,
    t: isTablet,
    k: state.keyboardOpen,
    pm: state.passwordMode,
    mm: state.manualModalOpen,
    e: state.client.error || null,
    sm: state.client.status_message || null,
    sc: state.scanning,
  });
}

function computeScrollTabKey() {
  return `${state.mode}:${state.client.status}:${state.mobileTab}:${state.desktopTab}`;
}

function computeDockSig(apps) {
  return JSON.stringify(
    (apps || []).map((a) => [a.name, a.bundle_id || "", a.running ? 1 : 0, a.monogram || "", a.accent || ""])
  );
}

function patchDragLockDom(active) {
  state.dragLock = active;
  const surface = document.getElementById("trackpad-surface");
  if (surface) surface.classList.toggle("dragging", active);
  const badge = document.getElementById("tp-corner-badge");
  if (badge) badge.textContent = `120 Hz · ${active ? "Drag lock" : "Relative"}`;
  const holdBtn = document.getElementById("tp-hold-btn");
  if (holdBtn) holdBtn.classList.toggle("active", active);
}

function patchMediaDom() {
  const m = state.client.media || { volume: 0, muted: false, playing: false };
  const recentLocalWrite = Date.now() - lastLocalMediaWriteMs < 650;

  if (!isDraggingVol && !recentLocalWrite) {
    const lbl = document.getElementById("mob-vol-label");
    if (lbl) lbl.textContent = m.muted ? "Muted" : `${m.volume}%`;
    const slider = document.getElementById("mob-vol-slider");
    if (slider && Number(slider.value) !== Number(m.volume)) {
      slider.value = String(m.volume);
    }
    const muteBtn = document.getElementById("mob-mute-btn");
    if (muteBtn) muteBtn.innerHTML = m.muted ? icons.volMute : icons.vol;
  }

  const titleEl = document.getElementById("np-title");
  if (titleEl) titleEl.textContent = m.title || "No media active";
  const subEl = document.getElementById("np-sub");
  if (subEl) subEl.textContent = formatMediaSub(m);
  if (!recentLocalWrite) {
    const playBtn = document.getElementById("np-play-btn");
    if (playBtn) playBtn.innerHTML = m.playing ? icons.pause : icons.play;
  }
}

function patchConnectedDom() {
  const c = state.client;
  const rttTextEl = document.getElementById("conn-rtt-text");
  if (rttTextEl) rttTextEl.textContent = formatRttText(c.rtt_ms);

  const a11yBanner = document.getElementById("a11y-phone-banner");
  if (a11yBanner) {
    a11yBanner.classList.toggle("hidden", c.accessibility_granted !== false);
  }

  if (state.mobileTab === "media") {
    patchMediaDom();
  }

  const dockContainer = document.getElementById("dock-grid-container");
  if (dockContainer) {
    const apps = c.dock_apps.length > 0 ? c.dock_apps : !IS_TAURI ? DEMO_DOCK : [];
    const nextDockSig = computeDockSig(apps);
    if (nextDockSig !== lastRenderedDockSig) {
      lastRenderedDockSig = nextDockSig;
      dockContainer.innerHTML = renderDockTilesMarkup(apps);
    }
  }
}

// =====================================================================
// Data Loaders
// =====================================================================

async function refreshServer() {
  if (!IS_TAURI) return;
  try {
    state.server = await invoke("server_snapshot");
    applyTheme(state.server.theme);
    render();
  } catch (err) {
    console.error(err);
  }
}

async function refreshDesktopPreviews() {
  if (!IS_TAURI) {
    state.desktopDock = DEMO_DOCK;
    return;
  }
  try {
    const [dock, media] = await Promise.all([
      invoke("server_dock_preview"),
      invoke("server_media_preview"),
    ]);
    state.desktopDock = dock;
    state.desktopMedia = media;
    render();
  } catch {}
}

function getAndroidBridge() {
  return window.TliminalAndroid || null;
}

function getAndroidNetDiag() {
  const bridge = getAndroidBridge();
  if (!bridge?.getNetworkDiag) return null;
  try {
    return JSON.parse(bridge.getNetworkDiag());
  } catch {
    return null;
  }
}

function fmtLogTime(ms) {
  if (!ms) return "--:--:--";
  try {
    return new Date(ms).toLocaleTimeString([], { hour12: false, hour: "2-digit", minute: "2-digit", second: "2-digit" });
  } catch {
    return "--:--:--";
  }
}

function fmtDiagText(logs) {
  return (logs || [])
    .map((l) => `${fmtLogTime(l.ts_ms)} [${l.level.toUpperCase()}] [${l.kind.toUpperCase()}]${l.src ? ` ${l.src}` : ""} ${l.message}`)
    .join("\n");
}

function getAndroidLanInfo() {
  const bridge = getAndroidBridge();
  if (!bridge?.getLanInfo) return { ips: [], broadcasts: [] };
  try {
    const parsed = JSON.parse(bridge.getLanInfo());
    return {
      ips: Array.isArray(parsed.ips) ? parsed.ips : [],
      broadcasts: Array.isArray(parsed.broadcasts) ? parsed.broadcasts : [],
    };
  } catch {
    return { ips: [], broadcasts: [] };
  }
}

let isPointerDown = false;
let pendingRender = false;
let lastRenderedClientSignature = "";

function requestRender(force = false) {
  if (!force && (isPointerDown || state.manualModalOpen)) {
    pendingRender = true;
    return;
  }
  pendingRender = false;
  render();
}

document.addEventListener("pointerdown", () => {
  isPointerDown = true;
}, { passive: true });

function endPointer() {
  isPointerDown = false;
  if (pendingRender && !state.manualModalOpen) {
    setTimeout(() => {
      if (!isPointerDown && !state.manualModalOpen && pendingRender) {
        pendingRender = false;
        render();
      }
    }, 30);
  }
}
document.addEventListener("pointerup", endPointer, { passive: true });
document.addEventListener("pointercancel", endPointer, { passive: true });

async function refreshClient(force = false) {
  if (!IS_TAURI) return;
  try {
    const next = await invoke("client_snapshot");
    const prevStatus = lastClientStatus;
    state.client = next;
    lastClientStatus = next.status;

    applyTheme(state.client.preferences.theme);
    const bridge = getAndroidBridge();
    if (state.client.status === "connected" && bridge?.stopNsdDiscovery) {
      bridge.stopNsdDiscovery();
    }

    // Only sync landscape orientation on connection state transitions so
    // temporary exits / tab switches aren't overridden every 2s ping tick.
    if (prevStatus !== "connected" && next.status === "connected") {
      if (next.preferences.landscape_trackpad) {
        setLandscapeMode(true, { switchToTrackpad: true });
      }
    } else if (prevStatus === "connected" && next.status !== "connected") {
      setLandscapeMode(false);
    }

    syncWakeLock();

    const nextViewKey = computeViewKey();
    if (!force && state.mode === "mobile" && next.status === "connected" && nextViewKey === lastRenderedViewKey) {
      patchConnectedDom();
      return;
    }

    // For non-connected discovery view, ignore ping RTT and media noise.
    const sig = JSON.stringify({
      s: next.status,
      h: next.connected_host?.host_id,
      e: next.error,
      m: next.status_message,
      sh: next.saved_hosts?.length,
      th: next.preferences?.theme,
      lg: next.logs?.length,
      a11y: next.accessibility_granted,
    });
    if (force || prevStatus !== next.status || sig !== lastRenderedClientSignature) {
      lastRenderedClientSignature = sig;
      const urgent = prevStatus !== next.status || next.status === "awaiting_approval" || next.status === "error";
      requestRender(force || urgent);
    }
  } catch (err) {
    console.error(err);
  }
}

function mergeDiscoveredHost(host) {
  if (!host || !host.ip || host.ip.startsWith("127.") || host.ip.startsWith("169.254.")) return;
  const savedIds = new Set((state.client.saved_hosts || []).map((h) => h.host_id));
  const normalized = { ...host, is_saved: savedIds.has(host.host_id) };
  const idx = state.discovered.findIndex(
    (h) => h.host_id === normalized.host_id || (h.ip === normalized.ip && h.ws_port === normalized.ws_port)
  );
  if (idx >= 0) {
    state.discovered[idx] = { ...state.discovered[idx], ...normalized };
  } else {
    state.discovered.push(normalized);
  }
  state.discovered.sort((a, b) => Number(b.is_saved) - Number(a.is_saved) || a.host_name.localeCompare(b.host_name));
  if (state.mode === "mobile" && state.client.status !== "connected") {
    requestRender();
  }
}

async function handleIncomingPairUri(raw) {
  if (!raw || typeof raw !== "string") return;
  const trimmed = raw.trim();
  if (!trimmed) return;
  state.manualModalOpen = false;
  showToast("Opening pairing link…");
  if (IS_TAURI) {
    try {
      const lan = getAndroidLanInfo();
      await invoke("client_connect_uri", {
        raw: trimmed,
        pinOverride: null,
        clientLanIps: lan.ips.length ? lan.ips : null,
      });
      await refreshClient(true);
    } catch (err) {
      showToast(`Pair failed: ${err}`);
      await refreshClient(true);
    }
  }
}

window.__TLIMINAL_ON_DEEP_LINK__ = (uri) => handleIncomingPairUri(uri);
window.__TLIMINAL_ON_QR_RESULT__ = (text) => handleIncomingPairUri(text);
window.__TLIMINAL_ON_QR_ERROR__ = (msg) => showToast(`Scanner error: ${msg}`);
window.__TLIMINAL_ON_HOST_FOUND__ = (jsonStr) => {
  try {
    mergeDiscoveredHost(typeof jsonStr === "string" ? JSON.parse(jsonStr) : jsonStr);
  } catch {}
};
window.__TLIMINAL_ON_NETWORK_CHANGED__ = () => {
  if (state.mode === "mobile" && state.client.status !== "connected") {
    requestRender();
    if (!state.scanning && !state.manualModalOpen) {
      discoverMacs();
    }
  }
};
window.__TLIMINAL_ON_LOCAL_NET_PERM__ = (granted) => {
  if (granted) {
    showToast("Local Network allowed — scanning…");
    requestRender(true);
    discoverMacs();
  } else {
    showToast("Local Network permission denied — tap Allow Access");
    requestRender(true);
  }
};

async function discoverMacs() {
  if (state.scanning) return;
  state.scanning = true;
  render();
  if (!IS_TAURI) {
    setTimeout(() => {
      state.discovered = [
        {
          host_id: "mac-1",
          host_name: "MacBook Pro",
          ip: "192.168.1.42",
          ws_port: 47821,
          mac_address: "a4:83:e7:2c:9b:10",
          broadcast_ip: "192.168.1.255",
          require_pin: false,
          source: "bonjour",
          is_saved: true,
        },
        {
          host_id: "mac-2",
          host_name: "Studio Mac mini",
          ip: "192.168.1.88",
          ws_port: 47821,
          mac_address: "f0:18:98:41:22:09",
          broadcast_ip: "192.168.1.255",
          require_pin: true,
          source: "lan",
          is_saved: false,
        },
      ];
      state.scanning = false;
      render();
    }, 550);
    return;
  }
  try {
    const bridge = getAndroidBridge();
    if (bridge?.startNsdDiscovery) {
      bridge.startNsdDiscovery();
    }
    const lan = getAndroidLanInfo();
    const rustHosts = await invoke("client_discover", {
      timeoutMs: 1800,
      extraBroadcasts: lan.broadcasts.length ? lan.broadcasts : null,
      lanIps: lan.ips.length ? lan.ips : null,
    });
    for (const h of rustHosts) mergeDiscoveredHost(h);
  } catch (err) {
    showToast(`Discovery failed: ${err}`);
  } finally {
    state.scanning = false;
    requestRender();
  }
}

// =====================================================================
// Desktop View (macOS Host Companion)
// =====================================================================

function renderDesktop() {
  const srv = state.server;
  if (!srv) return `<div class="desktop-shell"><div class="empty-state">Starting tliminal…</div></div>`;

  const clientCount = srv.clients.length;
  const statusPill = !srv.running
    ? `<span class="status-pill"><span class="status-dot"></span>Paused</span>`
    : clientCount > 0
      ? `<span class="status-pill live"><span class="status-dot pulse"></span>${clientCount} connected</span>`
      : `<span class="status-pill cyan"><span class="status-dot pulse"></span>Listening · :${srv.ws_port}</span>`;

  const pendingBanner = (srv.pending_pairs || [])
    .map(
      (req) => `
      <div class="pair-banner">
        <div class="pair-banner-info">
          <div class="eyebrow dark">Pairing Request</div>
          <div class="pair-banner-title">${esc(req.device_name)} wants to control this Mac</div>
          <div class="pair-banner-sub">${esc(req.platform)} · ${esc(req.remote_addr)}</div>
        </div>
        <div class="row">
          <button class="btn btn-ghost-dark btn-sm" data-action="pair-reject" data-id="${esc(req.request_id)}">Decline</button>
          <button class="btn btn-black btn-sm" data-action="pair-approve" data-id="${esc(req.request_id)}">Approve</button>
        </div>
      </div>`
    )
    .join("");

  let bodyHtml = "";
  if (state.desktopTab === "overview") {
    bodyHtml = `
      ${pendingBanner}
      <div class="bento-grid">
        <div class="stack">
          <div class="tray hero-pair-tray">
            <div class="qr-frame">${srv.qr_svg || DEMO_QR}</div>
            <div>
              <div class="eyebrow dark">Pair in seconds · LAN only</div>
              <h1 class="hero-title">${esc(srv.host_name)}</h1>
              <div class="meta-chips">
                <span class="chip">${esc(srv.network.ip)}:${srv.ws_port}</span>
                <span class="chip mint">Bonjour mDNS</span>
                ${srv.require_pin ? `<span class="chip lavender">PIN required</span>` : `<span class="chip cyan">Tap to pair</span>`}
              </div>
              <div class="pin-display tabular" aria-label="Pairing PIN">${esc(fmtPin(srv.pairing_pin))}</div>
              <div class="row wrap">
                <button class="btn btn-black btn-sm" data-action="copy-uri">${icons.copy}Copy Link</button>
                <button class="btn btn-ghost-dark btn-sm" data-action="rotate-pin">${icons.refresh}New PIN</button>
              </div>
              <div style="font-size:11px;font-weight:600;color:rgba(0,0,0,0.52);margin-top:8px;">
                Scan with phone camera or the tliminal Android app.
              </div>
            </div>
          </div>

          <div class="card card-black">
            <div class="row-between" style="margin-bottom:12px;">
              <div>
                <div class="eyebrow">Phones &amp; Tablets</div>
                <div style="font-size:18px;font-weight:800;letter-spacing:-0.025em;">Active &amp; paired devices</div>
              </div>
              <span class="chip dark tabular">${srv.paired_devices.length} saved</span>
            </div>
            <div class="stack" style="gap:8px;">
              ${
                srv.clients.length === 0 && srv.paired_devices.length === 0
                  ? `<div class="empty-state">Open tliminal on your Android phone on the same Wi-Fi — it will discover this Mac automatically.</div>`
                  : srv.paired_devices
                      .map((dev) => {
                        const online = srv.clients.find((c) => c.device_id === dev.device_id);
                        return `
                          <div class="device-item">
                            <div class="row">
                              <div class="device-avatar" style="background:${online ? "#b1ffc2" : "#c6c0ff"};">${esc(dev.device_name.charAt(0).toUpperCase())}</div>
                              <div>
                                <div class="device-name">${esc(dev.device_name)}</div>
                                <div class="device-sub">${online ? `Connected · ${esc(online.remote_addr)}` : `Paired · ${esc(dev.platform)}`}</div>
                              </div>
                            </div>
                            <div class="row">
                              ${online ? `<button class="btn btn-ghost btn-sm" data-action="disconnect-client" data-id="${esc(dev.device_id)}">Disconnect</button>` : ""}
                              <button class="btn btn-danger btn-sm" data-action="revoke-device" data-id="${esc(dev.device_id)}">Revoke</button>
                            </div>
                          </div>`;
                      })
                      .join("")
              }
            </div>
          </div>
        </div>

        <div class="stack">
          <div class="card ${srv.accessibility_granted ? "card-mint" : "card-lavender"}">
            <div class="row-between">
              <div>
                <div class="eyebrow dark">macOS Permission</div>
                <div style="font-size:20px;font-weight:800;letter-spacing:-0.03em;margin-top:2px;">
                  ${srv.accessibility_granted ? "Pointer & keys ready" : "Accessibility needed"}
                </div>
                <div style="font-size:13px;font-weight:600;color:rgba(0,0,0,0.65);margin-top:4px;">
                  ${srv.accessibility_granted ? "Trackpad, scrolling, keyboard, and spaces are active." : "Grant access so your phone can move the cursor and type."}
                </div>
              </div>
              <div style="width:42px;height:42px;border-radius:14px;background:#000;color:${srv.accessibility_granted ? "#b1ffc2" : "#c6c0ff"};display:flex;align-items:center;justify-content:center;flex-shrink:0;">
                ${icons.shield}
              </div>
            </div>
            ${
              !srv.accessibility_granted
                ? `<div class="row" style="margin-top:14px;">
                    <button class="btn btn-black btn-sm" data-action="open-a11y">Open Settings</button>
                    <button class="btn btn-ghost-dark btn-sm" data-action="refresh-server">${icons.refresh}Recheck</button>
                  </div>`
                : `<div class="stat-row">
                    <div class="stat-squircle" style="background:rgba(0,0,0,0.08);">
                      <div class="stat-num tabular">120 Hz</div>
                      <div class="stat-lbl">Binary frames</div>
                    </div>
                    <div class="stat-squircle" style="background:rgba(0,0,0,0.08);">
                      <div class="stat-num tabular">:${srv.ws_port}</div>
                      <div class="stat-lbl">WebSocket</div>
                    </div>
                    <div class="stat-squircle" style="background:rgba(0,0,0,0.08);">
                      <div class="stat-num tabular">${clientCount}</div>
                      <div class="stat-lbl">Online now</div>
                    </div>
                  </div>`
            }
          </div>

          <div class="card">
            <div class="row-between" style="margin-bottom:10px;">
              <div>
                <div class="eyebrow">Wake-on-LAN</div>
                <div style="font-size:16px;font-weight:800;">Shared with your phone</div>
              </div>
              <button class="btn btn-ghost btn-sm" data-action="wake-self">${icons.wake}Wake Display</button>
            </div>
            <div class="row wrap" style="gap:6px;">
              <span class="chip dark tabular">MAC ${esc(srv.network.mac_address || "unavailable")}</span>
              <span class="chip dark tabular">Bcast ${esc(srv.network.broadcast_ip || "255.255.255.255")}</span>
              <span class="chip dark">${esc(srv.network.os_version)}</span>
            </div>
          </div>

          <div class="card">
            <div class="row-between" style="margin-bottom:10px;">
              <div class="eyebrow">Recent Activity</div>
              <button class="chip dark tabular" style="border:none;cursor:pointer;" data-desk-tab="logs">
                TCP ${srv.diag?.tcp_accepted ?? 0} · UDP ${srv.diag?.udp_probes ?? 0} · Logs →
              </button>
            </div>
            <div class="activity-list">
              ${
                srv.activity.length === 0
                  ? `<div class="empty-state">No events yet.</div>`
                  : srv.activity
                      .slice(0, 8)
                      .map(
                        (a) => `
                        <div class="activity-row">
                          <span>${esc(a.message)}</span>
                          <span class="tabular" style="color:var(--ink-muted);font-size:11px;">${esc(fmtTime(a.ts_ms))}</span>
                        </div>`
                      )
                      .join("")
              }
            </div>
          </div>

          <div class="palette-bar" aria-hidden="true">
            <div class="palette-tile" style="background:#000000;color:#ffffff;">#000000</div>
            <div class="palette-tile" style="background:#c2f4ff;color:#000000;">#c2f4ff</div>
            <div class="palette-tile" style="background:#c6c0ff;color:#000000;">#c6c0ff</div>
            <div class="palette-tile" style="background:#b1ffc2;color:#000000;">#b1ffc2</div>
            <div class="palette-tile" style="background:#ffffff;color:#000000;">#ffffff</div>
          </div>
        </div>
      </div>`;
  } else if (state.desktopTab === "dock") {
    bodyHtml = `
      <div class="stack">
        <div class="row-between">
          <div>
            <h2 class="page-title" style="font-size:26px;">Mac Dock</h2>
            <p class="page-sub">Synced live to your phone. Click any tile to bring it to front.</p>
          </div>
          <button class="btn btn-white btn-sm" data-action="refresh-previews">${icons.refresh}Refresh</button>
        </div>
        <div class="spaces-bar" style="max-width:460px;">
          <button class="space-btn" data-action="desk-space" data-cmd="prev"><span class="space-glyph">⌃←</span><span class="space-label">Prev Space</span></button>
          <button class="space-btn center" data-action="desk-space" data-cmd="mission_control"><span class="space-glyph">⌃↑</span><span class="space-label">Mission Control</span></button>
          <button class="space-btn" data-action="desk-space" data-cmd="next"><span class="space-glyph">⌃→</span><span class="space-label">Next Space</span></button>
        </div>
        <div class="desktop-dock-grid">
          ${state.desktopDock
            .map(
              (app) => `
              <button class="dock-tile" data-action="desk-launch" data-name="${esc(app.name)}" data-bundle="${esc(app.bundle_id || "")}" data-path="${esc(app.path || "")}">
                ${app.running ? `<span class="dock-run-dot" title="Running"></span>` : ""}
                <div class="dock-squircle ${app.accent === "#000000" ? "is-black" : ""}" style="background:${esc(app.accent)};">${esc(app.monogram)}</div>
                <span class="dock-name">${esc(app.name)}</span>
              </button>`
            )
            .join("")}
        </div>
      </div>`;
  } else if (state.desktopTab === "media") {
    const m = state.desktopMedia;
    bodyHtml = `
      <div class="bento-grid">
        <div class="volume-card">
          <div class="row-between">
            <div>
              <div class="eyebrow dark">Volume</div>
              <div class="volume-num tabular" id="desk-vol-label">${m.muted ? "Muted" : `${m.volume}%`}</div>
            </div>
            <button class="btn btn-black btn-icon" style="width:52px;height:52px;" data-action="desk-media" data-cmd="mute" aria-label="Toggle Mute">
              ${m.muted ? icons.volMute : icons.vol}
            </button>
          </div>
          <input class="slider mint-thumb" type="range" min="0" max="100" value="${m.volume}" id="desk-vol-slider" />
          <div class="row wrap">
            <button class="btn btn-ghost-dark btn-sm" data-action="desk-sys" data-cmd="wake_display">${icons.wake}Wake Display</button>
            <button class="btn btn-ghost-dark btn-sm" data-action="desk-sys" data-cmd="sleep_display">${icons.moon}Sleep Display</button>
            <button class="btn btn-ghost-dark btn-sm" data-action="desk-sys" data-cmd="lock_screen">${icons.lock}Lock Mac</button>
          </div>
        </div>
        <div class="now-playing-card">
          <div class="row">
            <div class="np-art">${icons.media}</div>
            <div style="min-width:0;">
              <div class="np-title">${esc(m.title || "Nothing playing")}</div>
              <div class="np-sub">${esc(m.artist ? `${m.source_app || "Media"} · ${m.artist}` : "Open Music or Spotify")}</div>
            </div>
          </div>
          <div class="transport-row">
            <button class="transport-btn" data-action="desk-media" data-cmd="prev" aria-label="Previous">${icons.prev}</button>
            <button class="transport-btn primary" data-action="desk-media" data-cmd="play_pause" aria-label="Play/Pause">${m.playing ? icons.pause : icons.play}</button>
            <button class="transport-btn" data-action="desk-media" data-cmd="next" aria-label="Next">${icons.next}</button>
          </div>
        </div>
      </div>`;
  } else if (state.desktopTab === "logs") {
    const d = srv.diag || {};
    const logs = srv.diag_logs || [];
    const receivedAny = (d.tcp_accepted || 0) > 0 || (d.udp_probes || 0) > 0;
    const verdictClass = receivedAny ? "card-mint" : "card-lavender";
    const verdictTitle = receivedAny
      ? `Packets ARE reaching this Mac (${d.last_packet_src || "LAN"})`
      : "No packets from your phone have reached this Mac yet";
    const verdictSub = receivedAny
      ? `TCP accepted: ${d.tcp_accepted || 0} · UDP probes: ${d.udp_probes || 0} · WS upgrades: ${d.ws_upgrades || 0}. Check error lines below if pairing failed.`
      : `Test from your phone browser: http://${srv.network.ip}:${srv.ws_port}/health — if that times out, check Tailscale/VPN extensions, macOS Firewall, or router AP Isolation (or connect via USB: adb reverse tcp:${srv.ws_port} tcp:${srv.ws_port}).`;

    bodyHtml = `
      <div class="stack" style="gap:12px;">
        <div class="card ${verdictClass}" style="padding:16px 20px;">
          <div class="row-between wrap">
            <div style="min-width:0;flex:1;">
              <div class="eyebrow dark">Connection Diagnostics</div>
              <div style="font-size:19px;font-weight:800;letter-spacing:-0.025em;margin-top:2px;">${esc(verdictTitle)}</div>
              <div style="font-size:12.5px;font-weight:600;color:rgba(0,0,0,0.68);margin-top:4px;line-height:1.4;">${esc(verdictSub)}</div>
            </div>
            <div class="row wrap" style="gap:6px;">
              <button class="btn btn-black btn-sm" data-action="server-self-test">${icons.wifi}Self Test</button>
              <button class="btn btn-ghost-dark btn-sm" data-action="copy-server-logs">${icons.copy}Copy</button>
              <button class="btn btn-ghost-dark btn-sm" data-action="open-log-file">Log File</button>
              <button class="btn btn-ghost-dark btn-sm" data-action="clear-server-logs">Clear</button>
            </div>
          </div>
        </div>

        <div class="diag-stats">
          <div class="diag-stat"><span class="diag-stat-num tabular" style="color:var(--mint);">${d.tcp_accepted ?? 0}</span><span class="diag-stat-lbl">TCP In</span></div>
          <div class="diag-stat"><span class="diag-stat-num tabular" style="color:var(--cyan);">${d.udp_probes ?? 0}</span><span class="diag-stat-lbl">UDP Probes</span></div>
          <div class="diag-stat"><span class="diag-stat-num tabular" style="color:var(--mint);">${d.http_health ?? 0}</span><span class="diag-stat-lbl">/health</span></div>
          <div class="diag-stat"><span class="diag-stat-num tabular" style="color:var(--lavender);">${d.http_pair ?? 0}</span><span class="diag-stat-lbl">/pair QR</span></div>
          <div class="diag-stat"><span class="diag-stat-num tabular" style="color:var(--cyan);">${d.ws_upgrades ?? 0}</span><span class="diag-stat-lbl">WS OK</span></div>
          <div class="diag-stat"><span class="diag-stat-num tabular" style="color:${(d.errors || 0) > 0 ? "#ffb4b4" : "#fff"};">${d.errors ?? 0}</span><span class="diag-stat-lbl">Errors</span></div>
        </div>

        <div class="log-terminal" aria-label="Server packet log">
          ${
            logs.length === 0
              ? `<div class="empty-state">No log entries yet. Click Self Test or scan from your phone.</div>`
              : logs
                  .map(
                    (l) => `
                    <div class="log-line ${esc(l.level)}">
                      <span class="log-time">${esc(fmtLogTime(l.ts_ms))}</span>
                      <span class="log-tag">${esc(l.kind)}</span>
                      <span>${l.src ? `<span class="log-src">[${esc(l.src)}]</span>` : ""}${esc(l.message)}</span>
                    </div>`
                  )
                  .join("")
          }
        </div>
        <div style="font-size:11.5px;color:var(--ink-muted);font-weight:600;display:flex;justify-content:space-between;gap:12px;flex-wrap:wrap;">
          <span>Log file: ${esc(srv.log_path || "server.log")}</span>
          <span>USB fallback: adb reverse tcp:${srv.ws_port} tcp:${srv.ws_port} → phone connects to 127.0.0.1</span>
        </div>
      </div>`;
  } else {
    bodyHtml = `
      <div class="bento-grid">
        <div class="card card-white">
          <div class="eyebrow dark" style="margin-bottom:10px;">Host Server</div>
          <div class="setting-row">
            <div>
              <div class="setting-title">Mac display name</div>
              <div class="setting-desc">Shown on Android discovery</div>
            </div>
            <input class="text-input" id="srv-name-input" style="max-width:190px;" value="${esc(srv.host_name)}" />
          </div>
          <div class="setting-row">
            <div>
              <div class="setting-title">WebSocket port</div>
              <div class="setting-desc">Default 47821 on LAN</div>
            </div>
            <input class="text-input tabular" id="srv-port-input" type="number" min="1024" max="65535" style="max-width:110px;" value="${srv.ws_port}" />
          </div>
          <div class="setting-row">
            <div>
              <div class="setting-title">Require PIN or QR to pair</div>
              <div class="setting-desc">Disable for one-tap approval on this Mac</div>
            </div>
            <button class="toggle lavender" role="switch" aria-checked="${srv.require_pin}" data-action="toggle-require-pin"></button>
          </div>
          <div class="setting-row">
            <div>
              <div class="setting-title">Start listening on launch</div>
              <div class="setting-desc">Runs quietly in your menu bar</div>
            </div>
            <button class="toggle" role="switch" aria-checked="${srv.auto_start}" data-action="toggle-autostart"></button>
          </div>
          <div class="row" style="margin-top:16px;">
            <button class="btn btn-black btn-sm" data-action="save-server-settings">Save Changes</button>
          </div>
        </div>
        <div class="stack">
          <div class="card">
            <div class="eyebrow" style="margin-bottom:10px;">Appearance</div>
            <div class="setting-row">
              <div>
                <div class="setting-title">Charcoal Dark theme</div>
                <div class="setting-desc">Turn off for crisp Paper Light</div>
              </div>
              <button class="toggle cyan" role="switch" aria-checked="${srv.theme !== "light"}" data-action="toggle-theme"></button>
            </div>
          </div>
          <div class="card">
            <div class="eyebrow" style="margin-bottom:10px;">Security &amp; Reset</div>
            <div class="setting-desc" style="margin-bottom:12px;">
              LAN-only by default. No accounts, no cloud relays, no analytics. Paired phones authenticate with a per-device token stored locally.
            </div>
            <button class="btn btn-danger btn-sm" data-action="clear-devices">Forget All Paired Devices</button>
          </div>
        </div>
      </div>`;
  }

  return `
    <div class="desktop-shell">
      <header class="desktop-header">
        <div class="brand-row">
          ${icons.logo}
          <span class="brand-name">tliminal</span>
          ${statusPill}
        </div>
        <nav class="seg-nav" aria-label="Primary">
          <button class="seg-btn ${state.desktopTab === "overview" ? "active" : ""}" data-desk-tab="overview" data-accent="cyan">${icons.overview}Overview</button>
          <button class="seg-btn ${state.desktopTab === "dock" ? "active" : ""}" data-desk-tab="dock" data-accent="lavender">${icons.dock}Dock</button>
          <button class="seg-btn ${state.desktopTab === "media" ? "active" : ""}" data-desk-tab="media" data-accent="mint">${icons.media}Media</button>
          <button class="seg-btn ${state.desktopTab === "logs" ? "active" : ""}" data-desk-tab="logs" data-accent="lavender">${icons.terminal}Logs</button>
          <button class="seg-btn ${state.desktopTab === "settings" ? "active" : ""}" data-desk-tab="settings">${icons.settings}Settings</button>
        </nav>
        <div class="header-actions">
          <button class="btn btn-ghost btn-sm" data-action="switch-to-remote" title="Open Phone Remote View">${icons.trackpad}Remote</button>
          <button class="btn ${srv.running ? "btn-white" : "btn-mint"} btn-sm" data-action="toggle-server">
            ${icons.power}${srv.running ? "Pause" : "Start"}
          </button>
        </div>
      </header>
      <main class="desktop-body">${bodyHtml}</main>
    </div>`;
}

// =====================================================================
// Mobile / Tablet View (Android Phone & Tablet Remote)
// =====================================================================

function renderDiscovery() {
  const c = state.client;
  const saved = c.saved_hosts || [];
  const discovered = state.discovered || [];
  const bridge = getAndroidBridge();
  const netDiag = getAndroidNetDiag();
  const lanInfo = netDiag ? { ips: netDiag.ips || [], broadcasts: netDiag.broadcasts || [] } : getAndroidLanInfo();
  const phoneIp = lanInfo.ips[0] || null;
  const localNetAllowed = bridge?.hasLocalNetworkPermission ? bridge.hasLocalNetworkPermission() : true;
  const clientLogs = c.logs || [];

  return `
    <div class="mobile-shell">
      <div class="mobile-scroll" style="padding-bottom:calc(32px + var(--safe-bottom));">
        <div class="row-between" style="padding-top:6px;">
          <div class="brand-row">
            ${icons.logo}
            <span class="brand-name">tliminal</span>
          </div>
          <div class="row">
            ${state.platform === "macos" && previewMode !== "mobile" ? `<button class="btn btn-ghost btn-sm" data-action="switch-to-host">Host</button>` : ""}
            <button class="btn btn-ghost btn-sm" data-action="toggle-theme" aria-label="Toggle theme">${c.preferences.theme === "light" ? icons.moon : icons.sun}</button>
          </div>
        </div>

        <div class="discover-hero">
          <div class="row" style="gap:8px;">
            <span class="radar-dot"></span>
            <span class="eyebrow">${state.scanning ? "Scanning local Wi-Fi…" : "Bonjour &amp; LAN Discovery"}</span>
          </div>
          <h1 class="discover-title">Your Mac,<br/>right here.</h1>
          <p class="page-sub" style="margin-top:0;">No accounts, no cloud, no noise. Tap a Mac on your network to pair.</p>
          <div class="row wrap" style="gap:6px;margin-top:4px;align-items:center;">
            <div class="swatch-strip">
              <span class="swatch-dot" style="background:#000000;"></span>
              <span class="swatch-dot" style="background:#c2f4ff;"></span>
              <span class="swatch-dot" style="background:#c6c0ff;"></span>
              <span class="swatch-dot" style="background:#b1ffc2;"></span>
              <span class="swatch-dot" style="background:#ffffff;"></span>
            </div>
            ${phoneIp ? `<span class="chip dark tabular">Phone ${esc(phoneIp)}</span>` : `<span class="chip lavender">No LAN IP</span>`}
            ${netDiag?.hasVpn ? `<span class="chip lavender">VPN active</span>` : ""}
          </div>
        </div>

        ${
          !localNetAllowed
            ? `<div class="card card-lavender">
                <div class="eyebrow dark">Permission Required</div>
                <div style="font-size:18px;font-weight:800;margin-top:2px;">Local Network access is blocked</div>
                <div style="font-size:12.5px;font-weight:600;color:rgba(0,0,0,0.68);margin-top:4px;line-height:1.4;">
                  Android blocks Wi-Fi and Hotspot connections until Local Network permission is granted.
                </div>
                <div class="row wrap" style="margin-top:12px;gap:8px;">
                  <button class="btn btn-black btn-sm" type="button" data-action="request-local-net">Allow Access</button>
                  <button class="btn btn-ghost-dark btn-sm" type="button" data-action="open-app-settings">App Settings</button>
                </div>
              </div>`
            : ""
        }

        ${
          c.status === "connecting"
            ? `<div class="card card-cyan">
                <div class="eyebrow dark">Connecting</div>
                <div style="font-size:18px;font-weight:800;margin-top:2px;">${esc(c.status_message || "Reaching your Mac…")}</div>
                <div class="row" style="margin-top:12px;">
                  <button class="btn btn-black btn-sm" data-action="client-disconnect">Cancel</button>
                </div>
              </div>`
            : ""
        }

        ${
          c.status === "awaiting_approval"
            ? `<div class="card card-lavender">
                <div class="eyebrow dark">Waiting for Mac</div>
                <div style="font-size:18px;font-weight:800;margin-top:2px;">${esc(c.status_message || "Approve this phone on your Mac")}</div>
                <div class="row" style="margin-top:12px;">
                  <button class="btn btn-black btn-sm" data-action="client-disconnect">Cancel</button>
                </div>
              </div>`
            : ""
        }

        ${
          c.error
            ? `<div class="card" style="background:rgba(255,100,100,0.16);border-color:rgba(255,100,100,0.3);color:#ffd0d0;font-size:13px;font-weight:600;">
                ${esc(c.error)}
              </div>`
            : ""
        }

        <div class="row" style="gap:8px;">
          ${
            bridge?.scanQrCode
              ? `<button class="btn btn-mint" style="flex:1;" type="button" data-action="scan-qr">${icons.qr}Scan QR</button>`
              : ""
          }
          <button class="btn btn-cyan" style="flex:1;" type="button" data-action="scan-macs">
            ${icons.wifi}${state.scanning ? "Scanning…" : bridge?.scanQrCode ? "Scan LAN" : "Scan Network"}
          </button>
          <button class="btn btn-white btn-sm" style="height:42px;padding:0 14px;" type="button" data-action="open-manual-modal">${bridge?.scanQrCode ? "IP" : `${icons.qr}IP / Link`}</button>
        </div>

        <div class="stack" style="gap:10px;">
          <div class="eyebrow">Nearby Macs (${discovered.length})</div>
          ${
            discovered.length === 0
              ? `<div class="empty-state">Make sure tliminal is open on your Mac and both devices share the same Wi-Fi network.</div>`
              : discovered
                  .map(
                    (h) => `
                    <button class="discover-card" data-action="connect-host"
                      data-host="${esc(h.ip)}" data-port="${h.ws_port}"
                      data-id="${esc(h.host_id)}" data-name="${esc(h.host_name)}"
                      data-mac="${esc(h.mac_address || "")}" data-bcast="${esc(h.broadcast_ip || "")}"
                      data-reqpin="${h.require_pin ? "1" : "0"}">
                      <div class="row">
                        <div class="device-avatar" style="background:${h.is_saved ? "#b1ffc2" : "#c2f4ff"};">${esc(h.host_name.charAt(0).toUpperCase())}</div>
                        <div>
                          <div style="font-size:16px;font-weight:800;letter-spacing:-0.025em;">${esc(h.host_name)}</div>
                          <div style="font-size:12.5px;font-weight:600;color:rgba(0,0,0,0.55);" class="tabular">${esc(h.ip)}:${h.ws_port} · ${esc(h.source)}</div>
                        </div>
                      </div>
                      <span class="chip ${h.require_pin ? "lavender" : "mint"}">${h.require_pin ? "PIN" : h.is_saved ? "Connect" : "Pair"}</span>
                    </button>`
                  )
                  .join("")
          }
        </div>

        ${
          saved.length > 0
            ? `<div class="stack" style="gap:10px;margin-top:6px;">
                <div class="eyebrow">Saved Macs · Wake-on-LAN</div>
                ${saved
                  .map(
                    (h) => `
                    <div class="discover-card saved" style="cursor:default;">
                      <div class="row" style="min-width:0;cursor:pointer;" data-action="connect-host"
                        data-host="${esc(h.host)}" data-port="${h.port}"
                        data-id="${esc(h.host_id)}" data-name="${esc(h.host_name)}"
                        data-mac="${esc(h.mac_address || "")}" data-bcast="${esc(h.broadcast_ip || "")}">
                        <div class="device-avatar" style="background:#c6c0ff;">${esc(h.host_name.charAt(0).toUpperCase())}</div>
                        <div style="min-width:0;">
                          <div style="font-size:15px;font-weight:800;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${esc(h.host_name)}</div>
                          <div class="device-sub tabular">${esc(h.host)}:${h.port}</div>
                        </div>
                      </div>
                      <div class="row" style="gap:6px;">
                        ${
                          h.mac_address
                            ? `<button class="btn btn-lavender btn-sm" data-action="wol-host" data-mac="${esc(h.mac_address)}" data-bcast="${esc(h.broadcast_ip || "")}">${icons.wake}Wake</button>`
                            : ""
                        }
                        <button class="btn btn-ghost btn-icon" style="width:34px;height:34px;" data-action="forget-host" data-id="${esc(h.host_id)}" aria-label="Forget">${icons.disconnect}</button>
                      </div>
                    </div>`
                  )
                  .join("")}
              </div>`
            : ""
        }
        ${
          clientLogs.length > 0
            ? `<div class="card card-black" style="padding:14px;">
                <div class="row-between" style="margin-bottom:8px;">
                  <div class="eyebrow">Connection Log</div>
                  <div class="row" style="gap:6px;">
                    <button class="btn btn-ghost btn-sm" style="padding:5px 10px;font-size:11px;" data-action="copy-client-logs">Copy</button>
                    <button class="btn btn-ghost btn-sm" style="padding:5px 10px;font-size:11px;" data-action="clear-client-logs">Clear</button>
                  </div>
                </div>
                <div style="font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:11px;line-height:1.45;color:rgba(255,255,255,0.8);max-height:130px;overflow-y:auto;user-select:text;-webkit-user-select:text;">
                  ${clientLogs.slice(0, 10).map((l) => `<div style="padding:2px 0;border-bottom:1px solid rgba(255,255,255,0.06);word-break:break-word;">${esc(l)}</div>`).join("")}
                </div>
              </div>`
            : ""
        }
      </div>
      ${state.manualModalOpen ? renderManualModal() : ""}
    </div>`;
}

function renderManualModal() {
  const bridge = getAndroidBridge();
  return `
    <div class="modal-backdrop" data-action="close-manual-backdrop">
      <div class="modal-sheet" role="dialog" aria-modal="true" aria-label="Direct Connect">
        <div class="row-between">
          <div>
            <div class="eyebrow dark">Direct Connect</div>
            <div style="font-size:22px;font-weight:800;letter-spacing:-0.03em;">Paste link or enter IP</div>
          </div>
          <button class="btn btn-ghost-dark btn-icon" type="button" data-action="close-manual-modal" aria-label="Close">${icons.disconnect}</button>
        </div>
        <form id="manual-connect-form" class="stack" style="gap:10px;">
          <input class="text-input" id="manual-uri-input" placeholder="192.168.0.86 or http://.../pair?..." autocomplete="off" autocorrect="off" autocapitalize="none" />
          <input class="text-input tabular" id="manual-pin-input" placeholder="6-digit PIN (optional)" inputmode="numeric" maxlength="7" />
          <div class="row" style="gap:8px;">
            ${bridge?.scanQrCode ? `<button class="btn btn-mint" type="button" data-action="scan-qr">${icons.qr}Scan QR</button>` : ""}
            <button class="btn btn-ghost-dark" type="button" data-action="fill-usb-ip" title="Use USB adb reverse">USB</button>
            <button class="btn btn-ghost-dark" type="button" data-action="probe-manual-host">Test</button>
            <button class="btn btn-black" style="flex:1;" type="submit">Connect</button>
          </div>
        </form>
      </div>
    </div>`;
}

function renderKeyboardSheet() {
  if (!state.keyboardOpen) return "";
  const modList = [
    { id: "cmd", label: "⌘ Cmd" },
    { id: "alt", label: "⌥ Opt" },
    { id: "ctrl", label: "⌃ Ctrl" },
    { id: "shift", label: "⇧ Shift" },
  ];
  const shortcuts = [
    { label: "⌘C", key: "c", mods: ["cmd"] },
    { label: "⌘V", key: "v", mods: ["cmd"] },
    { label: "⌘X", key: "x", mods: ["cmd"] },
    { label: "⌘Z", key: "z", mods: ["cmd"] },
    { label: "⌘W", key: "w", mods: ["cmd"] },
    { label: "⌘Q", key: "q", mods: ["cmd"] },
    { label: "⌘T", key: "t", mods: ["cmd"] },
    { label: "⌘Space", key: "space", mods: ["cmd"] },
    { label: "⌃⌘Q", key: "q", mods: ["ctrl", "cmd"] },
  ];
  return `
    <div class="kbd-sheet" role="dialog" aria-label="Keyboard relay">
      <div class="row-between">
        <div>
          <div class="eyebrow dark">${state.passwordMode ? "Locked Mac Password" : "Keyboard Relay"}</div>
          <div style="font-size:17px;font-weight:800;letter-spacing:-0.025em;">Type directly to Mac</div>
        </div>
        <div class="row" style="gap:6px;">
          <button class="btn ${state.passwordMode ? "btn-lavender" : "btn-ghost-dark"} btn-sm" data-action="toggle-pwd-mode">${icons.lock}Password</button>
          <button class="btn btn-ghost-dark btn-icon" style="width:34px;height:34px;" data-action="toggle-kbd">${icons.disconnect}</button>
        </div>
      </div>
      <form id="kbd-form" class="row" style="gap:8px;">
        <input class="text-input" id="kbd-text-input" type="${state.passwordMode ? "password" : "text"}"
          placeholder="${state.passwordMode ? "Type Mac password & press Send" : "Type text to send…"}"
          autocomplete="off" autocorrect="off" autocapitalize="none" spellcheck="false" />
        <button class="btn btn-black" type="submit">Send</button>
      </form>
      <div class="kbd-mod-row">
        ${modList
          .map(
            (m) =>
              `<button class="kbd-key ${state.modifiers.has(m.id) ? "held" : ""}" data-action="toggle-mod" data-mod="${m.id}">${m.label}</button>`
          )
          .join("")}
      </div>
      <div class="kbd-shortcuts">
        ${shortcuts
          .map(
            (s) =>
              `<button class="kbd-key" style="flex-shrink:0;" data-action="send-shortcut" data-key="${s.key}" data-mods="${s.mods.join(",")}">${s.label}</button>`
          )
          .join("")}
      </div>
      <div class="kbd-arrows">
        <button class="kbd-key" data-action="send-key" data-key="escape">Esc</button>
        <button class="kbd-key" data-action="send-key" data-key="tab">Tab</button>
        <button class="kbd-key" data-action="send-key" data-key="up">↑</button>
        <button class="kbd-key" data-action="send-key" data-key="backspace">⌫</button>
        <button class="kbd-key dark" data-action="send-key" data-key="return">⏎</button>
        <button class="kbd-key" data-action="send-key" data-key="left">←</button>
        <button class="kbd-key" data-action="send-key" data-key="down">↓</button>
        <button class="kbd-key" data-action="send-key" data-key="right">→</button>
        <button class="kbd-key cyan" style="grid-column: span 2;" data-action="send-key" data-key="space">Space</button>
      </div>
    </div>`;
}

function renderTrackpadMarkup() {
  return `
    <div class="trackpad-view">
      <div class="trackpad-surface ${state.dragLock ? "dragging" : ""}" id="trackpad-surface">
        <div class="trackpad-corner-badge tabular" id="tp-corner-badge">120 Hz · ${state.dragLock ? "Drag lock" : "Relative"}</div>
        ${
          state.landscape
            ? `<button class="btn btn-white btn-sm landscape-exit" data-tp-ignore data-action="toggle-landscape">${icons.rotate}Exit</button>`
            : ""
        }
        <div class="trackpad-center-mark">
          <div class="trackpad-reticle"></div>
        </div>
        <div class="trackpad-hint">drag · tap · 2-finger scroll · hold to drag</div>
      </div>
      <div class="tp-action-row">
        <button class="tp-btn" data-action="mouse-click" data-btn="left">Click</button>
        <button class="tp-btn" data-action="mouse-click" data-btn="right">Right Click</button>
        <button class="tp-btn ${state.dragLock ? "active" : ""}" id="tp-hold-btn" data-action="toggle-draglock" aria-label="Drag lock" title="Hold drag lock">Hold</button>
        <button class="tp-btn ${state.keyboardOpen ? "cyan-active" : ""}" data-action="toggle-kbd" aria-label="Keyboard">${icons.keyboard}</button>
      </div>
    </div>`;
}

function renderDockTilesMarkup(apps) {
  if (!apps || apps.length === 0) {
    return `<div class="empty-state" style="grid-column:1/-1;">No Dock apps reported yet. Tap refresh.</div>`;
  }
  return apps
    .map(
      (app) => `
      <button class="dock-tile" data-action="client-launch" data-name="${esc(app.name)}" data-bundle="${esc(app.bundle_id || "")}" data-path="${esc(app.path || "")}">
        ${app.running ? `<span class="dock-run-dot"></span>` : ""}
        <div class="dock-squircle ${app.accent === "#000000" ? "is-black" : ""}" style="background:${esc(app.accent)};">${esc(app.monogram)}</div>
        <span class="dock-name">${esc(app.name)}</span>
      </button>`
    )
    .join("");
}

function renderDockMarkup() {
  const apps = state.client.dock_apps.length > 0 ? state.client.dock_apps : !IS_TAURI ? DEMO_DOCK : [];
  lastRenderedDockSig = computeDockSig(apps);
  return `
    <div class="stack" style="gap:14px;">
      <div class="row-between">
        <div>
          <h2 class="page-title">Dock</h2>
          <p class="page-sub">Tap an app to bring it to the front.</p>
        </div>
        <button class="btn btn-ghost btn-icon" data-action="client-refresh-dock" aria-label="Refresh dock">${icons.refresh}</button>
      </div>
      <div class="spaces-bar">
        <button class="space-btn" data-action="client-space" data-cmd="prev"><span class="space-glyph">⌃←</span><span class="space-label">Prev Space</span></button>
        <button class="space-btn center" data-action="client-space" data-cmd="mission_control"><span class="space-glyph">⌃↑</span><span class="space-label">Mission Control</span></button>
        <button class="space-btn" data-action="client-space" data-cmd="next"><span class="space-glyph">⌃→</span><span class="space-label">Next Space</span></button>
      </div>
      <div class="dock-grid" id="dock-grid-container">
        ${renderDockTilesMarkup(apps)}
      </div>
    </div>`;
}

function renderMediaMarkup() {
  const m = state.client.media || { volume: 62, muted: false, playing: false };
  return `
    <div class="stack" style="gap:14px;">
      <div>
        <h2 class="page-title">Media</h2>
        <p class="page-sub">Volume and playback on your Mac.</p>
      </div>
      <div class="volume-card">
        <div class="row-between">
          <div>
            <div class="eyebrow dark">Volume</div>
            <div class="volume-num tabular" id="mob-vol-label">${m.muted ? "Muted" : `${m.volume}%`}</div>
          </div>
          <button class="btn btn-black btn-icon" id="mob-mute-btn" style="width:52px;height:52px;" data-action="client-media" data-cmd="mute" aria-label="Mute">
            ${m.muted ? icons.volMute : icons.vol}
          </button>
        </div>
        <input class="slider mint-thumb" id="mob-vol-slider" type="range" min="0" max="100" value="${m.volume}" />
      </div>
      <div class="now-playing-card">
        <div class="row">
          <div class="np-art">${icons.media}</div>
          <div style="min-width:0;">
            <div class="np-title" id="np-title">${esc(m.title || "No media active")}</div>
            <div class="np-sub" id="np-sub">${esc(formatMediaSub(m))}</div>
          </div>
        </div>
        <div class="transport-row">
          <button class="transport-btn" data-action="client-media" data-cmd="prev" aria-label="Previous">${icons.prev}</button>
          <button class="transport-btn primary" id="np-play-btn" data-action="client-media" data-cmd="play_pause" aria-label="Play/Pause">${m.playing ? icons.pause : icons.play}</button>
          <button class="transport-btn" data-action="client-media" data-cmd="next" aria-label="Next">${icons.next}</button>
        </div>
      </div>
      <div class="sys-grid">
        <button class="sys-tile" data-action="client-sys" data-cmd="wake_display">${icons.wake}Wake Display</button>
        <button class="sys-tile" data-action="client-sys" data-cmd="sleep_display">${icons.moon}Sleep Display</button>
        <button class="sys-tile" data-action="client-sys" data-cmd="lock_screen">${icons.lock}Lock Mac</button>
        <button class="sys-tile" data-action="client-space" data-cmd="spotlight">${icons.search}Spotlight</button>
        <button class="sys-tile" data-action="client-sys" data-cmd="brightness_down">${icons.sun}Brightness −</button>
        <button class="sys-tile" data-action="client-sys" data-cmd="brightness_up">${icons.sun}Brightness +</button>
      </div>
    </div>`;
}

function renderMobileSettingsMarkup() {
  const p = state.client.preferences;
  const host = state.client.connected_host;
  return `
    <div class="stack" style="gap:14px;">
      <div>
        <h2 class="page-title">Settings</h2>
        <p class="page-sub">Tune pointer feel, scrolling, and haptics.</p>
      </div>

      <div class="card card-white">
        <div class="eyebrow dark" style="margin-bottom:10px;">Pointer &amp; Scroll</div>
        <div class="setting-row" style="flex-direction:column;align-items:stretch;gap:8px;">
          <div class="row-between">
            <span class="setting-title">Pointer speed</span>
            <span class="chip tabular" id="pref-val-pointer_speed">${p.pointer_speed.toFixed(2)}×</span>
          </div>
          <input class="slider cyan-thumb" type="range" min="0.4" max="3.0" step="0.05" value="${p.pointer_speed}" data-pref-range="pointer_speed" />
        </div>
        <div class="setting-row" style="flex-direction:column;align-items:stretch;gap:8px;">
          <div class="row-between">
            <span class="setting-title">Scroll speed</span>
            <span class="chip tabular" id="pref-val-scroll_speed">${p.scroll_speed.toFixed(2)}×</span>
          </div>
          <input class="slider cyan-thumb" type="range" min="0.4" max="3.0" step="0.05" value="${p.scroll_speed}" data-pref-range="scroll_speed" />
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-title">Pointer acceleration</div>
            <div class="setting-desc">Natural Mac-like velocity curve</div>
          </div>
          <button class="toggle cyan" role="switch" aria-checked="${p.pointer_accel}" data-pref-toggle="pointer_accel"></button>
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-title">Natural scrolling</div>
            <div class="setting-desc">Content follows your fingers</div>
          </div>
          <button class="toggle cyan" role="switch" aria-checked="${p.natural_scroll}" data-pref-toggle="natural_scroll"></button>
        </div>
      </div>

      <div class="card">
        <div class="eyebrow" style="margin-bottom:10px;">Gestures &amp; Feedback</div>
        <div class="setting-row">
          <div>
            <div class="setting-title">Tap to click</div>
            <div class="setting-desc">Single finger tap triggers left click</div>
          </div>
          <button class="toggle mint" role="switch" aria-checked="${p.tap_to_click}" data-pref-toggle="tap_to_click"></button>
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-title">Two-finger right click</div>
            <div class="setting-desc">Two-finger tap opens context menu</div>
          </div>
          <button class="toggle mint" role="switch" aria-checked="${p.two_finger_right_click}" data-pref-toggle="two_finger_right_click"></button>
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-title">Drag lock</div>
            <div class="setting-desc">Keep dragging after lifting until tap</div>
          </div>
          <button class="toggle lavender" role="switch" aria-checked="${p.drag_lock}" data-pref-toggle="drag_lock"></button>
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-title">Haptic feedback</div>
            <div class="setting-desc">Subtle buzz on clicks and gestures</div>
          </div>
          <button class="toggle mint" role="switch" aria-checked="${p.haptics}" data-pref-toggle="haptics"></button>
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-title">Landscape trackpad</div>
            <div class="setting-desc">Full-bleed horizontal surface</div>
          </div>
          <button class="toggle cyan" role="switch" aria-checked="${p.landscape_trackpad}" data-pref-toggle="landscape_trackpad"></button>
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-title">Keep screen awake</div>
            <div class="setting-desc">Prevent phone dim while connected</div>
          </div>
          <button class="toggle" role="switch" aria-checked="${p.keep_screen_awake}" data-pref-toggle="keep_screen_awake"></button>
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-title">Charcoal Dark theme</div>
            <div class="setting-desc">Turn off for Paper Light</div>
          </div>
          <button class="toggle cyan" role="switch" aria-checked="${p.theme !== "light"}" data-action="toggle-theme"></button>
        </div>
      </div>

      ${
        host
          ? `<div class="card card-black">
              <div class="eyebrow" style="margin-bottom:8px;">Connected Mac</div>
              <div style="font-size:18px;font-weight:800;">${esc(host.host_name)}</div>
              <div class="device-sub tabular" style="margin:4px 0 12px;">${esc(host.host)}:${host.port}${host.mac_address ? ` · ${esc(host.mac_address)}` : ""}</div>
              <div class="row wrap">
                ${host.mac_address ? `<button class="btn btn-lavender btn-sm" data-action="wol-host" data-mac="${esc(host.mac_address)}" data-bcast="${esc(host.broadcast_ip || "")}">${icons.wake}Wake-on-LAN</button>` : ""}
                <button class="btn btn-ghost btn-sm" data-action="client-disconnect">Disconnect</button>
              </div>
            </div>`
          : ""
      }
    </div>`;
}

function renderMobileConnected() {
  const c = state.client;
  const host = c.connected_host;
  const isTablet = window.innerWidth >= 720 || previewMode === "tablet";
  const rttText = formatRttText(c.rtt_ms);

  const header = `
    <header class="mobile-header">
      <div style="min-width:0;flex:1;">
        <div class="conn-eyebrow">Connected to</div>
        <div class="conn-host">${esc(host?.host_name || "MacBook Pro")}</div>
      </div>
      <div class="row" style="gap:5px;align-items:center;flex-shrink:0;">
        <span class="status-pill live tabular" id="conn-rtt-pill"><span class="status-dot pulse"></span><span id="conn-rtt-text">${rttText}</span></span>
        <button class="btn btn-ghost btn-icon" style="width:32px;height:32px;" data-action="client-sys" data-cmd="wake_display" title="Wake Display" aria-label="Wake Display">${icons.wake}</button>
        <button class="btn btn-ghost btn-icon" style="width:32px;height:32px;" data-action="toggle-landscape" title="Landscape Trackpad" aria-label="Landscape Trackpad">${icons.rotate}</button>
        <button class="btn btn-ghost btn-icon" style="width:32px;height:32px;" data-action="client-disconnect" title="Disconnect" aria-label="Disconnect">${icons.disconnect}</button>
      </div>
    </header>`;

  const a11yBanner = `
    <button type="button" class="a11y-banner ${c.accessibility_granted === false ? "" : "hidden"}" id="a11y-phone-banner" data-action="show-a11y-tip" role="alert">
      <strong>Accessibility needed on Mac</strong> — enable tliminal in System Settings → Privacy &amp; Security → Accessibility so pointer, scroll, and keys work.
    </button>`;

  let mainContent = "";
  if (isTablet && !state.landscape && state.mobileTab === "trackpad") {
    mainContent = `
      <div class="tablet-grid">
        ${renderTrackpadMarkup()}
        <div class="tablet-side">
          <div class="card card-black">${renderDockMarkup()}</div>
        </div>
      </div>`;
  } else if (state.mobileTab === "trackpad" || state.landscape) {
    mainContent = renderTrackpadMarkup();
  } else if (state.mobileTab === "dock") {
    mainContent = `<div class="mobile-scroll">${renderDockMarkup()}</div>`;
  } else if (state.mobileTab === "media") {
    mainContent = `<div class="mobile-scroll">${renderMediaMarkup()}</div>`;
  } else {
    mainContent = `<div class="mobile-scroll">${renderMobileSettingsMarkup()}</div>`;
  }

  return `
    <div class="mobile-shell connected-shell ${isTablet ? "tablet-split" : ""} ${state.landscape ? "landscape-mode" : ""}">
      ${header}
      ${a11yBanner}
      ${mainContent}
      ${renderKeyboardSheet()}
      <nav class="bottom-nav" aria-label="Remote sections">
        <button class="nav-pill ${state.mobileTab === "trackpad" ? "active" : ""}" data-mob-tab="trackpad" data-tab="trackpad">${icons.trackpad}<span>Trackpad</span></button>
        <button class="nav-pill ${state.mobileTab === "dock" ? "active" : ""}" data-mob-tab="dock" data-tab="dock">${icons.dock}<span>Dock</span></button>
        <button class="nav-pill ${state.mobileTab === "media" ? "active" : ""}" data-mob-tab="media" data-tab="media">${icons.media}<span>Media</span></button>
        <button class="nav-pill ${state.mobileTab === "settings" ? "active" : ""}" data-mob-tab="settings" data-tab="settings">${icons.settings}<span>Settings</span></button>
      </nav>
    </div>`;
}

function renderMobile() {
  if (state.client.status === "connected") {
    return renderMobileConnected();
  }
  return renderDiscovery();
}

// =====================================================================
// Render & Bind
// =====================================================================

function render() {
  if (activeTrackpad) {
    activeTrackpad.destroy();
    activeTrackpad = null;
  }

  const root = document.getElementById("app");
  if (!root) return;

  const nextScrollKey = computeScrollTabKey();
  const prevScrollEl = root.querySelector(".mobile-scroll");
  const prevScrollTop = prevScrollEl && nextScrollKey === lastScrollTabKey ? prevScrollEl.scrollTop : 0;

  root.innerHTML = state.mode === "desktop" ? renderDesktop() : renderMobile();

  lastRenderedViewKey = computeViewKey();
  lastScrollTabKey = nextScrollKey;
  lastIsTablet = window.innerWidth >= 720 || previewMode === "tablet";

  if (prevScrollTop > 0) {
    const newScrollEl = root.querySelector(".mobile-scroll");
    if (newScrollEl) newScrollEl.scrollTop = prevScrollTop;
  }

  // Attach 120 Hz trackpad gesture surface when visible
  const tpEl = document.getElementById("trackpad-surface");
  if (tpEl) {
    activeTrackpad = attachTrackpadSurface(tpEl, {
      getPrefs: () => state.client.preferences,
      onMove: (dx, dy) => {
        if (IS_TAURI) invoke("client_pointer_move", { dx, dy }).catch(() => {});
      },
      onScroll: (dx, dy) => {
        if (IS_TAURI) invoke("client_scroll", { dx, dy }).catch(() => {});
      },
      onButton: (button, action) => {
        if (IS_TAURI) invoke("client_mouse_button", { button, action }).catch(() => {});
      },
      onSpace: (action) => {
        if (IS_TAURI) invoke("client_space_action", { action }).catch(() => {});
      },
      onHaptic: haptic,
      onDragStateChange: (active) => {
        if (state.dragLock !== active) {
          patchDragLockDom(active);
        }
      },
    });
  }

  // Bind volume sliders smoothly without full re-render on every drag pixel
  const deskVol = document.getElementById("desk-vol-slider");
  if (deskVol) {
    deskVol.addEventListener("input", (e) => {
      const level = Number(e.target.value);
      state.desktopMedia.volume = level;
      state.desktopMedia.muted = level === 0;
      const lbl = document.getElementById("desk-vol-label");
      if (lbl) lbl.textContent = level === 0 ? "Muted" : `${level}%`;
      clearTimeout(volDebounce);
      volDebounce = setTimeout(async () => {
        if (IS_TAURI) {
          state.desktopMedia = await invoke("server_set_volume", { level, muted: level === 0 });
        }
      }, 65);
    });
  }

  const mobVol = document.getElementById("mob-vol-slider");
  if (mobVol) {
    const endVolDrag = () => {
      isDraggingVol = false;
    };
    mobVol.addEventListener("pointerdown", () => {
      isDraggingVol = true;
    });
    mobVol.addEventListener("pointerup", endVolDrag);
    mobVol.addEventListener("pointercancel", endVolDrag);
    mobVol.addEventListener("change", endVolDrag);
    mobVol.addEventListener("input", (e) => {
      const level = Number(e.target.value);
      lastLocalMediaWriteMs = Date.now();
      state.client.media.volume = level;
      state.client.media.muted = level === 0;
      const lbl = document.getElementById("mob-vol-label");
      if (lbl) lbl.textContent = level === 0 ? "Muted" : `${level}%`;
      const muteBtn = document.getElementById("mob-mute-btn");
      if (muteBtn) muteBtn.innerHTML = level === 0 ? icons.volMute : icons.vol;
      clearTimeout(volDebounce);
      volDebounce = setTimeout(() => {
        if (IS_TAURI) invoke("client_set_volume", { level, muted: level === 0 }).catch(() => {});
      }, 55);
    });
  }

  // Bind preference sliders with live chip updates during drag
  document.querySelectorAll("[data-pref-range]").forEach((el) => {
    el.addEventListener("input", (e) => {
      const key = el.dataset.prefRange;
      const val = Number(e.target.value);
      state.client.preferences[key] = val;
      const chip = document.getElementById(`pref-val-${key}`);
      if (chip) chip.textContent = `${val.toFixed(2)}×`;
    });
    el.addEventListener("change", (e) => {
      const key = el.dataset.prefRange;
      updatePref({ [key]: Number(e.target.value) }, { skipRender: true });
    });
  });

  // Bind manual connect form (Enter/Go key on Android keyboard)
  const manualForm = document.getElementById("manual-connect-form");
  if (manualForm) {
    manualForm.addEventListener("submit", async (e) => {
      e.preventDefault();
      await submitManualConnect();
    });
  }

  // Bind keyboard text relay form
  const kbdForm = document.getElementById("kbd-form");
  if (kbdForm) {
    kbdForm.addEventListener("submit", async (e) => {
      e.preventDefault();
      const input = document.getElementById("kbd-text-input");
      if (!input || !input.value) return;
      const text = input.value;
      const isSecret = state.passwordMode;
      input.value = "";
      haptic(10);
      if (IS_TAURI) {
        await invoke("client_key_text", { text, isSecret });
        if (isSecret) await invoke("client_key_combo", { key: "return", modifiers: [] });
      }
      showToast(isSecret ? "Password sent & cleared" : "Text sent");
    });
  }
}

async function updatePref(patch, opts = {}) {
  const prev = { ...state.client.preferences };
  const next = { ...prev, ...patch };
  state.client.preferences = next;
  applyTheme(next.theme);
  if ("landscape_trackpad" in patch) {
    const turnOn = Boolean(patch.landscape_trackpad && state.client.status === "connected");
    setLandscapeMode(turnOn, { switchToTrackpad: turnOn });
  }
  if ("haptics" in patch && patch.haptics) {
    haptic(12);
  }
  syncWakeLock();
  if (IS_TAURI) {
    try {
      state.client = await invoke("client_update_preferences", { preferences: next });
    } catch (err) {
      state.client.preferences = prev;
      applyTheme(prev.theme);
      syncWakeLock();
      showToast(`Could not save setting: ${err}`);
    }
  }
  if (!opts.skipRender) {
    render();
  }
}

async function submitManualConnect() {
  const raw = document.getElementById("manual-uri-input")?.value?.trim();
  const pin = document.getElementById("manual-pin-input")?.value?.trim() || null;
  if (!raw) {
    showToast("Enter your Mac's IP address first");
    return;
  }
  state.manualModalOpen = false;
  pendingRender = false;
  render();
  if (IS_TAURI) {
    try {
      const lan = getAndroidLanInfo();
      await invoke("client_connect_uri", {
        raw,
        pinOverride: pin,
        clientLanIps: lan.ips.length ? lan.ips : null,
      });
      await refreshClient(true);
    } catch (err) {
      showToast(String(err));
      await refreshClient(true);
    }
  } else {
    state.client.status = "connected";
    state.client.connected_host = { host_name: "MacBook Pro", host: raw, port: 47821, mac_address: "a4:83:e7:2c:9b:10" };
    state.client.dock_apps = DEMO_DOCK;
    render();
  }
}

// =====================================================================
// Delegated Click Events
// =====================================================================

document.addEventListener("click", async (e) => {
  const deskTabBtn = e.target.closest("[data-desk-tab]");
  if (deskTabBtn) {
    state.desktopTab = deskTabBtn.dataset.deskTab;
    if (state.desktopTab === "dock" || state.desktopTab === "media") {
      await refreshDesktopPreviews();
    }
    render();
    return;
  }

  const mobTabBtn = e.target.closest("[data-mob-tab]");
  if (mobTabBtn) {
    haptic(6);
    state.mobileTab = mobTabBtn.dataset.mobTab;
    setLandscapeMode(false);
    state.keyboardOpen = false;
    if (state.mobileTab === "dock" && IS_TAURI) invoke("client_request_dock").catch(() => {});
    if (state.mobileTab === "media" && IS_TAURI) invoke("client_request_media").catch(() => {});
    render();
    return;
  }

  const prefToggle = e.target.closest("[data-pref-toggle]");
  if (prefToggle) {
    haptic(7);
    const key = prefToggle.dataset.prefToggle;
    await updatePref({ [key]: !state.client.preferences[key] });
    return;
  }

  const actEl = e.target.closest("[data-action]");
  if (!actEl) return;
  const action = actEl.dataset.action;

  try {
    switch (action) {
      case "toggle-server":
        if (!IS_TAURI) return;
        state.server = state.server.running ? await invoke("server_stop") : await invoke("server_start");
        render();
        break;
      case "refresh-server":
        await refreshServer();
        break;
      case "refresh-previews":
        await refreshDesktopPreviews();
        showToast("Refreshed");
        break;
      case "copy-uri":
        await navigator.clipboard?.writeText(state.server.deep_link_uri || state.server.pair_uri);
        showToast("Pairing link copied");
        break;
      case "rotate-pin":
        if (!IS_TAURI) return;
        state.server = await invoke("server_rotate_pin");
        showToast("Generated new PIN");
        render();
        break;
      case "pair-approve":
        if (!IS_TAURI) return;
        state.server = await invoke("server_respond_pair", { requestId: actEl.dataset.id, approve: true });
        render();
        break;
      case "pair-reject":
        if (!IS_TAURI) return;
        state.server = await invoke("server_respond_pair", { requestId: actEl.dataset.id, approve: false });
        render();
        break;
      case "disconnect-client":
        if (!IS_TAURI) return;
        state.server = await invoke("server_disconnect_client", { deviceId: actEl.dataset.id });
        render();
        break;
      case "revoke-device":
        if (!IS_TAURI) return;
        state.server = await invoke("server_revoke_device", { deviceId: actEl.dataset.id });
        showToast("Device revoked");
        render();
        break;
      case "open-a11y":
        if (!IS_TAURI) return;
        await invoke("server_request_accessibility");
        await invoke("server_open_accessibility");
        break;
      case "wake-self":
        if (IS_TAURI) await invoke("server_system_action", { action: "wake_display" });
        showToast("Display woken");
        break;
      case "desk-launch":
        if (IS_TAURI) {
          await invoke("server_activate_app", {
            bundleId: actEl.dataset.bundle || null,
            name: actEl.dataset.name,
            path: actEl.dataset.path || null,
          });
        }
        showToast(`Opened ${actEl.dataset.name}`);
        break;
      case "desk-space":
        if (IS_TAURI) await invoke("server_space_action", { action: actEl.dataset.cmd });
        break;
      case "desk-media":
        if (IS_TAURI) {
          state.desktopMedia = await invoke("server_media_action", { action: actEl.dataset.cmd });
          render();
        }
        break;
      case "desk-sys":
        if (IS_TAURI) await invoke("server_system_action", { action: actEl.dataset.cmd });
        showToast("Done");
        break;
      case "toggle-require-pin":
        if (!IS_TAURI) return;
        state.server = await invoke("server_update_settings", { requirePin: !state.server.require_pin });
        render();
        break;
      case "toggle-autostart":
        if (!IS_TAURI) return;
        state.server = await invoke("server_update_settings", { autoStart: !state.server.auto_start });
        render();
        break;
      case "save-server-settings": {
        if (!IS_TAURI) return;
        const hostName = document.getElementById("srv-name-input")?.value?.trim();
        const wsPort = Number(document.getElementById("srv-port-input")?.value);
        state.server = await invoke("server_update_settings", {
          hostName: hostName || null,
          wsPort: Number.isFinite(wsPort) && wsPort >= 1024 ? wsPort : null,
        });
        showToast("Settings saved");
        render();
        break;
      }
      case "clear-devices":
        if (!IS_TAURI) return;
        state.server = await invoke("server_clear_devices");
        showToast("All paired devices removed");
        render();
        break;
      case "toggle-theme": {
        const current = state.mode === "desktop" ? state.server?.theme : state.client.preferences.theme;
        const next = current === "light" ? "dark" : "light";
        applyTheme(next);
        if (state.mode === "desktop" && IS_TAURI && state.server) {
          state.server = await invoke("server_update_settings", { theme: next });
        } else {
          await updatePref({ theme: next });
        }
        render();
        break;
      }
      case "switch-to-remote":
        state.mode = "mobile";
        render();
        discoverMacs();
        break;
      case "switch-to-host":
        state.mode = "desktop";
        render();
        break;

      // Mobile actions
      case "request-local-net": {
        const bridge = getAndroidBridge();
        if (bridge?.requestLocalNetworkPermission) {
          bridge.requestLocalNetworkPermission();
        }
        break;
      }
      case "open-app-settings": {
        const bridge = getAndroidBridge();
        if (bridge?.openAppSettings) {
          bridge.openAppSettings();
        }
        break;
      }
      case "scan-qr": {
        state.manualModalOpen = false;
        pendingRender = false;
        render();
        const bridge = getAndroidBridge();
        if (bridge?.scanQrCode) {
          bridge.scanQrCode();
        } else {
          showToast("In-app camera scanner is available on Android");
        }
        break;
      }
      case "scan-macs":
        await discoverMacs();
        break;
      case "open-manual-modal":
        state.manualModalOpen = true;
        render();
        setTimeout(() => document.getElementById("manual-uri-input")?.focus(), 40);
        break;
      case "close-manual-backdrop":
        if (e.target !== actEl) return;
        state.manualModalOpen = false;
        pendingRender = false;
        render();
        break;
      case "close-manual-modal":
        state.manualModalOpen = false;
        pendingRender = false;
        render();
        break;
      case "server-self-test":
        if (!IS_TAURI) return;
        state.server = await invoke("server_self_test");
        showToast("Self-test completed");
        render();
        break;
      case "copy-server-logs":
        await navigator.clipboard?.writeText(fmtDiagText(state.server?.diag_logs || []));
        showToast("Server logs copied");
        break;
      case "open-log-file":
        if (IS_TAURI) await invoke("server_open_log_file");
        break;
      case "clear-server-logs":
        if (!IS_TAURI) return;
        state.server = await invoke("server_clear_logs");
        showToast("Logs cleared");
        render();
        break;
      case "copy-client-logs":
        await navigator.clipboard?.writeText((state.client?.logs || []).join("\n"));
        showToast("Client logs copied");
        break;
      case "clear-client-logs":
        if (IS_TAURI) await invoke("client_clear_logs");
        state.client.logs = [];
        render();
        break;
      case "fill-usb-ip": {
        const inp = document.getElementById("manual-uri-input");
        if (inp) inp.value = "127.0.0.1:47821";
        showToast("USB mode: run adb reverse tcp:47821 tcp:47821 on Mac");
        break;
      }
      case "probe-manual-host": {
        const raw = document.getElementById("manual-uri-input")?.value?.trim();
        if (!raw) {
          showToast("Enter your Mac's IP first");
          return;
        }
        showToast("Testing connection…");
        if (IS_TAURI) {
          const lan = getAndroidLanInfo();
          const parts = raw.replace(/^https?:\/\/|^ws:\/\//, "").split("/")[0].split(":");
          const probeHost = parts[0];
          const probePort = Number(parts[1]) || 47821;
          const bridge = getAndroidBridge();
          let javaMsg = "";
          if (bridge?.testWifiSocket) {
            try {
              const jr = JSON.parse(bridge.testWifiSocket(probeHost, probePort));
              javaMsg = jr.ok
                ? `Wi-Fi socket OK (${jr.via}, ${jr.elapsedMs}ms)`
                : `Wi-Fi socket FAIL (${jr.via}): ${jr.error}`;
            } catch {}
          }
          try {
            const beacon = await invoke("client_probe_host", {
              raw,
              clientLanIps: lan.ips.length ? lan.ips : null,
            });
            mergeDiscoveredHost({
              host_id: beacon.host_id,
              host_name: beacon.host_name,
              ip: beacon.ip,
              ws_port: beacon.ws_port,
              mac_address: beacon.mac_address,
              broadcast_ip: beacon.broadcast_ip,
              require_pin: beacon.require_pin,
              source: "direct",
              is_saved: false,
            });
            showToast(`Reachable: ${beacon.host_name} (${beacon.ip})${javaMsg ? ` · ${javaMsg}` : ""}`);
          } catch (err) {
            showToast(`${err}${javaMsg ? ` | ${javaMsg}` : ""}`);
          }
        } else {
          showToast(`Reachable (demo): ${raw}`);
        }
        break;
      }
      case "submit-manual-connect":
        await submitManualConnect();
        break;
      case "connect-host": {
        const host = actEl.dataset.host;
        const port = Number(actEl.dataset.port);
        const reqPin = actEl.dataset.reqpin === "1";
        if (reqPin) {
          state.manualModalOpen = true;
          render();
          setTimeout(() => {
            const u = document.getElementById("manual-uri-input");
            if (u) u.value = `${host}:${port}`;
            document.getElementById("manual-pin-input")?.focus();
          }, 40);
          return;
        }
        if (IS_TAURI) {
          const lan = getAndroidLanInfo();
          await invoke("client_connect", {
            host,
            port,
            pin: null,
            hostId: actEl.dataset.id || null,
            hostName: actEl.dataset.name || null,
            macAddress: actEl.dataset.mac || null,
            broadcastIp: actEl.dataset.bcast || null,
            clientLanIps: lan.ips.length ? lan.ips : null,
          });
        } else {
          state.client.status = "connected";
          state.client.connected_host = {
            host_id: actEl.dataset.id,
            host_name: actEl.dataset.name,
            host,
            port,
            mac_address: actEl.dataset.mac,
          };
          state.client.dock_apps = DEMO_DOCK;
          state.client.media = { volume: 62, muted: false, playing: true, title: "Focus Mix", artist: "Now playing", source_app: "Music" };
          render();
        }
        break;
      }
      case "client-disconnect":
        setLandscapeMode(false);
        state.keyboardOpen = false;
        if (IS_TAURI) {
          await invoke("client_disconnect");
        } else {
          state.client.status = "disconnected";
          render();
        }
        break;
      case "forget-host":
        if (IS_TAURI) state.client = await invoke("client_forget_host", { hostId: actEl.dataset.id });
        render();
        break;
      case "wol-host":
        if (IS_TAURI) {
          await invoke("send_wol", { mac: actEl.dataset.mac, broadcastIp: actEl.dataset.bcast || null });
        }
        haptic(14);
        showToast("Magic packet sent");
        break;
      case "mouse-click":
        haptic(8);
        if (IS_TAURI) await invoke("client_mouse_button", { button: actEl.dataset.btn, action: "click" });
        break;
      case "toggle-draglock":
        haptic(10);
        patchDragLockDom(!state.dragLock);
        if (IS_TAURI) {
          await invoke("client_mouse_button", { button: "left", action: state.dragLock ? "down" : "up" });
        }
        activeTrackpad?.setDragLock(state.dragLock);
        break;
      case "toggle-kbd":
        haptic(6);
        state.keyboardOpen = !state.keyboardOpen;
        render();
        if (state.keyboardOpen) setTimeout(() => document.getElementById("kbd-text-input")?.focus(), 40);
        break;
      case "toggle-pwd-mode":
        state.passwordMode = !state.passwordMode;
        render();
        setTimeout(() => document.getElementById("kbd-text-input")?.focus(), 40);
        break;
      case "toggle-landscape":
        setLandscapeMode(!state.landscape, { switchToTrackpad: !state.landscape });
        render();
        break;
      case "show-a11y-tip":
        showToast("On Mac: System Settings → Privacy & Security → Accessibility → enable tliminal");
        break;
      case "toggle-mod": {
        haptic(5);
        const m = actEl.dataset.mod;
        if (state.modifiers.has(m)) state.modifiers.delete(m);
        else state.modifiers.add(m);
        render();
        break;
      }
      case "send-key":
        haptic(6);
        if (IS_TAURI) {
          await invoke("client_key_combo", { key: actEl.dataset.key, modifiers: [...state.modifiers] });
        }
        if (state.modifiers.size > 0) {
          state.modifiers.clear();
          render();
        }
        break;
      case "send-shortcut": {
        haptic(9);
        const mods = (actEl.dataset.mods || "").split(",").filter(Boolean);
        if (IS_TAURI) await invoke("client_key_combo", { key: actEl.dataset.key, modifiers: mods });
        showToast(actEl.textContent.trim());
        break;
      }
      case "client-refresh-dock":
        if (IS_TAURI) await invoke("client_request_dock");
        haptic(6);
        break;
      case "client-launch":
        haptic(10);
        if (IS_TAURI) {
          await invoke("client_activate_app", {
            bundleId: actEl.dataset.bundle || null,
            name: actEl.dataset.name,
            path: actEl.dataset.path || null,
          });
        }
        showToast(`Opened ${actEl.dataset.name}`);
        break;
      case "client-space":
        haptic(10);
        if (IS_TAURI) await invoke("client_space_action", { action: actEl.dataset.cmd });
        break;
      case "client-media": {
        haptic(8);
        const cmd = actEl.dataset.cmd;
        if (cmd === "mute") {
          lastLocalMediaWriteMs = Date.now();
          state.client.media.muted = !state.client.media.muted;
          const lbl = document.getElementById("mob-vol-label");
          if (lbl) lbl.textContent = state.client.media.muted ? "Muted" : `${state.client.media.volume}%`;
          const muteBtn = document.getElementById("mob-mute-btn");
          if (muteBtn) muteBtn.innerHTML = state.client.media.muted ? icons.volMute : icons.vol;
        } else if (cmd === "play_pause") {
          lastLocalMediaWriteMs = Date.now();
          state.client.media.playing = !state.client.media.playing;
          const playBtn = document.getElementById("np-play-btn");
          if (playBtn) playBtn.innerHTML = state.client.media.playing ? icons.pause : icons.play;
        }
        if (IS_TAURI) await invoke("client_media_action", { action: cmd });
        break;
      }
      case "client-sys":
        haptic(10);
        if (IS_TAURI) await invoke("client_system_action", { action: actEl.dataset.cmd });
        showToast("Sent");
        break;
    }
  } catch (err) {
    showToast(String(err));
  }
});

// =====================================================================
// Boot
// =====================================================================

async function boot() {
  if (IS_TAURI) {
    state.platform = await invoke("get_platform");
    if (previewMode === "mobile" || previewMode === "tablet") {
      state.mode = "mobile";
    } else if (previewMode === "desktop") {
      state.mode = "desktop";
    } else {
      state.mode = state.platform === "android" || state.platform === "ios" ? "mobile" : "desktop";
    }

    if (listen) {
      if (state.mode === "desktop") {
        await listen("server-state-changed", () => refreshServer());
      }
      await listen("client-state-changed", () => refreshClient());
    }

    if (state.mode === "desktop") {
      await Promise.all([refreshServer(), refreshClient(), refreshDesktopPreviews()]);
    } else {
      await refreshClient(true);
    }

    const bridge = getAndroidBridge();
    if (bridge?.getDeviceName) {
      const name = bridge.getDeviceName();
      if (name) {
        await invoke("client_set_device_name", { deviceName: name }).catch(() => {});
        await refreshClient();
      }
    }
    const initialDeepLink = bridge?.consumePendingDeepLink?.();
    if (initialDeepLink) {
      await handleIncomingPairUri(initialDeepLink);
    } else if (state.mode === "mobile" && state.client.status !== "connected") {
      discoverMacs();
    }
  } else {
    // Browser preview mode (no Tauri runtime)
    state.mode = previewMode === "mobile" || previewMode === "tablet" ? "mobile" : "desktop";
    state.desktopDock = DEMO_DOCK;
    state.server = {
      running: true,
      host_id: "mac-demo",
      host_name: "MacBook Pro",
      ws_port: 47821,
      pairing_pin: "482910",
      require_pin: false,
      auto_start: true,
      theme: "dark",
      network: {
        host_name: "MacBook Pro",
        os_version: "macOS 15",
        ip: "192.168.1.42",
        netmask: "255.255.255.0",
        broadcast_ip: "192.168.1.255",
        mac_address: "a4:83:e7:2c:9b:10",
        interface: "en0",
      },
      pair_uri: "tliminal://pair?host=192.168.1.42&port=47821&pin=482910",
      qr_svg: DEMO_QR,
      accessibility_granted: true,
      paired_devices: [
        { device_id: "p1", device_name: "Pixel 9 Pro", platform: "android", auth_token: "", paired_at_ms: 0, last_seen_ms: 0 },
      ],
      clients: [
        { device_id: "p1", device_name: "Pixel 9 Pro", platform: "android", remote_addr: "192.168.1.77", rtt_ms: 2, connected_at_ms: 0 },
      ],
      pending_pairs: [],
      activity: [
        { id: "1", ts_ms: Date.now() - 12000, kind: "connect", message: "Pixel 9 Pro connected" },
        { id: "2", ts_ms: Date.now() - 60000, kind: "system", message: "Listening on LAN port 47821" },
      ],
      error: null,
    };
    state.client.saved_hosts = [
      { host_id: "mac-1", host_name: "MacBook Pro", host: "192.168.1.42", port: 47821, mac_address: "a4:83:e7:2c:9b:10", broadcast_ip: "192.168.1.255" },
    ];
    if (previewState === "connected") {
      state.client.status = "connected";
      state.client.connected_host = state.client.saved_hosts[0];
      state.client.rtt_ms = 2;
      state.client.dock_apps = DEMO_DOCK;
      state.client.media = { volume: 62, muted: false, playing: true, title: "Focus Mix", artist: "Now playing", source_app: "Music" };
    } else if (state.mode === "mobile") {
      state.discovered = [
        { host_id: "mac-1", host_name: "MacBook Pro", ip: "192.168.1.42", ws_port: 47821, mac_address: "a4:83:e7:2c:9b:10", require_pin: false, source: "bonjour", is_saved: true },
        { host_id: "mac-2", host_name: "Studio Mac mini", ip: "192.168.1.88", ws_port: 47821, mac_address: "f0:18:98:41:22:09", require_pin: true, source: "lan", is_saved: false },
      ];
    }
    const tabParam = params.get("tab");
    if (tabParam) {
      if (state.mode === "desktop") state.desktopTab = tabParam;
      else state.mobileTab = tabParam;
    }
    render();
  }
}

window.addEventListener("resize", () => {
  const isTablet = window.innerWidth >= 720 || previewMode === "tablet";
  if (state.mode === "mobile" && state.client.status === "connected" && isTablet !== lastIsTablet) {
    lastIsTablet = isTablet;
    render();
  }
});

window.addEventListener("DOMContentLoaded", boot);
