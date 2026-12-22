<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="112" height="112" alt="tliminal icon" />

# tliminal

### Your Mac's pointer, entangled with your phone.

**Free, open-source, LAN-only remote trackpad, keyboard, dock, media & Wake-on-LAN controller for macOS — built with Tauri v2 & Rust.**

*No accounts. No cloud. No telemetry. No ads.*

<p>
  <a href="https://github.com/Teddir/tliminal/stargazers"><img src="https://img.shields.io/github/stars/Teddir/tliminal?style=for-the-badge&color=b1ffc2&labelColor=000000" alt="GitHub stars" /></a>
  <a href="https://tauri.app"><img src="https://img.shields.io/badge/Tauri-v2-c2f4ff?style=for-the-badge&labelColor=000000" alt="Tauri v2" /></a>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-2024-c6c0ff?style=for-the-badge&labelColor=000000" alt="Rust" /></a>
  <img src="https://img.shields.io/badge/macOS-Host-ffffff?style=for-the-badge&labelColor=000000" alt="macOS Host" />
  <img src="https://img.shields.io/badge/Android-Remote-b1ffc2?style=for-the-badge&labelColor=000000" alt="Android Remote" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-ffffff?style=for-the-badge&labelColor=000000" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/LAN--Only-Zero%20Cloud-c2f4ff?style=for-the-badge&labelColor=000000" alt="LAN-Only" />
</p>

<p>
  <a href="#-three-steps-zero-friction">Quick Flow</a> ·
  <a href="#-features">Features</a> ·
  <a href="#-architecture--wire-protocol">Architecture</a> ·
  <a href="#-run--build">Build</a> ·
  <a href="#-troubleshooting">Troubleshooting</a> ·
  <a href="#-roadmap">Roadmap</a> ·
  <a href="#-inspiration--credits">Credits</a>
</p>

</div>

---

