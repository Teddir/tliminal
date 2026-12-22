//! Single shared wire protocol for tliminal.
//!
//! Both the macOS host daemon (`server.rs`) and the Android/LAN client (`client.rs`)
//! compile against this exact module, so desktop and phone can never disagree about
//! message schemas or binary frame layouts.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const PROTOCOL_VERSION: u8 = 1;
pub const DEFAULT_WS_PORT: u16 = 47821;
pub const DISCOVERY_UDP_PORT: u16 = 47822;
pub const ANNOUNCE_UDP_PORT: u16 = 47823;
pub const DISCOVERY_PROBE: &[u8] = b"TLIMINAL_DISCOVER_V1";
pub const MDNS_SERVICE_TYPE: &str = "_tliminal._tcp.local.";

// High-frequency binary frames (little-endian, 9 bytes fixed length)
// Zero JSON allocation on the 120 Hz trackpad & scroll hot path.
pub const BIN_POINTER_MOVE: u8 = 0x01; // [0x01, dx: f32, dy: f32]
pub const BIN_SCROLL: u8 = 0x02;       // [0x02, dx: f32, dy: f32]
pub const BIN_PING: u8 = 0x03;         // [0x03, ts_ms: u64]
pub const BIN_PONG: u8 = 0x04;         // [0x04, ts_ms: u64]

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinaryFrame {
    PointerMove { dx: f32, dy: f32 },
    Scroll { dx: f32, dy: f32 },
    Ping { ts: u64 },
    Pong { ts: u64 },
}

pub fn encode_pointer_move(dx: f32, dy: f32) -> [u8; 9] {
    let mut buf = [0u8; 9];
    buf[0] = BIN_POINTER_MOVE;
    buf[1..5].copy_from_slice(&dx.to_le_bytes());
    buf[5..9].copy_from_slice(&dy.to_le_bytes());
    buf
}

pub fn encode_scroll(dx: f32, dy: f32) -> [u8; 9] {
    let mut buf = [0u8; 9];
    buf[0] = BIN_SCROLL;
    buf[1..5].copy_from_slice(&dx.to_le_bytes());
    buf[5..9].copy_from_slice(&dy.to_le_bytes());
    buf
}

pub fn encode_ping(ts: u64) -> [u8; 9] {
    let mut buf = [0u8; 9];
    buf[0] = BIN_PING;
    buf[1..9].copy_from_slice(&ts.to_le_bytes());
    buf
}

pub fn encode_pong(ts: u64) -> [u8; 9] {
    let mut buf = [0u8; 9];
    buf[0] = BIN_PONG;
    buf[1..9].copy_from_slice(&ts.to_le_bytes());
    buf
}

