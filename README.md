# tliminal

Your Mac's pointer, entangled with your phone — built with **Tauri v2 + Rust**.

Zero accounts, zero cloud, zero telemetry. Every gesture travels over your local Wi-Fi as a compact **9-byte binary WebSocket frame** on the 120 Hz trackpad hot path, with Bonjour/mDNS and UDP LAN auto-discovery.

## Features

- **120 Hz Trackpad**: Coalesced pointer deltas (`[0x01, dx: f32, dy: f32]`), tap-to-click, double-tap hold-to-drag, two-finger smooth pixel scroll, two-finger right-click, three-finger space/Mission Control swipes, and optional drag lock.
- **Keyboard & Password Relay**: Unicode typing, sticky modifiers (`⌘ ⌥ ⌃ ⇧`), arrows, quick shortcuts (`⌘C`, `⌘V`, `⌘W`, `⌘Q`, `⌘Space`, `⌃⌘Q`), and a masked password mode that clears immediately and is never logged.
- **Dock & Spaces**: Reads your real macOS Dock (`com.apple.dock.plist`) + running state via `lsappinfo`, launches/activates apps, and switches Spaces / Mission Control.
- **Media & Volume**: System volume slider, mute, Play/Pause, Next, Previous via native `NSEvent` media keys, plus Now Playing metadata when Music or Spotify is running.
- **Wake Display & Wake-on-LAN**: `caffeinate -u` display wake, sleep display, lock screen, and 102-byte UDP Wake-on-LAN magic packets using the Mac's saved MAC & broadcast address.
- **LAN-Only Pairing**: Auto-discovery via Bonjour/mDNS (`_tliminal._tcp.local.`) + UDP LAN beacon responder (`:47822`), offline rounded QR code pairing (`tliminal://pair?...`), 6-digit PIN, or one-tap desktop approval with persistent per-device tokens.
- **Adaptive UI**: Styled directly from the attached Banana Grotesk palette sheet (`#000000`, `#c2f4ff`, `#c6c0ff`, `#b1ffc2`, `#ffffff` on matte charcoal `#28292e`), with phone portrait, tablet split, and full-bleed landscape trackpad layouts. Uses licensed local `Banana Grotesk` if installed, falling back seamlessly to bundled offline `Plus Jakarta Sans` (OFL).

## Project Structure

- `src-tauri/src/protocol.rs` — Single shared wire protocol (JSON messages + 9-byte binary frames + pair URI parser + Wake-on-LAN packet builder) compiled into both desktop and Android.
- `src-tauri/src/macos.rs` — Native macOS CoreGraphics/AppKit FFI (pointer, click/drag, scroll, keyboard/unicode, hardware media keys), Accessibility check, Dock plist reader, `osascript` volume/now-playing, `caffeinate` wake, and LAN/MAC inspection.
- `src-tauri/src/server.rs` — Desktop host daemon (`TCP_NODELAY` WebSocket server on `:47821`, `mdns-sd` Bonjour advertiser, UDP discovery responder on `:47822`, pairing approval & persistent token store).
- `src-tauri/src/client.rs` — Cross-platform Android/LAN client (`tokio-tungstenite` with `TCP_NODELAY`, `mdns-sd` + UDP broadcast discovery, binary ping/pong RTT, Wake-on-LAN magic packets).
- `src-tauri/src/qr.rs` — Offline rounded-module SVG QR code generator.
- `src/` — Adaptive frontend (`index.html`, `styles.css`, `main.js`, `trackpad.js`, `icons.js`) + bundled font and brand icon.
- `src-tauri/gen/android/` — Tauri v2 Android project with LAN/Wi-Fi multicast/vibrate permissions, `tliminal://pair` deep link, and `WifiManager.MulticastLock` in `MainActivity.kt`.

## Run & Build

### Prerequisites
- Rust (with `aarch64-linux-android` target for Android)
- `cargo-tauri` CLI v2
- Android SDK + NDK 28 + JDK 17 (for Android builds)

### Tests
```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

### macOS Desktop
```bash
cargo tauri dev
# Build debug .app bundle:
cargo tauri build --debug --bundles app
# Build release .app/.dmg:
cargo tauri build
```
On first run, grant **Accessibility** permission in **System Settings → Privacy & Security → Accessibility** so your phone can control the cursor, scrolling, keyboard, and spaces.

### Android Phone & Tablet
```bash
JAVA_HOME=$(/usr/libexec/java_home -v 17) \
NDK_HOME="$HOME/Library/Android/sdk/ndk/28.0.12433566" \
cargo tauri android build --debug --apk --target aarch64
```
The built APK is written to:
`src-tauri/gen/android/app/build/outputs/apk/universal/debug/` (or `arm64/debug/`).

## Notes on Banana Grotesk
`Banana Grotesk` is a commercial typeface from MNKY Type and is not bundled directly. CSS declares `'Banana Grotesk'` first so any licensed copy installed locally (or placed as a `@font-face`) takes precedence automatically, while offline bundled **Plus Jakarta Sans** (SIL OFL) provides crisp geometric grotesk rendering out of the box.