> **Inspired by [`gabrieldonadel/entangle`](https://github.com/gabrieldonadel/entangle)** — huge thanks to [@gabrieldonadel](https://github.com/gabrieldonadel) for the original concept, simplicity, and quiet product philosophy.
> **tliminal** reimagines that idea from scratch in **Tauri v2 + Rust** with an **Android-first remote**, a single shared Rust wire protocol, fixed **9-byte binary WebSocket frames** for 120 Hz pointer feel, built-in LAN packet diagnostics, and Android 17 Local Network support.

---

## Why tliminal?

Turn the Android phone or tablet already in your pocket into a **wireless MacBook trackpad, keyboard, Dock launcher, media remote, and Wake-on-LAN trigger** — all directly over your local Wi-Fi or hotspot.

- **Sub-frame pointer latency** — Pointer moves and two-finger scrolls travel as **9-byte little-endian binary frames** over `TCP_NODELAY` WebSockets (zero JSON allocation on the hot path).
- **Works when the internet doesn't** — Unplug the WAN cable or use a phone hotspot. If your devices share a subnet (or USB `adb reverse`), `tliminal` keeps working.
- **Actually private** — No sign-up, no relay servers, no analytics. Password relay clears immediately and is never logged.
- **Built-in diagnostics** — Most LAN remotes leave you guessing when Wi-Fi breaks. `tliminal` ships a real-time **Logs** tab showing incoming TCP sockets, UDP probes, `/health`, `/pair` hits, and WebSocket upgrades on your Mac.
- **Single source of truth** — Desktop host and Android remote compile the exact same Rust protocol module ([`protocol.rs`](src-tauri/src/protocol.rs)), so client and server can never drift out of sync.

---

## ⚡ Three Steps. Zero Friction.

| Step | What happens |
| :--- | :--- |
| **1. Install on both** | Launch `tliminal` on your Mac and open the APK on your Android phone or tablet. |
| **2. Pair in seconds** | Auto-discovery finds your Mac via **Bonjour/mDNS** + **UDP broadcast**. Tap to pair, scan the offline rounded **QR code** (in-app or camera), or enter a 6-digit PIN. |
| **3. Move, click, scroll** | Drag to move, tap to click, two-finger drag to scroll, hold-drag like a Mac trackpad, launch Dock apps, or control media from the couch. |

---

## ✨ Features

| Feature | What you get |
| :--- | :--- |
| 🖱 **120 Hz Trackpad** | Full-bleed gesture surface with velocity acceleration, tap-to-click, double-tap hold-to-drag, two-finger smooth pixel scroll, two-finger right-click, three-finger Space/Mission Control swipes, drag lock, and optional **landscape mode**. |
| ⌨️ **Keyboard & Password Relay** | Type Unicode text straight to your Mac with sticky modifiers (`⌘ ⌥ ⌃ ⇧`), arrows, quick shortcuts (`⌘C`, `⌘V`, `⌘W`, `⌘Q`, `⌘Space`, `⌃⌘Q`), and a **masked password mode** that clears immediately and is never logged. |
| 🚀 **Dock & Spaces** | Reads your real macOS Dock (`com.apple.dock.plist`) and live running state via `lsappinfo`. Tap any app to bring it to front, or jump across Spaces and Mission Control. |
| 🎵 **Media & Volume** | Real-time volume slider, mute, Play/Pause, Next, Previous, and Now Playing metadata (`Music` / `Spotify` via `osascript` with `NSEvent` media key fallback — volume & mute work even without Accessibility). |
| 💤 **Wake Display & Wake-on-LAN** | Wake a sleeping Mac display (`caffeinate -u`), sleep display, lock screen, or send a **102-byte UDP Wake-on-LAN magic packet** to saved Macs. |
| 📡 **Smart Auto-Discovery** | Combines **Bonjour/mDNS** (`_tliminal._tcp.local.`), **UDP discovery probes** (`:47822`), **UDP announce beacons** (`:47823`), subnet-bound HTTP `/health` sweep, and an **offline QR code** + smart `/pair` launcher link. |
| 🔒 **LAN-Only Security** | Zero cloud, zero accounts, zero telemetry. Per-device persistent pairing tokens, optional 6-digit PIN enforcement, instant disconnect/revoke, and **live Accessibility status alerts** pushed to the phone. |
| 🩺 **Live Packet Diagnostics** | Desktop **Logs** tab tracks `TCP In`, `UDP Probes`, `/health`, `/pair QR`, `WS OK`, and errors in real time, with one-click self-test, log export, and `server.log`. |
| 📱 **Android & Tablet Ready** | Phone portrait, tablet split-view (`trackpad + dock`), native Android `VibratorManager` haptics, `FLAG_KEEP_SCREEN_ON`, `SCREEN_ORIENTATION_SENSOR_LANDSCAPE`, in-app ZXing QR scanner, and **Android 17 `ACCESS_LOCAL_NETWORK`** runtime permission flow. |
| 🔌 **USB Fallback** | Router blocking peer-to-peer Wi-Fi (AP Isolation)? Run `adb reverse tcp:47821 tcp:47821` and connect to `127.0.0.1:47821`. |

---

## 🧭 Architecture & Wire Protocol

```mermaid
flowchart LR
    subgraph Phone["Android Phone / Tablet (Tauri v2 + Rust)"]
        UI["120 Hz Gesture UI<br/>(RAF-coalesced events)"]
        Bridge["AndroidBridge (Kotlin)<br/>NsdManager · ZXing QR · Haptics<br/>WakeLock · Orientation · MulticastLock"]
        Client["client.rs<br/>tokio-tungstenite (TCP_NODELAY)"]
    end

    subgraph LAN["Local Wi-Fi / Hotspot / USB adb reverse"]
        WS["TCP :47821<br/>WebSocket + /health + /pair"]
        UDP["UDP :47822 / :47823<br/>Discovery & Announce"]
        MDNS["mDNS / Bonjour<br/>_tliminal._tcp.local."]
        WOL["UDP Broadcast<br/>102-byte WoL Magic Packet"]
    end

    subgraph Mac["macOS Host Daemon (Tauri v2 + Rust)"]
        Server["server.rs<br/>Pairing · Tokens · Diagnostics"]
        MacOS["macos.rs<br/>CoreGraphics · AppKit · osascript<br/>Dock plist · lsappinfo · caffeinate"]
    end

    UI --> Client
    Bridge <--> UI
    Client <-->|"9-byte binary frames<br/>+ JSON v1 control"| WS
    Client <--> UDP
    Bridge <--> MDNS
    Client -.-> WOL
    WS <--> Server
    UDP <--> Server
    MDNS <--> Server
    Server --> MacOS
```

### Hot-Path Binary Frame Format (Fixed 9 Bytes, Little-Endian)

High-frequency gestures bypass JSON entirely — every frame is exactly **9 bytes** (defined once in [`src-tauri/src/protocol.rs`](src-tauri/src/protocol.rs)):

| Opcode | Name | Layout | Purpose |
| :---: | :--- | :--- | :--- |
| `0x01` | `PointerMove` | `[0x01, dx: f32, dy: f32]` | Coalesced relative cursor delta |
| `0x02` | `Scroll` | `[0x02, dx: f32, dy: f32]` | Smooth two-finger pixel scroll |
| `0x03` | `Ping` | `[0x03, ts_ms: u64]` | Client RTT probe |
| `0x04` | `Pong` | `[0x04, ts_ms: u64]` | Server RTT echo |

Control events (pairing, clicks, keyboard relay, Dock enumeration, Media state, Accessibility status) use versioned JSON (`v: 1`) over the same WebSocket connection.

---

## 🔄 How It Relates to entangle

| | [`entangle`](https://github.com/gabrieldonadel/entangle) (the inspiration) | `tliminal` (this repo) |
| :--- | :--- | :--- |
| **Stack** | React Native macOS + Expo | **Tauri v2 + Rust** + vanilla Web UI |
| **Primary mobile focus** | iPhone / iPad | **Android phone & tablet first** |
| **Shared protocol** | `@entangle/protocol` (TypeScript) | [`protocol.rs`](src-tauri/src/protocol.rs) (Rust, 9-byte binary hot path) |
| **Discovery & pairing** | Bonjour / mDNS | Bonjour/mDNS + UDP probe/beacon + `/pair` QR + PIN + USB fallback |
| **Network debugging** | Minimal | Built-in desktop **Logs** tab & packet counters |

If you're looking for the original React Native + iOS/iPadOS experience, definitely check out **[gabrieldonadel/entangle](https://github.com/gabrieldonadel/entangle)** and give it a star too! ⭐

---

## 🚀 Run & Build

### Prerequisites

- **Rust** stable toolchain (`edition 2024`) + `aarch64-linux-android` target for Android
- **Tauri CLI v2** (`cargo-tauri`)
- **macOS** (host app uses native CoreGraphics/AppKit APIs)
- **Android SDK + NDK 28 + JDK 17** (for building the APK)

### 1. Run the Test Suite

```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

Covers binary frame round-trips, pairing URI parsing (`tliminal://`, `intent://`, `http://`, `ws://`, plain IP), Wake-on-LAN packet layout, SVG QR generation, and end-to-end LAN pairing/ping/revoke flows.

### 2. Build & Run on macOS

```bash
# Development mode
cargo tauri dev

# Debug .app bundle
cargo tauri build --debug --bundles app

# Optimized release .app / .dmg
cargo tauri build
```

> **First-run permission:** Grant **Accessibility** in **System Settings → Privacy & Security → Accessibility** so your phone can move the cursor, click, scroll, type, and switch Spaces.

### 3. Build for Android (Phone & Tablet)

```bash
JAVA_HOME=$(/usr/libexec/java_home -v 17) \
NDK_HOME="$HOME/Library/Android/sdk/ndk/28.0.12433566" \
cargo tauri android build --debug --apk --target aarch64
```

The APK is output to:

```text
src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
```

Install directly onto a connected device:

```bash
adb install -r src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
```

---

## 🩺 Troubleshooting

| Symptom | Fix |
| :--- | :--- |
| **Android 17+ times out on Wi-Fi / Hotspot** | Tap **Allow Access** on the **Local Network** prompt (Android 17 enforces `ACCESS_LOCAL_NETWORK` for LAN/Hotspot TCP & UDP). |
| **Connected, but cursor/scroll/keys don't move** | Re-enable **tliminal** in **System Settings → Privacy & Security → Accessibility**. *(Ad-hoc debug rebuilds reset macOS TCC trust — the phone displays a lavender banner whenever Accessibility is OFF.)* |
| **Router AP Isolation blocks discovery** | Switch to a phone hotspot, or connect via USB: `adb reverse tcp:47821 tcp:47821`, then tap **IP → USB** (`127.0.0.1:47821`). |
| **Packets not arriving?** | Open the **Logs** tab on your Mac, run **Self Test**, and verify `TCP In` / `UDP Probes` counters increment when scanning from your phone. Logs are also written to `~/Library/Application Support/com.tliminal.app/server.log`. |
| **VPN / Tailscale interfering** | Temporarily disable active VPN routing on either device if local LAN traffic is being captured. |

---

## 🎨 Design System

Super-rounded squircles and matte charcoal surfaces built around five high-contrast swatches:

| Swatch | Hex | Role |
| :--- | :--- | :--- |
| **Ink Black** | `#000000` | Trackpad surface, active dark cards, primary CTAs |
| **Electric Cyan** | `#c2f4ff` | Trackpad accent, active discovery states, toggles |
| **Soft Lavender** | `#c6c0ff` | Dock/Spaces, pairing prompts, Accessibility alerts |
| **Mint Pulse** | `#b1ffc2` | Live connection badges, volume deck, QR scan CTA |
| **Paper White** | `#ffffff` | Floating navigation pill, pairing tray, light cards |
| **Matte Charcoal** | `#28292e` | Default canvas backdrop |

**Typography:** CSS prioritizes `'Banana Grotesk'` (commercial typeface by MNKY Type — not bundled; if you own a local license it is picked up automatically) and falls back cleanly to offline bundled **Plus Jakarta Sans** (SIL Open Font License).

---

## 🗂 Project Structure

```text
tliminal/
├── src/                          # Adaptive frontend (desktop host + mobile/tablet remote)
│   ├── index.html
│   ├── styles.css                # Design tokens, dark/light themes, safe-area mobile UI
│   ├── main.js                   # Host dashboard, discovery, in-place connected DOM updates
│   ├── trackpad.js               # 120 Hz RAF-coalesced multi-touch gesture engine
│   ├── icons.js                  # Crisp inline SVG icon set
│   └── assets/                   # Brand icon + bundled Plus Jakarta Sans font (OFL)
└── src-tauri/
    ├── src/protocol.rs           # Shared JSON v1 + 9-byte binary protocol + WoL + URI parser
    ├── src/server.rs             # macOS host daemon (:47821 WS, :47822 UDP, mDNS, logs)
    ├── src/client.rs             # Cross-platform LAN client (subnet-bound TCP, discovery)
    ├── src/macos.rs              # Native CoreGraphics/AppKit FFI, Dock plist, osascript
    ├── src/qr.rs                 # Offline rounded-module SVG QR generator
    ├── src/lib.rs                # Tauri commands, system tray & lifecycle hooks
    ├── tests/lan_e2e.rs          # End-to-end LAN pairing, ping & revoke tests
    └── gen/android/              # Android project, ZXing QR, NsdManager & native bridge
```

---

## 🗺 Roadmap

- [x] 120 Hz binary trackpad, smooth two-finger scroll, drag lock & landscape mode
- [x] Keyboard relay with sticky modifiers, shortcuts & secret password mode
- [x] Bonjour/mDNS + UDP auto-discovery, QR pairing & PIN / tap-to-approve auth
- [x] Dock enumeration, app activation & Spaces / Mission Control
- [x] Media volume, mute, playback controls & Now Playing metadata
- [x] Wake Display (`caffeinate`) & Wake-on-LAN magic packets
- [x] Android 17 `ACCESS_LOCAL_NETWORK`, native haptics/wake-lock/orientation & USB fallback
- [x] Real-time desktop connection diagnostics & `server.log`
- [ ] Signed & notarized macOS `.dmg` + prebuilt GitHub Releases APK
- [ ] iOS / iPadOS remote build
- [ ] Windows & Linux host daemons
- [ ] Custom gesture mappings & configurable shortcuts
- [ ] Wear OS quick-actions tile

---

## 🤝 Contributing

Contributions, bug reports, and ideas are very welcome!

1. Fork the repo and create a branch (`git checkout -b feat/your-idea`)
2. Make your changes and run `cargo test --manifest-path src-tauri/Cargo.toml`
3. Open a Pull Request describing what you improved and how you tested it

If **tliminal** made your couch setup a little nicer, consider leaving a **⭐ star** on [`Teddir/tliminal`](https://github.com/Teddir/tliminal) — it helps more people discover open-source LAN-first tools!

---

## 🙏 Inspiration & Credits

- **[entangle](https://github.com/gabrieldonadel/entangle)** by [@gabrieldonadel](https://github.com/gabrieldonadel) — original inspiration for turning a phone into a quiet, account-free, LAN-only Mac trackpad and remote.
- **[Tauri v2](https://tauri.app)** & **Rust** — lightweight native cross-platform runtime and shared protocol core.
- **[Plus Jakarta Sans](https://github.com/tokotype/PlusJakartaSans)** (Tokotype, SIL OFL) — bundled geometric grotesk fallback typeface.
- **[ZXing Android Embedded](https://github.com/journeyapps/zxing-android-embedded)** — offline in-app QR scanning on Android.

---

## 📄 License

Distributed under the **[MIT License](LICENSE)** — © 2026 Teddir.

<div align="center">
  <br />
  <sub>Built for quiet, fast, local-first setups. <strong>No cloud required.</strong></sub>
</div>