pub fn decode_binary_frame(bytes: &[u8]) -> Option<BinaryFrame> {
    if bytes.len() != 9 {
        return None;
    }
    match bytes[0] {
        BIN_POINTER_MOVE => {
            let dx = f32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
            let dy = f32::from_le_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]);
            if !dx.is_finite() || !dy.is_finite() {
                return None;
            }
            Some(BinaryFrame::PointerMove { dx, dy })
        }
        BIN_SCROLL => {
            let dx = f32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
            let dy = f32::from_le_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]);
            if !dx.is_finite() || !dy.is_finite() {
                return None;
            }
            Some(BinaryFrame::Scroll { dx, dy })
        }
        BIN_PING => {
            let ts = u64::from_le_bytes([
                bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7], bytes[8],
            ]);
            Some(BinaryFrame::Ping { ts })
        }
        BIN_PONG => {
            let ts = u64::from_le_bytes([
                bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7], bytes[8],
            ]);
            Some(BinaryFrame::Pong { ts })
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MouseBtn {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ButtonAction {
    Down,
    Up,
    Click,
    DoubleClick,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    Cmd,
    Ctrl,
    Alt,
    Shift,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SpaceCmd {
    Prev,
    Next,
    MissionControl,
    AppExpose,
    Desktop,
    Launchpad,
    Spotlight,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MediaCmd {
    PlayPause,
    Next,
    Prev,
    Mute,
    VolumeUp,
    VolumeDown,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SystemCmd {
    WakeDisplay,
    SleepDisplay,
    LockScreen,
    BrightnessUp,
    BrightnessDown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Hello {
        v: u8,
        device_id: String,
        device_name: String,
        platform: String,
        #[serde(default)]
        token: Option<String>,
        #[serde(default)]
        pin: Option<String>,
    },
    Ping {
        ts: u64,
    },
    PointerMove {
        dx: f32,
        dy: f32,
    },
    MouseButton {
        button: MouseBtn,
        action: ButtonAction,
    },
    Scroll {
        dx: f32,
        dy: f32,
        #[serde(default)]
        smooth: bool,
    },
    KeyText {
        text: String,
        #[serde(default)]
        is_secret: bool,
    },
    KeyCombo {
        key: String,
        #[serde(default)]
        modifiers: Vec<Modifier>,
    },
    KeyEvent {
        key: String,
        #[serde(default)]
        modifiers: Vec<Modifier>,
        down: bool,
    },
    DockListRequest,
    DockActivate {
        #[serde(default)]
        bundle_id: Option<String>,
        name: String,
        #[serde(default)]
        path: Option<String>,
    },
    SpaceAction {
        action: SpaceCmd,
    },
    MediaRequest,
    MediaAction {
        action: MediaCmd,
    },
    SetVolume {
        level: u8,
        #[serde(default)]
        muted: Option<bool>,
    },
    SystemAction {
        action: SystemCmd,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Welcome {
        v: u8,
        host_id: String,
        host_name: String,
        os_version: String,
        ws_port: u16,
        mac_address: Option<String>,
        broadcast_ip: Option<String>,
        accessibility_granted: bool,
        auth_token: Option<String>,
        paired: bool,
        server_time_ms: u64,
    },
    PairPending {
        host_id: String,
        host_name: String,
        message: String,
    },
    PairResult {
        approved: bool,
        auth_token: Option<String>,
        reason: Option<String>,
        host_id: String,
        host_name: String,
        mac_address: Option<String>,
        broadcast_ip: Option<String>,
        accessibility_granted: bool,
    },
    Pong {
        ts: u64,
    },
    DockList {
        apps: Vec<DockApp>,
    },
    MediaState {
        state: NowPlaying,
    },
    Status {
        accessibility_granted: bool,
        server_time_ms: u64,
    },
    Error {
        code: String,
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DockApp {
    pub name: String,
    pub bundle_id: Option<String>,
    pub path: Option<String>,
    pub running: bool,
    pub monogram: String,
    pub accent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NowPlaying {
    pub volume: u8,
    pub muted: bool,
    pub playing: bool,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub source_app: Option<String>,
    pub duration_sec: Option<f64>,
    pub position_sec: Option<f64>,
}

impl Default for NowPlaying {
    fn default() -> Self {
        Self {
            volume: 50,
            muted: false,
            playing: false,
            title: None,
            artist: None,
            album: None,
            source_app: None,
            duration_sec: None,
            position_sec: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryBeacon {
    pub v: u8,
    pub host_id: String,
    pub host_name: String,
    pub ip: String,
    pub ws_port: u16,
    pub mac_address: Option<String>,
    pub broadcast_ip: Option<String>,
    pub require_pin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredHost {
    pub host_id: String,
    pub host_name: String,
    pub ip: String,
    pub ws_port: u16,
    pub mac_address: Option<String>,
    pub broadcast_ip: Option<String>,
    pub require_pin: bool,
    pub source: String,
    pub is_saved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedDevice {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub auth_token: String,
    pub paired_at_ms: u64,
    pub last_seen_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectedClientInfo {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub remote_addr: String,
    pub rtt_ms: Option<u64>,
    pub connected_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingPairRequest {
    pub request_id: String,
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub remote_addr: String,
    pub requested_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkInfo {
    pub host_name: String,
    pub os_version: String,
    pub ip: String,
    pub netmask: Option<String>,
    pub broadcast_ip: Option<String>,
    pub mac_address: Option<String>,
    pub interface: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairUriPayload {
    pub host: String,
    pub port: u16,
    pub pin: Option<String>,
    pub host_id: Option<String>,
    pub host_name: Option<String>,
    pub mac_address: Option<String>,
    pub broadcast_ip: Option<String>,
}

pub fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(val) = u8::from_str_radix(
                std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""),
                16,
            ) {
                out.push(val);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn format_pair_query(
    host: &str,
    port: u16,
    pin: &str,
    host_id: &str,
    host_name: &str,
    mac_address: Option<&str>,
    broadcast_ip: Option<&str>,
) -> String {
    let mut params = vec![
        format!("host={}", percent_encode(host)),
        format!("port={}", port),
        format!("pin={}", percent_encode(pin)),
        format!("id={}", percent_encode(host_id)),
        format!("name={}", percent_encode(host_name)),
    ];
    if let Some(mac) = mac_address {
        params.push(format!("mac={}", percent_encode(mac)));
    }
    if let Some(bcast) = broadcast_ip {
        params.push(format!("bcast={}", percent_encode(bcast)));
    }
    params.join("&")
}

pub fn format_pair_uri(
    host: &str,
    port: u16,
    pin: &str,
    host_id: &str,
    host_name: &str,
    mac_address: Option<&str>,
    broadcast_ip: Option<&str>,
) -> String {
    format!(
        "tliminal://pair?{}",
        format_pair_query(host, port, pin, host_id, host_name, mac_address, broadcast_ip)
    )
}

/// Universal HTTP pairing URL recognized by every Android/iOS camera scanner.
/// Opening it on a phone serves a tiny launcher page on the Mac that immediately
/// redirects into the tliminal APK via `intent://pair?...` and `tliminal://pair?...`.
pub fn format_http_pair_url(
    host: &str,
    port: u16,
    pin: &str,
    host_id: &str,
    host_name: &str,
    mac_address: Option<&str>,
    broadcast_ip: Option<&str>,
) -> String {
    format!(
        "http://{}:{}/pair?{}",
        host,
        port,
        format_pair_query(host, port, pin, host_id, host_name, mac_address, broadcast_ip)
    )
}

pub fn parse_pair_query(query: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_lowercase(), percent_decode(v));
        }
    }
    map
}

fn parse_pair_payload_from_query(query: &str, fallback_host: Option<&str>, fallback_port: Option<u16>) -> Result<PairUriPayload, String> {
    let map = parse_pair_query(query);
    let host = map
        .get("host")
        .cloned()
        .filter(|s| !s.is_empty())
        .or_else(|| fallback_host.map(|s| s.to_string()).filter(|s| !s.is_empty()))
        .ok_or_else(|| "Pairing link missing host address".to_string())?;
    let port = map
        .get("port")
        .and_then(|p| p.parse::<u16>().ok())
        .or(fallback_port)
        .unwrap_or(DEFAULT_WS_PORT);
    Ok(PairUriPayload {
        host,
        port,
        pin: map.get("pin").cloned().filter(|s| !s.is_empty()),
        host_id: map.get("id").cloned().filter(|s| !s.is_empty()),
        host_name: map.get("name").cloned().filter(|s| !s.is_empty()),
        mac_address: map.get("mac").cloned().filter(|s| !s.is_empty()),
        broadcast_ip: map.get("bcast").cloned().filter(|s| !s.is_empty()),
    })
}

pub fn parse_pair_uri(raw: &str) -> Result<PairUriPayload, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Empty pairing link or address".to_string());
    }

    // 1. Custom deep-link scheme: tliminal://pair?...
    if let Some(rest) = trimmed.strip_prefix("tliminal://") {
        let query = rest
            .split_once('?')
            .map(|(_, q)| q.split('#').next().unwrap_or(q))
            .ok_or_else(|| "Invalid tliminal:// link (missing parameters)".to_string())?;
        return parse_pair_payload_from_query(query, None, None);
    }

    // 2. Android intent:// URI: intent://pair?...#Intent;scheme=tliminal;...
    if let Some(rest) = trimmed.strip_prefix("intent://") {
        let before_fragment = rest.split('#').next().unwrap_or(rest);
        let query = before_fragment
            .split_once('?')
            .map(|(_, q)| q)
            .ok_or_else(|| "Invalid intent:// link (missing parameters)".to_string())?;
        return parse_pair_payload_from_query(query, None, None);
    }

    // 3. Universal HTTP(S) launcher URL: http://host:port/pair?host=...&port=...&pin=...
    if let Some(rest) = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
    {
        let before_fragment = rest.split('#').next().unwrap_or(rest);
        let (path_part, query_opt) = match before_fragment.split_once('?') {
            Some((p, q)) => (p, Some(q)),
            None => (before_fragment, None),
        };
        let authority = path_part.split('/').next().unwrap_or(path_part);
        let (fb_host, fb_port) = if let Some((h, p)) = authority.rsplit_once(':') {
            (Some(h), p.parse::<u16>().ok())
        } else {
            (Some(authority), Some(DEFAULT_WS_PORT))
        };
        if let Some(query) = query_opt {
            return parse_pair_payload_from_query(query, fb_host, fb_port);
        }
        let host = fb_host
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Host address cannot be empty".to_string())?;
        return Ok(PairUriPayload {
            host: host.to_string(),
            port: fb_port.unwrap_or(DEFAULT_WS_PORT),
            pin: None,
            host_id: None,
            host_name: None,
            mac_address: None,
            broadcast_ip: None,
        });
    }

    // 4. WebSocket URI or plain host[:port]
    let stripped = trimmed
        .strip_prefix("ws://")
        .or_else(|| trimmed.strip_prefix("wss://"))
        .unwrap_or(trimmed);
    let authority = stripped.split('/').next().unwrap_or(stripped);
    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        let parsed = p
            .parse::<u16>()
            .map_err(|_| format!("Invalid port: {p}"))?;
        (h.to_string(), parsed)
    } else {
        (authority.to_string(), DEFAULT_WS_PORT)
    };
    if host.is_empty() {
        return Err("Host address cannot be empty".to_string());
    }
    Ok(PairUriPayload {
        host,
        port,
        pin: None,
        host_id: None,
        host_name: None,
        mac_address: None,
        broadcast_ip: None,
    })
}

/// Parses a MAC address (`aa:bb:cc:dd:ee:ff` or `aa-bb-cc-dd-ee-ff`) into 6 bytes.
pub fn parse_mac_bytes(mac: &str) -> Result<[u8; 6], String> {
    let cleaned = mac.trim().replace('-', ":");
    let parts: Vec<&str> = cleaned.split(':').collect();
    if parts.len() != 6 {
        return Err(format!("Invalid MAC address '{mac}': expected 6 hex octets"));
    }
    let mut out = [0u8; 6];
    for (idx, part) in parts.iter().enumerate() {
        out[idx] = u8::from_str_radix(part, 16)
            .map_err(|_| format!("Invalid hex octet '{part}' in MAC address '{mac}'"))?;
    }
    Ok(out)
}

/// Builds a standard 102-byte Wake-on-LAN magic packet (`6 * 0xFF` + `16 * MAC`).
pub fn build_wol_packet(mac: &str) -> Result<[u8; 102], String> {
    let mac_bytes = parse_mac_bytes(mac)?;
    let mut packet = [0xFFu8; 102];
    for i in 0..16 {
        let start = 6 + i * 6;
        packet[start..start + 6].copy_from_slice(&mac_bytes);
    }
    Ok(packet)
}

/// Deterministic monogram (1–2 chars) and palette accent from the tliminal palette.
pub fn app_monogram_and_accent(name: &str) -> (String, String) {
    let lower = name.to_lowercase();
    let (mono, accent) = match lower.as_str() {
        "finder" => ("F", "#c2f4ff"),
        "safari" => ("S", "#c2f4ff"),
        "mail" => ("@", "#c2f4ff"),
        "messages" => ("M", "#b1ffc2"),
        "notes" => ("N", "#ffffff"),
        "music" => ("♪", "#c6c0ff"),
        "spotify" => ("◉", "#b1ffc2"),
        "terminal" | "iterm" | "iterm2" | "ghostty" | "warp" => (">_", "#000000"),
        "visual studio code" | "code" | "cursor" | "zed" => ("<>", "#c2f4ff"),
        "slack" => ("#", "#c6c0ff"),
        "linear" => ("L", "#c6c0ff"),
        "figma" => ("F", "#ffffff"),
        "discord" => ("D", "#c6c0ff"),
        "chrome" | "google chrome" | "arc" | "firefox" | "brave browser" => ("◎", "#c2f4ff"),
        "photos" => ("✿", "#b1ffc2"),
        "calendar" => ("31", "#ffffff"),
        "system settings" | "system preferences" => ("⚙", "#c2f4ff"),
        "app store" => ("A", "#c2f4ff"),
        "reminders" => ("✓", "#b1ffc2"),
        "preview" => ("P", "#ffffff"),
        "xcode" => ("X", "#c2f4ff"),
        _ => {
            let initial = name
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "?".to_string());
            let palette = ["#c2f4ff", "#c6c0ff", "#b1ffc2", "#ffffff"];
            let hash: usize = name.bytes().fold(0usize, |acc, b| acc.wrapping_add(b as usize));
            return (initial, palette[hash % palette.len()].to_string());
        }
    };
    (mono.to_string(), accent.to_string())
}

pub fn generate_pin() -> String {
    let bytes = uuid::Uuid::new_v4().into_bytes();
    let num = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) % 1_000_000;
    format!("{:06}", num)
}

pub fn generate_token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_pointer_round_trip() {
        let frame = encode_pointer_move(12.5, -3.25);
        assert_eq!(frame.len(), 9);
        assert_eq!(
            decode_binary_frame(&frame),
            Some(BinaryFrame::PointerMove {
                dx: 12.5,
                dy: -3.25
            })
        );
    }

    #[test]
    fn binary_scroll_and_ping_round_trip() {
        let scroll = encode_scroll(-4.0, 22.5);
        assert_eq!(
            decode_binary_frame(&scroll),
            Some(BinaryFrame::Scroll {
                dx: -4.0,
                dy: 22.5
            })
        );
        let ping = encode_ping(123_456_789);
        assert_eq!(
            decode_binary_frame(&ping),
            Some(BinaryFrame::Ping { ts: 123_456_789 })
        );
        let pong = encode_pong(987_654_321);
        assert_eq!(
            decode_binary_frame(&pong),
            Some(BinaryFrame::Pong { ts: 987_654_321 })
        );
        assert_eq!(decode_binary_frame(&[0x01, 0x02]), None);
    }

    #[test]
    fn pair_uri_round_trip() {
        let uri = format_pair_uri(
            "192.168.1.42",
            47821,
            "482910",
            "host-1",
            "MacBook Pro",
            Some("aa:bb:cc:dd:ee:ff"),
            Some("192.168.1.255"),
        );
        let parsed = parse_pair_uri(&uri).unwrap();
        assert_eq!(parsed.host, "192.168.1.42");
        assert_eq!(parsed.port, 47821);
        assert_eq!(parsed.pin.as_deref(), Some("482910"));
        assert_eq!(parsed.host_name.as_deref(), Some("MacBook Pro"));
        assert_eq!(parsed.mac_address.as_deref(), Some("aa:bb:cc:dd:ee:ff"));
        assert_eq!(parsed.broadcast_ip.as_deref(), Some("192.168.1.255"));
    }

    #[test]
    fn pair_uri_plain_host_and_port() {
        let parsed = parse_pair_uri("10.0.0.15:48000").unwrap();
        assert_eq!(parsed.host, "10.0.0.15");
        assert_eq!(parsed.port, 48000);
        let default_port = parse_pair_uri("10.0.0.15").unwrap();
        assert_eq!(default_port.port, DEFAULT_WS_PORT);
    }

    #[test]
    fn pair_uri_http_and_intent_formats() {
        let http_url = format_http_pair_url(
            "192.168.0.86",
            47821,
            "857443",
            "host-abc",
            "mac’s MacBook Pro",
            Some("3c:06:30:01:61:7f"),
            Some("192.168.0.255"),
        );
        let parsed_http = parse_pair_uri(&http_url).unwrap();
        assert_eq!(parsed_http.host, "192.168.0.86");
        assert_eq!(parsed_http.port, 47821);
        assert_eq!(parsed_http.pin.as_deref(), Some("857443"));
        assert_eq!(parsed_http.host_name.as_deref(), Some("mac’s MacBook Pro"));

        let intent = "intent://pair?host=192.168.0.86&port=47821&pin=123456#Intent;scheme=tliminal;package=com.tliminal.app;end";
        let parsed_intent = parse_pair_uri(intent).unwrap();
        assert_eq!(parsed_intent.host, "192.168.0.86");
        assert_eq!(parsed_intent.pin.as_deref(), Some("123456"));
    }

    #[test]
    fn wol_magic_packet_layout() {
        let pkt = build_wol_packet("AA:BB:CC:DD:EE:FF").unwrap();
        assert_eq!(&pkt[0..6], &[0xFF; 6]);
        for i in 0..16 {
            let start = 6 + i * 6;
            assert_eq!(&pkt[start..start + 6], &[0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]);
        }
        assert!(build_wol_packet("invalid").is_err());
    }
}
