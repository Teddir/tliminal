//! LAN-only WebSocket host daemon, Bonjour/mDNS advertiser, UDP discovery
//! responder, and persistent pairing manager for macOS desktop.

use crate::protocol::{
    decode_binary_frame, encode_pong, format_http_pair_url, format_pair_query, format_pair_uri,
    generate_pin, generate_token, now_ms, BinaryFrame, ClientMessage, ConnectedClientInfo,
    DiscoveryBeacon, DockApp, NetworkInfo, NowPlaying, PairedDevice, PendingPairRequest,
    ServerMessage, ANNOUNCE_UDP_PORT, DEFAULT_WS_PORT, DISCOVERY_PROBE, DISCOVERY_UDP_PORT,
    MDNS_SERVICE_TYPE, PROTOCOL_VERSION,
};
use crate::qr::generate_qr_svg;
use futures_util::{SinkExt, StreamExt};
use mdns_sd::{ServiceDaemon, ServiceInfo};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, oneshot, watch, Mutex, RwLock};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

#[cfg(target_os = "macos")]
use crate::macos;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostConfig {
    pub host_id: String,
    pub host_name: String,
    pub ws_port: u16,
    pub pairing_pin: String,
    pub require_pin: bool,
    pub auto_start: bool,
    pub theme: String,
    pub paired_devices: Vec<PairedDevice>,
}

impl HostConfig {
    fn new_default(host_name: String) -> Self {
        Self {
            host_id: Uuid::new_v4().to_string(),
            host_name,
            ws_port: DEFAULT_WS_PORT,
            pairing_pin: generate_pin(),
            require_pin: false,
            auto_start: true,
            theme: "dark".to_string(),
            paired_devices: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityItem {
    pub id: String,
    pub ts_ms: u64,
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagLogEntry {
    pub id: String,
    pub ts_ms: u64,
    pub level: String, // "info" | "ok" | "warn" | "err"
    pub kind: String,  // "tcp" | "udp" | "http" | "ws" | "mdns" | "pair" | "net" | "sys"
    pub src: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiagCounters {
    pub tcp_accepted: u64,
    pub http_health: u64,
    pub http_pair: u64,
    pub ws_upgrades: u64,
    pub ws_hellos: u64,
    pub udp_probes: u64,
    pub udp_announces: u64,
    pub errors: u64,
    pub last_packet_src: Option<String>,
    pub last_packet_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostSnapshot {
    pub running: bool,
    pub host_id: String,
    pub host_name: String,
    pub ws_port: u16,
    pub pairing_pin: String,
    pub require_pin: bool,
    pub auto_start: bool,
    pub theme: String,
    pub network: NetworkInfo,
    pub pair_uri: String,
    pub deep_link_uri: String,
    pub qr_svg: String,
    pub accessibility_granted: bool,
    pub paired_devices: Vec<PairedDevice>,
    pub clients: Vec<ConnectedClientInfo>,
    pub pending_pairs: Vec<PendingPairRequest>,
    pub activity: Vec<ActivityItem>,
    pub diag_logs: Vec<DiagLogEntry>,
    pub diag: DiagCounters,
    pub log_path: String,
    pub error: Option<String>,
}

struct ConnectedEntry {
    info: ConnectedClientInfo,
    tx: mpsc::UnboundedSender<Message>,
}

struct PendingEntry {
    info: PendingPairRequest,
    respond: oneshot::Sender<bool>,
}

pub struct HostServer {
    state_path: PathBuf,
    log_path: PathBuf,
    config: RwLock<HostConfig>,
    running: AtomicBool,
    last_error: RwLock<Option<String>>,
    clients: RwLock<HashMap<String, ConnectedEntry>>,
    pending_pairs: RwLock<HashMap<String, PendingEntry>>,
    activity: RwLock<VecDeque<ActivityItem>>,
    diag_logs: RwLock<VecDeque<DiagLogEntry>>,
    tcp_accepted: AtomicU64,
    http_health: AtomicU64,
    http_pair: AtomicU64,
    ws_upgrades: AtomicU64,
    ws_hellos: AtomicU64,
    udp_probes: AtomicU64,
    udp_announces: AtomicU64,
    diag_errors: AtomicU64,
    last_packet_info: RwLock<(Option<String>, Option<u64>)>,
    shutdown_tx: Mutex<Option<watch::Sender<bool>>>,
    mdns_handle: Mutex<Option<(ServiceDaemon, String)>>,
    on_change: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
}

fn platform_network_info() -> NetworkInfo {
    #[cfg(target_os = "macos")]
    {
        macos::network_info()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let ip = std::net::UdpSocket::bind("0.0.0.0:0")
            .and_then(|s| {
                s.connect("192.0.2.1:80")?;
                s.local_addr()
            })
            .map(|a| a.ip().to_string())
            .unwrap_or_else(|_| "127.0.0.1".to_string());
        NetworkInfo {
            host_name: std::env::var("HOSTNAME").unwrap_or_else(|_| "Desktop".to_string()),
            os_version: std::env::consts::OS.to_string(),
            ip,
            netmask: None,
            broadcast_ip: None,
            mac_address: None,
            interface: None,
        }
    }
}

pub fn check_accessibility(prompt: bool) -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::check_accessibility(prompt)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = prompt;
        true
    }
}

pub fn open_accessibility_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::open_accessibility_settings()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

pub fn get_dock_apps() -> Vec<DockApp> {
    #[cfg(target_os = "macos")]
    {
        macos::list_dock_apps()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

pub fn get_now_playing() -> NowPlaying {
    #[cfg(target_os = "macos")]
    {
        macos::get_now_playing()
    }
    #[cfg(not(target_os = "macos"))]
    {
        NowPlaying::default()
    }
}

impl HostServer {
    pub fn new(app_data_dir: PathBuf) -> Arc<Self> {
        let state_path = app_data_dir.join("host_state.json");
        let log_path = app_data_dir.join("server.log");
        let net = platform_network_info();
        let config = if let Ok(raw) = std::fs::read_to_string(&state_path) {
            serde_json::from_str::<HostConfig>(&raw)
                .unwrap_or_else(|_| HostConfig::new_default(net.host_name.clone()))
        } else {
            let cfg = HostConfig::new_default(net.host_name.clone());
            if let Some(parent) = state_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(&cfg) {
                let _ = std::fs::write(&state_path, json);
            }
            cfg
        };

        Arc::new(Self {
            state_path,
            log_path,
            config: RwLock::new(config),
            running: AtomicBool::new(false),
            last_error: RwLock::new(None),
            clients: RwLock::new(HashMap::new()),
            pending_pairs: RwLock::new(HashMap::new()),
            activity: RwLock::new(VecDeque::with_capacity(48)),
            diag_logs: RwLock::new(VecDeque::with_capacity(220)),
            tcp_accepted: AtomicU64::new(0),
            http_health: AtomicU64::new(0),
            http_pair: AtomicU64::new(0),
            ws_upgrades: AtomicU64::new(0),
            ws_hellos: AtomicU64::new(0),
            udp_probes: AtomicU64::new(0),
            udp_announces: AtomicU64::new(0),
            diag_errors: AtomicU64::new(0),
            last_packet_info: RwLock::new((None, None)),
            shutdown_tx: Mutex::new(None),
            mdns_handle: Mutex::new(None),
            on_change: RwLock::new(None),
        })
    }

    pub async fn set_change_listener(&self, listener: Arc<dyn Fn() + Send + Sync>) {
        *self.on_change.write().await = Some(listener);
    }

    async fn notify_change(&self) {
        let cb = self.on_change.read().await.clone();
        if let Some(f) = cb {
            f();
        }
    }

    async fn persist_config(&self) {
        let cfg = self.config.read().await.clone();
        if let Some(parent) = self.state_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&cfg) {
            let _ = std::fs::write(&self.state_path, json);
        }
    }

    fn append_log_file(&self, entry: &DiagLogEntry) {
        if let Some(parent) = self.log_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(meta) = std::fs::metadata(&self.log_path) {
            if meta.len() > 1_000_000 {
                let _ = std::fs::write(&self.log_path, b"--- log rotated ---\n");
            }
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
        {
            let src_part = entry
                .src
                .as_deref()
                .map(|s| format!(" [{s}]"))
                .unwrap_or_default();
            let _ = writeln!(
                f,
                "{} {} {}{} {}",
                entry.ts_ms,
                entry.level.to_ascii_uppercase(),
                entry.kind.to_ascii_uppercase(),
                src_part,
                entry.message
            );
        }
    }

    async fn push_log(
        &self,
        level: &str,
        kind: &str,
        src: Option<String>,
        message: String,
        notify: bool,
    ) {
        if level == "err" {
            self.diag_errors.fetch_add(1, Ordering::Relaxed);
        }
        let entry = DiagLogEntry {
            id: Uuid::new_v4().to_string(),
            ts_ms: now_ms(),
            level: level.to_string(),
            kind: kind.to_string(),
            src,
            message,
        };
        self.append_log_file(&entry);
        {
            let mut logs = self.diag_logs.write().await;
            logs.push_front(entry);
            while logs.len() > 200 {
                logs.pop_back();
            }
        }
        if notify {
            self.notify_change().await;
        }
    }

    async fn record_packet_src(&self, src: &str) {
        *self.last_packet_info.write().await = (Some(src.to_string()), Some(now_ms()));
    }

    pub async fn clear_logs(&self) {
        self.diag_logs.write().await.clear();
        self.tcp_accepted.store(0, Ordering::Relaxed);
        self.http_health.store(0, Ordering::Relaxed);
        self.http_pair.store(0, Ordering::Relaxed);
        self.ws_upgrades.store(0, Ordering::Relaxed);
        self.ws_hellos.store(0, Ordering::Relaxed);
        self.udp_probes.store(0, Ordering::Relaxed);
        self.udp_announces.store(0, Ordering::Relaxed);
        self.diag_errors.store(0, Ordering::Relaxed);
        *self.last_packet_info.write().await = (None, None);
        let _ = std::fs::write(&self.log_path, b"");
        self.push_log("info", "sys", None, "Logs cleared".to_string(), true)
            .await;
    }

    pub fn log_file_path(&self) -> PathBuf {
        self.log_path.clone()
    }

    pub async fn self_test(&self) -> Result<String, String> {
        let cfg = self.config.read().await.clone();
        let net = platform_network_info();
        let target = format!("{}:{}", net.ip, cfg.ws_port);
        let start = std::time::Instant::now();
        match tokio::time::timeout(
            std::time::Duration::from_secs(2),
            TcpStream::connect(&target),
        )
        .await
        {
            Ok(Ok(mut s)) => {
                let req = format!(
                    "GET /health HTTP/1.1\r\nHost: {target}\r\nConnection: close\r\n\r\n"
                );
                let _ = s.write_all(req.as_bytes()).await;
                let mut buf = [0u8; 512];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let ms = start.elapsed().as_millis();
                if n > 0 && String::from_utf8_lossy(&buf[..n]).contains("200 OK") {
                    let msg = format!("Self-test OK: http://{target}/health responded in {ms}ms");
                    self.push_log("ok", "sys", Some(net.ip), msg.clone(), true)
                        .await;
                    Ok(msg)
                } else {
                    let msg = format!("Self-test failed: unexpected response from {target}");
                    self.push_log("err", "sys", Some(net.ip), msg.clone(), true)
                        .await;
                    Err(msg)
                }
            }
            Ok(Err(e)) => {
                let msg = format!("Self-test TCP connect to {target} failed: {e}");
                self.push_log("err", "sys", Some(net.ip), msg.clone(), true)
                    .await;
                Err(msg)
            }
            Err(_) => {
                let msg = format!("Self-test TCP connect to {target} timed out");
                self.push_log("err", "sys", Some(net.ip), msg.clone(), true)
                    .await;
                Err(msg)
            }
        }
    }

    async fn push_activity(&self, kind: &str, message: String) {
        let level = if kind == "error" { "err" } else { "info" };
        self.push_log(level, kind, None, message.clone(), false)
            .await;
        {
            let mut log = self.activity.write().await;
            log.push_front(ActivityItem {
                id: Uuid::new_v4().to_string(),
                ts_ms: now_ms(),
                kind: kind.to_string(),
                message,
            });
            while log.len() > 36 {
                log.pop_back();
            }
        }
        self.notify_change().await;
    }

    pub async fn is_auto_start(&self) -> bool {
        self.config.read().await.auto_start
    }

    pub async fn snapshot(&self) -> HostSnapshot {
        let cfg = self.config.read().await.clone();
        let net = platform_network_info();
        let pair_uri = format_http_pair_url(
            &net.ip,
            cfg.ws_port,
            &cfg.pairing_pin,
            &cfg.host_id,
            &cfg.host_name,
            net.mac_address.as_deref(),
            net.broadcast_ip.as_deref(),
        );
        let deep_link_uri = format_pair_uri(
            &net.ip,
            cfg.ws_port,
            &cfg.pairing_pin,
            &cfg.host_id,
            &cfg.host_name,
            net.mac_address.as_deref(),
            net.broadcast_ip.as_deref(),
        );
        let qr_svg = generate_qr_svg(&pair_uri).unwrap_or_default();
        let clients = self
            .clients
            .read()
            .await
            .values()
            .map(|e| e.info.clone())
            .collect();
        let pending_pairs = self
            .pending_pairs
            .read()
            .await
            .values()
            .map(|e| e.info.clone())
            .collect();
        let activity = self.activity.read().await.iter().cloned().collect();
        let diag_logs = self.diag_logs.read().await.iter().cloned().collect();
        let (last_packet_src, last_packet_ms) = self.last_packet_info.read().await.clone();
        let diag = DiagCounters {
            tcp_accepted: self.tcp_accepted.load(Ordering::Relaxed),
            http_health: self.http_health.load(Ordering::Relaxed),
            http_pair: self.http_pair.load(Ordering::Relaxed),
            ws_upgrades: self.ws_upgrades.load(Ordering::Relaxed),
            ws_hellos: self.ws_hellos.load(Ordering::Relaxed),
            udp_probes: self.udp_probes.load(Ordering::Relaxed),
            udp_announces: self.udp_announces.load(Ordering::Relaxed),
            errors: self.diag_errors.load(Ordering::Relaxed),
            last_packet_src,
            last_packet_ms,
        };
        let error = self.last_error.read().await.clone();

        HostSnapshot {
            running: self.running.load(Ordering::Relaxed),
            host_id: cfg.host_id,
            host_name: cfg.host_name,
            ws_port: cfg.ws_port,
            pairing_pin: cfg.pairing_pin,
            require_pin: cfg.require_pin,
            auto_start: cfg.auto_start,
            theme: cfg.theme,
            network: net,
            pair_uri,
            deep_link_uri,
            qr_svg,
            accessibility_granted: check_accessibility(false),
            paired_devices: cfg.paired_devices,
            clients,
            pending_pairs,
            activity,
            diag_logs,
            diag,
            log_path: self.log_path.to_string_lossy().to_string(),
            error,
        }
    }

    pub async fn start(self: &Arc<Self>) -> Result<(), String> {
        if self.running.load(Ordering::Relaxed) {
            return Ok(());
        }
        let cfg = self.config.read().await.clone();
        let bind_addr = format!("0.0.0.0:{}", cfg.ws_port);
        let listener = match TcpListener::bind(&bind_addr).await {
            Ok(l) => l,
            Err(e) => {
                let msg = format!("Could not bind {bind_addr}: {e}");
                *self.last_error.write().await = Some(msg.clone());
                self.push_log("err", "tcp", None, msg.clone(), true).await;
                return Err(msg);
            }
        };
        let net_start = platform_network_info();
        self.push_log(
            "ok",
            "sys",
            Some(net_start.ip.clone()),
            format!(
                "TCP bound {bind_addr} (iface={}, bcast={})",
                net_start.interface.as_deref().unwrap_or("?"),
                net_start.broadcast_ip.as_deref().unwrap_or("?")
            ),
            false,
        )
        .await;

        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        *self.shutdown_tx.lock().await = Some(shutdown_tx);
        *self.last_error.write().await = None;
        self.running.store(true, Ordering::Relaxed);

        // Register Bonjour / mDNS service
        self.register_mdns(&cfg).await;

        // Spawn UDP LAN discovery responder (resilient fallback on Android Wi-Fi)
        let udp_server = Arc::clone(self);
        let mut udp_shutdown = shutdown_rx.clone();
        tokio::spawn(async move {
            udp_server.run_udp_discovery(&mut udp_shutdown).await;
        });

        // Spawn live IP-change watcher + periodic LAN beacon announcer (every 2.5s)
        // Ensures QR code, mDNS, and Nearby Macs update automatically when switching Wi-Fi ↔ Hotspot!
        let watch_server = Arc::clone(self);
        let mut watch_shutdown = shutdown_rx.clone();
        tokio::spawn(async move {
            watch_server.run_network_watcher(&mut watch_shutdown).await;
        });

        // Spawn WebSocket accept loop
        let ws_server = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, addr)) => {
                                let _ = stream.set_nodelay(true);
                                let srv = Arc::clone(&ws_server);
                                tokio::spawn(async move {
                                    srv.handle_connection(stream, addr).await;
                                });
                            }
                            Err(e) => {
                                ws_server
                                    .push_activity("error", format!("Accept error: {e}"))
                                    .await;
                                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                            }
                        }
                    }
                }
            }
        });

        self.push_activity(
            "system",
            format!("Listening on LAN port {}", cfg.ws_port),
        )
        .await;
        Ok(())
    }

    pub async fn stop(&self) {
        if let Some(tx) = self.shutdown_tx.lock().await.take() {
            let _ = tx.send(true);
        }
        self.running.store(false, Ordering::Relaxed);

        // Unregister mDNS
        if let Some((daemon, fullname)) = self.mdns_handle.lock().await.take() {
            let _ = daemon.unregister(&fullname);
            let _ = daemon.shutdown();
        }

        // Disconnect active clients
        let clients: Vec<ConnectedEntry> = self.clients.write().await.drain().map(|(_, v)| v).collect();
        for c in clients {
            let _ = c.tx.send(Message::Close(None));
        }

        // Reject pending pairs
        let pending: Vec<PendingEntry> = self
            .pending_pairs
            .write()
            .await
            .drain()
            .map(|(_, v)| v)
            .collect();
        for p in pending {
            let _ = p.respond.send(false);
        }

        self.push_activity("system", "Server paused".to_string()).await;
    }

    async fn register_mdns(&self, cfg: &HostConfig) {
        // Clean up any existing handle
        if let Some((daemon, fullname)) = self.mdns_handle.lock().await.take() {
            let _ = daemon.unregister(&fullname);
            let _ = daemon.shutdown();
        }
        let net = platform_network_info();
        let Ok(daemon) = ServiceDaemon::new() else {
            return;
        };
        let clean_instance = cfg
            .host_name
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-' || *c == ' ')
            .collect::<String>()
            .trim()
            .to_string();
        let instance_name = if clean_instance.is_empty() {
            format!("tliminal-{}", &cfg.host_id[..6.min(cfg.host_id.len())])
        } else {
            clean_instance
        };
        let host_label = format!(
            "{}.local.",
            instance_name.to_lowercase().replace(' ', "-")
        );

        let mut props = vec![
            ("v".to_string(), PROTOCOL_VERSION.to_string()),
            ("id".to_string(), cfg.host_id.clone()),
            ("name".to_string(), cfg.host_name.clone()),
            ("ip".to_string(), net.ip.clone()),
            ("pin".to_string(), if cfg.require_pin { "1" } else { "0" }.to_string()),
        ];
        if let Some(mac) = net.mac_address {
            props.push(("mac".to_string(), mac));
        }
        if let Some(bcast) = net.broadcast_ip {
            props.push(("bcast".to_string(), bcast));
        }

        // Register ONLY the real LAN IPv4 address (do NOT call enable_addr_auto(),
        // which pollutes mDNS with 127.0.0.1 loopback & fe80:: link-local addresses
        // and causes Android clients to dial themselves).
        match ServiceInfo::new(
            MDNS_SERVICE_TYPE,
            &instance_name,
            &host_label,
            net.ip.as_str(),
            cfg.ws_port,
            props.as_slice(),
        ) {
            Ok(info) => {
                let fullname = info.get_fullname().to_string();
                match daemon.register(info) {
                    Ok(()) => {
                        *self.mdns_handle.lock().await = Some((daemon, fullname.clone()));
                        self.push_log(
                            "ok",
                            "mdns",
                            Some(net.ip.clone()),
                            format!("Registered Bonjour {fullname} -> {}:{}", net.ip, cfg.ws_port),
                            true,
                        )
                        .await;
                    }
                    Err(e) => {
                        let _ = daemon.shutdown();
                        self.push_activity("error", format!("Bonjour register failed: {e}"))
                            .await;
                    }
                }
            }
            Err(e) => {
                let _ = daemon.shutdown();
                self.push_activity("error", format!("Bonjour info error: {e}"))
                    .await;
            }
        }
    }

    async fn run_network_watcher(self: &Arc<Self>, shutdown: &mut watch::Receiver<bool>) {
        let mut last_ip = platform_network_info().ip;
        let mut last_a11y = check_accessibility(false);
        let mut interval = tokio::time::interval(std::time::Duration::from_millis(2200));
        // Bind one reusable UDP announcer socket
        let announcer = match UdpSocket::bind("0.0.0.0:0").await {
            Ok(s) => {
                let _ = s.set_broadcast(true);
                Some(s)
            }
            Err(e) => {
                self.push_log("err", "udp", None, format!("Announcer bind failed: {e}"), true)
                    .await;
                None
            }
        };

        loop {
            tokio::select! {
                _ = shutdown.changed() => {
                    if *shutdown.borrow() {
                        break;
                    }
                }
                _ = interval.tick() => {
                    let net = platform_network_info();
                    let cfg = self.config.read().await.clone();

                    // Re-register mDNS & refresh desktop QR immediately if Mac IP changed
                    if !net.ip.is_empty() && net.ip != last_ip {
                        last_ip = net.ip.clone();
                        self.register_mdns(&cfg).await;
                        self.push_activity("system", format!("Network changed: {}", net.ip))
                            .await;
                    }

                    // Push live Accessibility status updates to connected phones
                    let a11y_now = check_accessibility(false);
                    if a11y_now != last_a11y {
                        last_a11y = a11y_now;
                        self.push_log(
                            if a11y_now { "ok" } else { "warn" },
                            "sys",
                            None,
                            if a11y_now {
                                "Accessibility permission granted — pointer & keys active".to_string()
                            } else {
                                "Accessibility permission missing — enable tliminal in System Settings".to_string()
                            },
                            true,
                        )
                        .await;
                        if let Ok(text) = serde_json::to_string(&ServerMessage::Status {
                            accessibility_granted: a11y_now,
                            server_time_ms: now_ms(),
                        }) {
                            let clients = self.clients.read().await;
                            for entry in clients.values() {
                                let _ = entry.tx.send(Message::Text(text.clone().into()));
                            }
                        }
                    }

                    // Proactively announce presence to any listening phones on LAN/Hotspot
                    if let Some(ref sock) = announcer {
                        let beacon = DiscoveryBeacon {
                            v: PROTOCOL_VERSION,
                            host_id: cfg.host_id,
                            host_name: cfg.host_name,
                            ip: net.ip.clone(),
                            ws_port: cfg.ws_port,
                            mac_address: net.mac_address,
                            broadcast_ip: net.broadcast_ip.clone(),
                            require_pin: cfg.require_pin,
                        };
                        if let Ok(json) = serde_json::to_vec(&beacon) {
                            let r1 = sock
                                .send_to(&json, ("255.255.255.255", ANNOUNCE_UDP_PORT))
                                .await;
                            let r2 = if let Some(ref bc) = net.broadcast_ip {
                                Some(sock.send_to(&json, (bc.as_str(), ANNOUNCE_UDP_PORT)).await)
                            } else {
                                None
                            };
                            self.udp_announces.fetch_add(1, Ordering::Relaxed);
                            if let Err(e) = r1 {
                                self.push_log(
                                    "warn",
                                    "udp",
                                    None,
                                    format!("Announce 255.255.255.255:{ANNOUNCE_UDP_PORT} err: {e}"),
                                    false,
                                )
                                .await;
                            }
                            if let Some(Err(e)) = r2 {
                                self.push_log(
                                    "warn",
                                    "udp",
                                    net.broadcast_ip.clone(),
                                    format!("Announce subnet:{ANNOUNCE_UDP_PORT} err: {e}"),
                                    false,
                                )
                                .await;
                            }
                        }
                    }
                }
            }
        }
    }

    async fn run_udp_discovery(self: &Arc<Self>, shutdown: &mut watch::Receiver<bool>) {
        let socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_UDP_PORT)).await {
            Ok(s) => s,
            Err(e) => {
                self.push_log(
                    "err",
                    "udp",
                    None,
                    format!("UDP :{DISCOVERY_UDP_PORT} bind failed: {e}"),
                    true,
                )
                .await;
                return;
            }
        };
        let _ = socket.set_broadcast(true);
        self.push_log(
            "ok",
            "udp",
            None,
            format!("UDP discovery listening on 0.0.0.0:{DISCOVERY_UDP_PORT}"),
            true,
        )
        .await;
        let mut buf = [0u8; 512];

        loop {
            tokio::select! {
                _ = shutdown.changed() => {
                    if *shutdown.borrow() {
                        break;
                    }
                }
                recv = socket.recv_from(&mut buf) => {
                    let (len, src) = match recv {
                        Ok(pair) => pair,
                        Err(e) => {
                            self.push_log("warn", "udp", None, format!("UDP recv error: {e}"), false)
                                .await;
                            continue;
                        }
                    };
                    let data = &buf[..len];
                    let src_ip = src.ip().to_string();
                    if data.starts_with(DISCOVERY_PROBE) {
                        self.udp_probes.fetch_add(1, Ordering::Relaxed);
                        self.record_packet_src(&src_ip).await;
                        let cfg = self.config.read().await.clone();
                        let net = platform_network_info();
                        let beacon = DiscoveryBeacon {
                            v: PROTOCOL_VERSION,
                            host_id: cfg.host_id,
                            host_name: cfg.host_name,
                            ip: net.ip.clone(),
                            ws_port: cfg.ws_port,
                            mac_address: net.mac_address,
                            broadcast_ip: net.broadcast_ip,
                            require_pin: cfg.require_pin,
                        };
                        if let Ok(json) = serde_json::to_vec(&beacon) {
                            match socket.send_to(&json, src).await {
                                Ok(_) => {
                                    self.push_log(
                                        "ok",
                                        "udp",
                                        Some(src_ip),
                                        format!("Probe from {src} -> replied ({})", net.ip),
                                        true,
                                    )
                                    .await;
                                }
                                Err(e) => {
                                    self.push_log(
                                        "err",
                                        "udp",
                                        Some(src_ip),
                                        format!("Probe reply to {src} failed: {e}"),
                                        true,
                                    )
                                    .await;
                                }
                            }
                        }
                    } else {
                        self.push_log(
                            "info",
                            "udp",
                            Some(src_ip),
                            format!("Unknown UDP {len}B packet from {src}"),
                            false,
                        )
                        .await;
                    }
                }
            }
        }
    }

    async fn handle_http_request(&self, mut stream: TcpStream, req_line: &str, peer_ip: &str) {
        let path_and_query = req_line.split_whitespace().nth(1).unwrap_or("/");
        let (path, _query) = path_and_query
            .split_once('?')
            .unwrap_or((path_and_query, ""));

        if path == "/health" || path == "/info" {
            self.http_health.fetch_add(1, Ordering::Relaxed);
            self.push_log(
                "ok",
                "http",
                Some(peer_ip.to_string()),
                format!("GET {path} -> 200 OK"),
                true,
            )
            .await;
            let cfg = self.config.read().await.clone();
            let net = platform_network_info();
            let beacon = DiscoveryBeacon {
                v: PROTOCOL_VERSION,
                host_id: cfg.host_id,
                host_name: cfg.host_name,
                ip: net.ip,
                ws_port: cfg.ws_port,
                mac_address: net.mac_address,
                broadcast_ip: net.broadcast_ip,
                require_pin: cfg.require_pin,
            };
            let body = serde_json::to_string(&beacon).unwrap_or_else(|_| "{}".to_string());
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
            return;
        }

        // Serve instant Banana-Grotesk launcher page that bounces directly into the APK
        self.http_pair.fetch_add(1, Ordering::Relaxed);
        self.push_log(
            "ok",
            "http",
            Some(peer_ip.to_string()),
            format!("GET {path} -> launcher page sent"),
            true,
        )
        .await;
        let cfg = self.config.read().await.clone();
        let net = platform_network_info();
        let q = format_pair_query(
            &net.ip,
            cfg.ws_port,
            &cfg.pairing_pin,
            &cfg.host_id,
            &cfg.host_name,
            net.mac_address.as_deref(),
            net.broadcast_ip.as_deref(),
        );
        let deep_link = format!("tliminal://pair?{q}");
        let intent_link = format!(
            "intent://pair?{q}#Intent;scheme=tliminal;package=com.tliminal.app;end"
        );
        let safe_host = html_escape(&cfg.host_name);
        let safe_addr = html_escape(&format!("{}:{}", net.ip, cfg.ws_port));
        let pin_spaced = if cfg.pairing_pin.len() == 6 {
            format!("{} {}", &cfg.pairing_pin[..3], &cfg.pairing_pin[3..])
        } else {
            cfg.pairing_pin.clone()
        };
        let safe_pin = html_escape(&pin_spaced);
        let js_intent = serde_json::to_string(&intent_link).unwrap_or_else(|_| "\"\"".to_string());
        let js_deep = serde_json::to_string(&deep_link).unwrap_or_else(|_| "\"\"".to_string());
        let attr_intent = html_escape(&intent_link);
        let attr_deep = html_escape(&deep_link);

        let body = format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>Pair with {safe_host} · tliminal</title>
<style>
  *{{box-sizing:border-box}}
  body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:24px;background:#28292e;color:#fff;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif}}
  .card{{width:100%;max-width:400px;background:#fff;color:#000;border-radius:34px;padding:28px;text-align:center;box-shadow:0 24px 64px rgba(0,0,0,.45)}}
  .eyebrow{{font-size:11px;font-weight:800;letter-spacing:.08em;text-transform:uppercase;color:rgba(0,0,0,.5)}}
  h1{{margin:8px 0 6px;font-size:28px;font-weight:800;letter-spacing:-.04em}}
  .addr{{display:inline-block;background:#c2f4ff;color:#000;font-size:13px;font-weight:700;padding:6px 12px;border-radius:999px;margin-bottom:16px}}
  .pin{{background:#000;color:#fff;font-size:32px;font-weight:800;letter-spacing:.14em;padding:14px 20px;border-radius:20px;margin:0 auto 18px;display:inline-block;font-variant-numeric:tabular-nums}}
  .btn{{display:flex;align-items:center;justify-content:center;width:100%;padding:15px 18px;border-radius:999px;border:none;font-size:16px;font-weight:800;text-decoration:none;cursor:pointer;margin-top:10px}}
  .primary{{background:#b1ffc2;color:#000}}
  .secondary{{background:rgba(0,0,0,.08);color:#000}}
  .note{{font-size:12.5px;color:rgba(0,0,0,.58);line-height:1.45;margin-top:16px}}
</style>
</head>
<body>
<div class="card">
  <div class="eyebrow">tliminal · LAN Pairing</div>
  <h1>{safe_host}</h1>
  <div class="addr">{safe_addr}</div><br/>
  <div class="pin">{safe_pin}</div>
  <a id="open-btn" class="btn primary" href="{attr_intent}">Open tliminal App</a>
  <a class="btn secondary" href="{attr_deep}">Direct App Link</a>
  <button id="copy-btn" class="btn secondary" type="button">Copy Pairing Link</button>
  <p class="note">If your camera opened this browser page instead of the app, tap <strong>Open tliminal App</strong> above.</p>
</div>
<script>
  const isAndroid = /android/i.test(navigator.userAgent);
  const intentUrl = {js_intent};
  const deepUrl = {js_deep};
  const btn = document.getElementById("open-btn");
  if (!isAndroid) btn.href = deepUrl;
  setTimeout(() => {{
    try {{ window.location.replace(isAndroid ? intentUrl : deepUrl); }} catch (e) {{}}
  }}, 120);
  document.getElementById("copy-btn").addEventListener("click", async () => {{
    try {{
      await navigator.clipboard.writeText({js_deep});
      document.getElementById("copy-btn").textContent = "Copied!";
    }} catch (e) {{
      prompt("Copy pairing link:", {js_deep});
    }}
  }});
</script>
</body>
</html>"#
        );

        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes()).await;
        let _ = stream.shutdown().await;
    }

    async fn handle_connection(self: Arc<Self>, stream: TcpStream, addr: SocketAddr) {
        let peer_ip = addr.ip().to_string();
        self.tcp_accepted.fetch_add(1, Ordering::Relaxed);
        self.record_packet_src(&peer_ip).await;
        self.push_log(
            "info",
            "tcp",
            Some(peer_ip.clone()),
            format!("TCP accepted from {addr}"),
            true,
        )
        .await;

        // Peek initial HTTP request to distinguish WebSocket upgrades from HTTP /pair & /health
        let mut peek_buf = [0u8; 1024];
        let peek_len = match tokio::time::timeout(
            std::time::Duration::from_millis(5000),
            stream.peek(&mut peek_buf),
        )
        .await
        {
            Ok(Ok(n)) if n > 0 => n,
            Ok(Ok(_)) => {
                self.push_log(
                    "warn",
                    "tcp",
                    Some(peer_ip),
                    format!("TCP EOF before headers from {addr}"),
                    true,
                )
                .await;
                return;
            }
            Ok(Err(e)) => {
                self.push_log(
                    "warn",
                    "tcp",
                    Some(peer_ip),
                    format!("TCP peek error from {addr}: {e}"),
                    true,
                )
                .await;
                return;
            }
            Err(_) => {
                self.push_log(
                    "warn",
                    "tcp",
                    Some(peer_ip),
                    format!("TCP peek timed out (5s) from {addr}"),
                    true,
                )
                .await;
                return;
            }
        };
        let peek_str = String::from_utf8_lossy(&peek_buf[..peek_len]);
        let lower = peek_str.to_ascii_lowercase();
        let is_ws_upgrade = lower.contains("upgrade: websocket");
        if !is_ws_upgrade {
            if lower.starts_with("get ") || lower.starts_with("head ") {
                let mut req_buf = [0u8; 2048];
                let mut tcp = stream;
                let n = tcp.read(&mut req_buf).await.unwrap_or(0);
                let req_str = String::from_utf8_lossy(&req_buf[..n]);
                let req_line = req_str.lines().next().unwrap_or("GET / HTTP/1.1");
                self.handle_http_request(tcp, req_line, &peer_ip).await;
            } else {
                let first_line = peek_str.lines().next().unwrap_or("").trim();
                self.push_log(
                    "warn",
                    "tcp",
                    Some(peer_ip),
                    format!("Non-HTTP/WS payload ({peek_len}B): {first_line}"),
                    true,
                )
                .await;
            }
            return;
        }

        let ws_stream = match tokio_tungstenite::accept_async(stream).await {
            Ok(ws) => ws,
            Err(e) => {
                self.push_log(
                    "err",
                    "ws",
                    Some(peer_ip),
                    format!("WS upgrade failed from {addr}: {e}"),
                    true,
                )
                .await;
                return;
            }
        };
        self.ws_upgrades.fetch_add(1, Ordering::Relaxed);
        self.push_log(
            "ok",
            "ws",
            Some(peer_ip.clone()),
            format!("WS upgrade OK from {addr}"),
            true,
        )
        .await;
        let (mut ws_sink, mut ws_source) = ws_stream.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<Message>();

        let writer = tokio::spawn(async move {
            while let Some(msg) = rx.recv().await {
                if ws_sink.send(msg).await.is_err() {
                    break;
                }
            }
        });

        let send_json = |sender: &mpsc::UnboundedSender<Message>, msg: &ServerMessage| {
            if let Ok(text) = serde_json::to_string(msg) {
                let _ = sender.send(Message::Text(text.into()));
            }
        };

        // First frame must be Hello handshake
        let hello_res = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            ws_source.next(),
        )
        .await;
        let hello = match hello_res {
            Ok(Some(Ok(Message::Text(txt)))) => match serde_json::from_str::<ClientMessage>(&txt) {
                Ok(m) => Some(m),
                Err(e) => {
                    self.push_log(
                        "err",
                        "ws",
                        Some(peer_ip.clone()),
                        format!("Invalid Hello JSON from {addr}: {e}"),
                        true,
                    )
                    .await;
                    None
                }
            },
            Ok(Some(Err(e))) => {
                self.push_log(
                    "err",
                    "ws",
                    Some(peer_ip.clone()),
                    format!("WS read error before Hello from {addr}: {e}"),
                    true,
                )
                .await;
                None
            }
            Ok(None) => {
                self.push_log(
                    "warn",
                    "ws",
                    Some(peer_ip.clone()),
                    format!("WS closed before Hello from {addr}"),
                    true,
                )
                .await;
                None
            }
            Err(_) => {
                self.push_log(
                    "warn",
                    "ws",
                    Some(peer_ip.clone()),
                    format!("WS timed out waiting for Hello (10s) from {addr}"),
                    true,
                )
                .await;
                None
            }
            Ok(Some(Ok(_))) => {
                self.push_log(
                    "warn",
                    "ws",
                    Some(peer_ip.clone()),
                    format!("WS non-text first frame from {addr}"),
                    true,
                )
                .await;
                None
            }
        };

        let Some(ClientMessage::Hello {
            v,
            device_id,
            device_name,
            platform,
            token,
            pin,
        }) = hello
        else {
            send_json(
                &tx,
                &ServerMessage::Error {
                    code: "bad_handshake".to_string(),
                    message: "Expected hello message".to_string(),
                },
            );
            let _ = tx.send(Message::Close(None));
            writer.abort();
            return;
        };
        self.ws_hellos.fetch_add(1, Ordering::Relaxed);
        self.push_log(
            "ok",
            "pair",
            Some(peer_ip.clone()),
            format!(
                "Hello from {device_name} ({platform}, v{v}, token={}, pin={})",
                token.is_some(),
                pin.is_some()
            ),
            true,
        )
        .await;

        if v != PROTOCOL_VERSION {
            send_json(
                &tx,
                &ServerMessage::Error {
                    code: "version_mismatch".to_string(),
                    message: format!("Protocol mismatch: server v{PROTOCOL_VERSION}, client v{v}"),
                },
            );
            let _ = tx.send(Message::Close(None));
            writer.abort();
            return;
        }

        let cfg = self.config.read().await.clone();
        let net = platform_network_info();
        let a11y = check_accessibility(false);

        let token_match = token.as_ref().is_some_and(|tok| {
            cfg.paired_devices
                .iter()
                .any(|d| d.device_id == device_id && d.auth_token == *tok)
        });
        let pin_match = pin
            .as_ref()
            .is_some_and(|p| p.replace(' ', "") == cfg.pairing_pin.replace(' ', ""));

        let issued_token: Option<String>;
        if token_match {
            // Update last seen timestamp
            {
                let mut w = self.config.write().await;
                if let Some(d) = w.paired_devices.iter_mut().find(|d| d.device_id == device_id) {
                    d.last_seen_ms = now_ms();
                    d.device_name = device_name.clone();
                }
            }
            self.persist_config().await;
            issued_token = token;
            send_json(
                &tx,
                &ServerMessage::Welcome {
                    v: PROTOCOL_VERSION,
                    host_id: cfg.host_id.clone(),
                    host_name: cfg.host_name.clone(),
                    os_version: net.os_version.clone(),
                    ws_port: cfg.ws_port,
                    mac_address: net.mac_address.clone(),
                    broadcast_ip: net.broadcast_ip.clone(),
                    accessibility_granted: a11y,
                    auth_token: issued_token.clone(),
                    paired: true,
                    server_time_ms: now_ms(),
                },
            );
        } else if pin_match {
            let new_token = self.save_paired_device(&device_id, &device_name, &platform).await;
            issued_token = Some(new_token.clone());
            send_json(
                &tx,
                &ServerMessage::Welcome {
                    v: PROTOCOL_VERSION,
                    host_id: cfg.host_id.clone(),
                    host_name: cfg.host_name.clone(),
                    os_version: net.os_version.clone(),
                    ws_port: cfg.ws_port,
                    mac_address: net.mac_address.clone(),
                    broadcast_ip: net.broadcast_ip.clone(),
                    accessibility_granted: a11y,
                    auth_token: Some(new_token),
                    paired: true,
                    server_time_ms: now_ms(),
                },
            );
            self.push_activity("pair", format!("Paired {device_name} via PIN/QR"))
                .await;
        } else if cfg.require_pin {
            send_json(
                &tx,
                &ServerMessage::PairResult {
                    approved: false,
                    auth_token: None,
                    reason: Some("Invalid or missing pairing PIN".to_string()),
                    host_id: cfg.host_id.clone(),
                    host_name: cfg.host_name.clone(),
                    mac_address: net.mac_address.clone(),
                    broadcast_ip: net.broadcast_ip.clone(),
                    accessibility_granted: a11y,
                },
            );
            let _ = tx.send(Message::Close(None));
            writer.abort();
            return;
        } else {
            // Friendly Tap-to-Pair approval prompt on Mac desktop
            let request_id = Uuid::new_v4().to_string();
            let (resp_tx, resp_rx) = oneshot::channel();
            {
                let mut pending = self.pending_pairs.write().await;
                pending.insert(
                    request_id.clone(),
                    PendingEntry {
                        info: PendingPairRequest {
                            request_id: request_id.clone(),
                            device_id: device_id.clone(),
                            device_name: device_name.clone(),
                            platform: platform.clone(),
                            remote_addr: addr.ip().to_string(),
                            requested_at_ms: now_ms(),
                        },
                        respond: resp_tx,
                    },
                );
            }
            send_json(
                &tx,
                &ServerMessage::PairPending {
                    host_id: cfg.host_id.clone(),
                    host_name: cfg.host_name.clone(),
                    message: format!("Approve {device_name} on {}", cfg.host_name),
                },
            );
            self.push_activity("pair", format!("{device_name} requested pairing"))
                .await;

            let approved = tokio::time::timeout(std::time::Duration::from_secs(60), resp_rx)
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or(false);

            self.pending_pairs.write().await.remove(&request_id);

            if !approved {
                send_json(
                    &tx,
                    &ServerMessage::PairResult {
                        approved: false,
                        auth_token: None,
                        reason: Some("Pairing declined or timed out".to_string()),
                        host_id: cfg.host_id.clone(),
                        host_name: cfg.host_name.clone(),
                        mac_address: net.mac_address.clone(),
                        broadcast_ip: net.broadcast_ip.clone(),
                        accessibility_granted: a11y,
                    },
                );
                self.notify_change().await;
                let _ = tx.send(Message::Close(None));
                writer.abort();
                return;
            }

            let new_token = self.save_paired_device(&device_id, &device_name, &platform).await;
            issued_token = Some(new_token.clone());
            send_json(
                &tx,
                &ServerMessage::PairResult {
                    approved: true,
                    auth_token: Some(new_token),
                    reason: None,
                    host_id: cfg.host_id.clone(),
                    host_name: cfg.host_name.clone(),
                    mac_address: net.mac_address.clone(),
                    broadcast_ip: net.broadcast_ip.clone(),
                    accessibility_granted: check_accessibility(false),
                },
            );
            self.push_activity("pair", format!("Approved {device_name}"))
                .await;
        }

        let _ = issued_token;

        // Register active client
        let client_info = ConnectedClientInfo {
            device_id: device_id.clone(),
            device_name: device_name.clone(),
            platform,
            remote_addr: addr.ip().to_string(),
            rtt_ms: None,
            connected_at_ms: now_ms(),
        };
        {
            let mut clients = self.clients.write().await;
            if let Some(prev) = clients.insert(
                device_id.clone(),
                ConnectedEntry {
                    info: client_info,
                    tx: tx.clone(),
                },
            ) {
                let _ = prev.tx.send(Message::Close(None));
            }
        }
        let a11y_on_connect = check_accessibility(false);
        if !a11y_on_connect {
            self.push_log(
                "warn",
                "sys",
                Some(peer_ip.clone()),
                "Mac Accessibility permission is OFF — cursor, click, scroll & keys will not move until granted in System Settings".to_string(),
                true,
            )
            .await;
        }
        self.push_activity("connect", format!("{device_name} connected"))
            .await;

        // Push initial Dock and Media snapshots right away
        {
            let tx_init = tx.clone();
            tokio::task::spawn_blocking(move || {
                let apps = get_dock_apps();
                if let Ok(text) = serde_json::to_string(&ServerMessage::DockList { apps }) {
                    let _ = tx_init.send(Message::Text(text.into()));
                }
                let state = get_now_playing();
                if let Ok(text) = serde_json::to_string(&ServerMessage::MediaState { state }) {
                    let _ = tx_init.send(Message::Text(text.into()));
                }
            });
        }

        // Main low-latency message loop
        while let Some(Ok(msg)) = ws_source.next().await {
            match msg {
                Message::Binary(bytes) => {
                    if let Some(frame) = decode_binary_frame(&bytes) {
                        match frame {
                            BinaryFrame::PointerMove { dx, dy } => {
                                #[cfg(target_os = "macos")]
                                macos::move_pointer(dx, dy);
                                #[cfg(not(target_os = "macos"))]
                                let _ = (dx, dy);
                            }
                            BinaryFrame::Scroll { dx, dy } => {
                                #[cfg(target_os = "macos")]
                                macos::scroll(dx, dy, true);
                                #[cfg(not(target_os = "macos"))]
                                let _ = (dx, dy);
                            }
                            BinaryFrame::Ping { ts } => {
                                let pong = encode_pong(ts);
                                let _ = tx.send(Message::Binary(pong.to_vec().into()));
                            }
                            BinaryFrame::Pong { .. } => {}
                        }
                    }
                }
                Message::Text(text) => {
                    if let Ok(cmd) = serde_json::from_str::<ClientMessage>(&text) {
                        self.handle_client_message(cmd, &tx).await;
                    }
                }
                Message::Ping(p) => {
                    let _ = tx.send(Message::Pong(p));
                }
                Message::Close(_) => break,
                _ => {}
            }
        }

        // Remove client only if it's still this connection
        let removed = {
            let mut clients = self.clients.write().await;
            let should_remove = clients
                .get(&device_id)
                .is_some_and(|e| e.tx.same_channel(&tx));
            if should_remove {
                clients.remove(&device_id);
                true
            } else {
                false
            }
        };
        if removed {
            self.push_activity("disconnect", format!("{device_name} disconnected"))
                .await;
        }
        writer.abort();
    }

    async fn handle_client_message(
        &self,
        cmd: ClientMessage,
        tx: &mpsc::UnboundedSender<Message>,
    ) {
        let send_json = |msg: &ServerMessage| {
            if let Ok(text) = serde_json::to_string(msg) {
                let _ = tx.send(Message::Text(text.into()));
            }
        };

        match cmd {
            ClientMessage::Hello { .. } => {}
            ClientMessage::Ping { ts } => {
                send_json(&ServerMessage::Pong { ts });
            }
            ClientMessage::PointerMove { dx, dy } => {
                #[cfg(target_os = "macos")]
                macos::move_pointer(dx, dy);
                #[cfg(not(target_os = "macos"))]
                let _ = (dx, dy);
            }
            ClientMessage::MouseButton { button, action } => {
                #[cfg(target_os = "macos")]
                macos::mouse_button(button, action);
                #[cfg(not(target_os = "macos"))]
                let _ = (button, action);
            }
            ClientMessage::Scroll { dx, dy, smooth } => {
                #[cfg(target_os = "macos")]
                macos::scroll(dx, dy, smooth);
                #[cfg(not(target_os = "macos"))]
                let _ = (dx, dy, smooth);
            }
            ClientMessage::KeyText { text, is_secret } => {
                // Never log text or secret passwords!
                let _ = is_secret;
                #[cfg(target_os = "macos")]
                macos::type_unicode(&text);
                #[cfg(not(target_os = "macos"))]
                let _ = text;
            }
            ClientMessage::KeyCombo { key, modifiers } => {
                #[cfg(target_os = "macos")]
                macos::send_key_combo(&key, &modifiers);
                #[cfg(not(target_os = "macos"))]
                let _ = (key, modifiers);
            }
            ClientMessage::KeyEvent {
                key,
                modifiers,
                down,
            } => {
                #[cfg(target_os = "macos")]
                macos::send_key_event(&key, &modifiers, down);
                #[cfg(not(target_os = "macos"))]
                let _ = (key, modifiers, down);
            }
            ClientMessage::DockListRequest => {
                let tx_c = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let apps = get_dock_apps();
                    if let Ok(text) = serde_json::to_string(&ServerMessage::DockList { apps }) {
                        let _ = tx_c.send(Message::Text(text.into()));
                    }
                });
            }
            ClientMessage::DockActivate {
                bundle_id,
                name,
                path,
            } => {
                let res = tokio::task::spawn_blocking(move || {
                    #[cfg(target_os = "macos")]
                    {
                        macos::activate_app(bundle_id.as_deref(), &name, path.as_deref())
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        let _ = (bundle_id, name, path);
                        Ok(())
                    }
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
                if let Err(err) = res {
                    send_json(&ServerMessage::Error {
                        code: "launch_failed".to_string(),
                        message: err,
                    });
                }
            }
            ClientMessage::SpaceAction { action } => {
                #[cfg(target_os = "macos")]
                macos::space_action(action);
                #[cfg(not(target_os = "macos"))]
                let _ = action;
            }
            ClientMessage::MediaRequest => {
                let tx_c = tx.clone();
                tokio::task::spawn_blocking(move || {
                    let state = get_now_playing();
                    if let Ok(text) = serde_json::to_string(&ServerMessage::MediaState { state }) {
                        let _ = tx_c.send(Message::Text(text.into()));
                    }
                });
            }
            ClientMessage::MediaAction { action } => {
                self.push_log("info", "media", None, format!("Media action: {action:?}"), true)
                    .await;
                let tx_c = tx.clone();
                tokio::task::spawn_blocking(move || {
                    #[cfg(target_os = "macos")]
                    macos::media_action(action);
                    #[cfg(not(target_os = "macos"))]
                    let _ = action;
                    std::thread::sleep(std::time::Duration::from_millis(180));
                    let state = get_now_playing();
                    if let Ok(text) = serde_json::to_string(&ServerMessage::MediaState { state }) {
                        let _ = tx_c.send(Message::Text(text.into()));
                    }
                });
            }
            ClientMessage::SetVolume { level, muted } => {
                self.push_log(
                    "info",
                    "media",
                    None,
                    format!("Set volume -> {level}% (muted={muted:?})"),
                    false,
                )
                .await;
                let tx_c = tx.clone();
                tokio::task::spawn_blocking(move || {
                    #[cfg(target_os = "macos")]
                    let _ = macos::set_volume(level, muted);
                    #[cfg(not(target_os = "macos"))]
                    let _ = (level, muted);
                    let state = get_now_playing();
                    if let Ok(text) = serde_json::to_string(&ServerMessage::MediaState { state }) {
                        let _ = tx_c.send(Message::Text(text.into()));
                    }
                });
            }
            ClientMessage::SystemAction { action } => {
                #[cfg(target_os = "macos")]
                {
                    if let Err(err) = macos::system_action(action) {
                        send_json(&ServerMessage::Error {
                            code: "system_action_failed".to_string(),
                            message: err,
                        });
                    }
                }
                #[cfg(not(target_os = "macos"))]
                let _ = action;
            }
        }
    }

    async fn save_paired_device(
        &self,
        device_id: &str,
        device_name: &str,
        platform: &str,
    ) -> String {
        let new_token = generate_token();
        let ts = now_ms();
        {
            let mut cfg = self.config.write().await;
            cfg.paired_devices.retain(|d| d.device_id != device_id);
            cfg.paired_devices.push(PairedDevice {
                device_id: device_id.to_string(),
                device_name: device_name.to_string(),
                platform: platform.to_string(),
                auth_token: new_token.clone(),
                paired_at_ms: ts,
                last_seen_ms: ts,
            });
        }
        self.persist_config().await;
        new_token
    }

    pub async fn respond_pair_request(&self, request_id: &str, approve: bool) -> Result<(), String> {
        let entry = self
            .pending_pairs
            .write()
            .await
            .remove(request_id)
            .ok_or_else(|| "Pairing request no longer pending".to_string())?;
        let _ = entry.respond.send(approve);
        self.notify_change().await;
        Ok(())
    }

    pub async fn revoke_device(&self, device_id: &str) {
        {
            let mut cfg = self.config.write().await;
            cfg.paired_devices.retain(|d| d.device_id != device_id);
        }
        self.persist_config().await;
        if let Some(client) = self.clients.write().await.remove(device_id) {
            let _ = client.tx.send(Message::Close(None));
        }
        self.push_activity("pair", "Revoked paired device".to_string())
            .await;
    }

    pub async fn disconnect_client(&self, device_id: &str) {
        if let Some(client) = self.clients.write().await.remove(device_id) {
            let _ = client.tx.send(Message::Close(None));
            self.push_activity(
                "disconnect",
                format!("Disconnected {}", client.info.device_name),
            )
            .await;
        }
    }

    pub async fn rotate_pin(&self) -> String {
        let new_pin = generate_pin();
        {
            self.config.write().await.pairing_pin = new_pin.clone();
        }
        self.persist_config().await;
        self.push_activity("pair", "Rotated pairing PIN".to_string())
            .await;
        new_pin
    }

    pub async fn update_settings(
        self: &Arc<Self>,
        host_name: Option<String>,
        ws_port: Option<u16>,
        require_pin: Option<bool>,
        auto_start: Option<bool>,
        theme: Option<String>,
    ) -> Result<HostSnapshot, String> {
        let mut need_restart = false;
        {
            let mut cfg = self.config.write().await;
            if let Some(name) = host_name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                if cfg.host_name != name {
                    cfg.host_name = name;
                    need_restart = true;
                }
            }
            if let Some(port) = ws_port {
                if port >= 1024 && cfg.ws_port != port {
                    cfg.ws_port = port;
                    need_restart = true;
                }
            }
            if let Some(rp) = require_pin {
                cfg.require_pin = rp;
                need_restart = true;
            }
            if let Some(a) = auto_start {
                cfg.auto_start = a;
            }
            if let Some(t) = theme {
                cfg.theme = t;
            }
        }
        self.persist_config().await;
        if need_restart && self.running.load(Ordering::Relaxed) {
            self.stop().await;
            self.start().await?;
        } else {
            self.notify_change().await;
        }
        Ok(self.snapshot().await)
    }

    pub async fn clear_paired_devices(&self) {
        {
            self.config.write().await.paired_devices.clear();
        }
        self.persist_config().await;
        let clients: Vec<ConnectedEntry> =
            self.clients.write().await.drain().map(|(_, v)| v).collect();
        for c in clients {
            let _ = c.tx.send(Message::Close(None));
        }
        self.push_activity("pair", "Cleared all paired devices".to_string())
            .await;
    }
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
