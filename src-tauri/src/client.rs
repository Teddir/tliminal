//! Cross-platform LAN WebSocket client, mDNS + UDP broadcast discovery,
//! 120 Hz binary pointer sender, token persistence, and Wake-on-LAN sender.
//! Used primarily on Android phones & tablets (and optionally on desktop).

use crate::protocol::{
    build_wol_packet, decode_binary_frame, encode_ping, encode_pointer_move, encode_scroll,
    now_ms, BinaryFrame, ButtonAction, ClientMessage, DiscoveredHost, DiscoveryBeacon, DockApp,
    MediaCmd, Modifier, MouseBtn, NowPlaying, ServerMessage, SpaceCmd, SystemCmd,
    ANNOUNCE_UDP_PORT, DISCOVERY_PROBE, DISCOVERY_UDP_PORT, MDNS_SERVICE_TYPE, PROTOCOL_VERSION,
};
use futures_util::{SinkExt, StreamExt};
use mdns_sd::{ServiceDaemon, ServiceEvent};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::{mpsc, Mutex, RwLock};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientPreferences {
    pub pointer_speed: f32,
    pub pointer_accel: bool,
    pub scroll_speed: f32,
    pub natural_scroll: bool,
    pub tap_to_click: bool,
    pub two_finger_right_click: bool,
    pub drag_lock: bool,
    pub haptics: bool,
    pub landscape_trackpad: bool,
    pub keep_screen_awake: bool,
    pub theme: String,
}

impl Default for ClientPreferences {
    fn default() -> Self {
        Self {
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
            theme: "dark".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedHost {
    pub host_id: String,
    pub host_name: String,
    pub host: String,
    pub port: u16,
    pub auth_token: Option<String>,
    pub mac_address: Option<String>,
    pub broadcast_ip: Option<String>,
    pub last_connected_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ClientStore {
    device_id: String,
    device_name: String,
    preferences: ClientPreferences,
    saved_hosts: Vec<SavedHost>,
}

impl ClientStore {
    fn new_default() -> Self {
        let device_name = default_device_name();
        Self {
            device_id: Uuid::new_v4().to_string(),
            device_name,
            preferences: ClientPreferences::default(),
            saved_hosts: Vec::new(),
        }
    }
}

fn default_device_name() -> String {
    #[cfg(target_os = "android")]
    {
        "Android Phone".to_string()
    }
    #[cfg(target_os = "ios")]
    {
        "iPhone".to_string()
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        "tliminal Remote".to_string()
    }
}

fn current_platform() -> &'static str {
    #[cfg(target_os = "android")]
    {
        "android"
    }
    #[cfg(target_os = "ios")]
    {
        "ios"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(not(any(target_os = "android", target_os = "ios", target_os = "macos")))]
    {
        "desktop"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientSnapshot {
    pub status: String, // "disconnected" | "connecting" | "awaiting_approval" | "connected" | "error"
    pub device_id: String,
    pub device_name: String,
    pub connected_host: Option<SavedHost>,
    pub rtt_ms: Option<u64>,
    pub accessibility_granted: bool,
    pub status_message: Option<String>,
    pub error: Option<String>,
    pub dock_apps: Vec<DockApp>,
    pub media: NowPlaying,
    pub saved_hosts: Vec<SavedHost>,
    pub preferences: ClientPreferences,
    pub logs: Vec<String>,
}

#[derive(Debug, Clone)]
enum Outbound {
    Binary([u8; 9]),
    Json(ClientMessage),
    Close,
}

pub struct MobileClient {
    store_path: PathBuf,
    store: RwLock<ClientStore>,
    status: RwLock<String>,
    connected_host: RwLock<Option<SavedHost>>,
    rtt_ms: RwLock<Option<u64>>,
    accessibility_granted: RwLock<bool>,
    status_message: RwLock<Option<String>>,
    last_error: RwLock<Option<String>>,
    dock_apps: RwLock<Vec<DockApp>>,
    media: RwLock<NowPlaying>,
    logs: RwLock<std::collections::VecDeque<String>>,
    tx: Mutex<Option<mpsc::UnboundedSender<Outbound>>>,
    connect_gen: AtomicU64,
    on_change: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl MobileClient {
    pub fn new(app_data_dir: PathBuf) -> Arc<Self> {
        let store_path = app_data_dir.join("client_state.json");
        let store = if let Ok(raw) = std::fs::read_to_string(&store_path) {
            serde_json::from_str::<ClientStore>(&raw).unwrap_or_else(|_| ClientStore::new_default())
        } else {
            let s = ClientStore::new_default();
            if let Some(parent) = store_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(&s) {
                let _ = std::fs::write(&store_path, json);
            }
            s
        };

        Arc::new(Self {
            store_path,
            store: RwLock::new(store),
            status: RwLock::new("disconnected".to_string()),
            connected_host: RwLock::new(None),
            rtt_ms: RwLock::new(None),
            accessibility_granted: RwLock::new(true),
            status_message: RwLock::new(None),
            last_error: RwLock::new(None),
            dock_apps: RwLock::new(Vec::new()),
            media: RwLock::new(NowPlaying::default()),
            logs: RwLock::new(std::collections::VecDeque::with_capacity(64)),
            tx: Mutex::new(None),
            connect_gen: AtomicU64::new(0),
            on_change: RwLock::new(None),
        })
    }

    pub async fn push_log(&self, line: String) {
        let mut logs = self.logs.write().await;
        logs.push_front(line);
        while logs.len() > 60 {
            logs.pop_back();
        }
    }

    pub async fn clear_logs(&self) {
        self.logs.write().await.clear();
        self.notify_change().await;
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

    async fn persist(&self) {
        let s = self.store.read().await.clone();
        if let Some(parent) = self.store_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&s) {
            let _ = std::fs::write(&self.store_path, json);
        }
    }

    pub async fn snapshot(&self) -> ClientSnapshot {
        let s = self.store.read().await.clone();
        ClientSnapshot {
            status: self.status.read().await.clone(),
            device_id: s.device_id,
            device_name: s.device_name,
            connected_host: self.connected_host.read().await.clone(),
            rtt_ms: *self.rtt_ms.read().await,
            accessibility_granted: *self.accessibility_granted.read().await,
            status_message: self.status_message.read().await.clone(),
            error: self.last_error.read().await.clone(),
            dock_apps: self.dock_apps.read().await.clone(),
            media: self.media.read().await.clone(),
            saved_hosts: s.saved_hosts,
            preferences: s.preferences,
            logs: self.logs.read().await.iter().cloned().collect(),
        }
    }

    pub async fn update_preferences(
        &self,
        preferences: ClientPreferences,
        device_name: Option<String>,
    ) -> ClientSnapshot {
        {
            let mut s = self.store.write().await;
            s.preferences = preferences;
            if let Some(name) = device_name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
                s.device_name = name;
            }
        }
        self.persist().await;
        self.notify_change().await;
        self.snapshot().await
    }

    pub async fn set_device_name(&self, device_name: String) -> ClientSnapshot {
        let trimmed = device_name.trim().to_string();
        if !trimmed.is_empty() {
            let mut s = self.store.write().await;
            if s.device_name == "Android Phone" || s.device_name == "tliminal Remote" {
                s.device_name = trimmed;
                drop(s);
                self.persist().await;
            }
        }
        self.snapshot().await
    }

    pub async fn forget_host(&self, host_id_or_host: &str) -> ClientSnapshot {
        {
            let mut s = self.store.write().await;
            s.saved_hosts
                .retain(|h| h.host_id != host_id_or_host && h.host != host_id_or_host);
        }
        self.persist().await;
        self.notify_change().await;
        self.snapshot().await
    }

    async fn upsert_saved_host(&self, host: SavedHost) {
        {
            let mut s = self.store.write().await;
            s.saved_hosts
                .retain(|h| h.host_id != host.host_id && !(h.host == host.host && h.port == host.port));
            s.saved_hosts.insert(0, host);
        }
        self.persist().await;
    }

    pub async fn discover_hosts(
        &self,
        timeout_ms: u64,
        extra_broadcasts: Option<Vec<String>>,
        lan_ips: Option<Vec<String>>,
    ) -> Vec<DiscoveredHost> {
        let saved_ids: Vec<String> = self
            .store
            .read()
            .await
            .saved_hosts
            .iter()
            .map(|h| h.host_id.clone())
            .collect();

        let timeout = std::time::Duration::from_millis(timeout_ms.clamp(400, 5000));
        let found: Arc<Mutex<BTreeMap<String, DiscoveredHost>>> =
            Arc::new(Mutex::new(BTreeMap::new()));

        // Build deduplicated broadcast targets using Android Wi-Fi info + fallback
        let mut bcast_targets: Vec<SocketAddr> = vec![SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::BROADCAST,
            DISCOVERY_UDP_PORT,
        ))];
        let mut push_bcast = |ip_str: &str| {
            if let Ok(ip) = ip_str.trim().parse::<Ipv4Addr>() {
                if !ip.is_loopback() && !ip.is_unspecified() {
                    let addr = SocketAddr::V4(SocketAddrV4::new(ip, DISCOVERY_UDP_PORT));
                    if !bcast_targets.contains(&addr) {
                        bcast_targets.push(addr);
                    }
                }
            }
        };
        if let Some(ref extras) = extra_broadcasts {
            for b in extras {
                push_bcast(b);
            }
        }
        if let Some(ref ips) = lan_ips {
            for ip_s in ips {
                if let Ok(ip) = ip_s.trim().parse::<Ipv4Addr>() {
                    let o = ip.octets();
                    if !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified() {
                        push_bcast(&format!("{}.{}.{}.255", o[0], o[1], o[2]));
                    }
                }
            }
        }
        if let Some(subnet_bcast) = guess_subnet_broadcast() {
            push_bcast(&subnet_bcast);
        }

        // Collect candidate /24 prefixes for fast HTTP /health subnet sweep fallback
        let mut scan_prefixes: Vec<[u8; 3]> = Vec::new();
        let mut push_prefix = |ip_str: &str| {
            if let Ok(ip) = ip_str.trim().parse::<Ipv4Addr>() {
                if is_usable_lan_ipv4(ip) {
                    let o = ip.octets();
                    let p = [o[0], o[1], o[2]];
                    if !scan_prefixes.contains(&p) {
                        scan_prefixes.push(p);
                    }
                }
            }
        };
        if let Some(ref ips) = lan_ips {
            for ip_s in ips {
                push_prefix(ip_s);
            }
        }
        if let Some(ref extras) = extra_broadcasts {
            for b in extras {
                push_prefix(b);
            }
        }
        if let Some(subnet_bcast) = guess_subnet_broadcast() {
            push_prefix(&subnet_bcast);
        }

        // 1) UDP LAN broadcast discovery bound per Wi-Fi interface + 0.0.0.0
        let udp_found = Arc::clone(&found);
        let udp_saved = saved_ids.clone();
        let udp_lan_ips = lan_ips.clone().unwrap_or_default();
        let udp_task = tokio::spawn(async move {
            let mut sockets: Vec<UdpSocket> = Vec::new();
            if let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await {
                let _ = sock.set_broadcast(true);
                sockets.push(sock);
            }
            for ip_s in &udp_lan_ips {
                if let Ok(ip) = ip_s.trim().parse::<Ipv4Addr>() {
                    if is_usable_lan_ipv4(ip) {
                        if let Ok(sock) = UdpSocket::bind(SocketAddr::V4(SocketAddrV4::new(ip, 0))).await {
                            let _ = sock.set_broadcast(true);
                            sockets.push(sock);
                        }
                    }
                }
            }
            if sockets.is_empty() {
                return;
            }
            let sockets = Arc::new(sockets);
            let mut recv_handles = Vec::new();

            for sock in sockets.iter() {
                for target in &bcast_targets {
                    let _ = sock.send_to(DISCOVERY_PROBE, target).await;
                }
            }
            // Quick second burst improves hit rate on jittery Wi-Fi APs
            let bcast_retry = bcast_targets.clone();
            let sockets_retry = Arc::clone(&sockets);
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(180)).await;
                for sock in sockets_retry.iter() {
                    for target in &bcast_retry {
                        let _ = sock.send_to(DISCOVERY_PROBE, target).await;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(550)).await;
                for sock in sockets_retry.iter() {
                    for target in &bcast_retry {
                        let _ = sock.send_to(DISCOVERY_PROBE, target).await;
                    }
                }
            });

            // Wait on all bound sockets concurrently until deadline
            let deadline = tokio::time::Instant::now() + timeout;
            for idx in 0..sockets.len() {
                let socks = Arc::clone(&sockets);
                let found_c = Arc::clone(&udp_found);
                let saved_c = udp_saved.clone();
                recv_handles.push(tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    while tokio::time::Instant::now() < deadline {
                        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                        match tokio::time::timeout(
                            remaining.min(std::time::Duration::from_millis(260)),
                            socks[idx].recv_from(&mut buf),
                        )
                        .await
                        {
                            Ok(Ok((len, src))) => {
                                if let Ok(beacon) =
                                    serde_json::from_slice::<DiscoveryBeacon>(&buf[..len])
                                {
                                    let ip = pick_best_ip(
                                        Some(&beacon.ip),
                                        Some(&src.ip().to_string()),
                                    )
                                    .unwrap_or_else(|| src.ip().to_string());
                                    let is_saved = saved_c.contains(&beacon.host_id);
                                    let mut map = found_c.lock().await;
                                    map.insert(
                                        beacon.host_id.clone(),
                                        DiscoveredHost {
                                            host_id: beacon.host_id,
                                            host_name: beacon.host_name,
                                            ip,
                                            ws_port: beacon.ws_port,
                                            mac_address: beacon.mac_address,
                                            broadcast_ip: beacon.broadcast_ip,
                                            require_pin: beacon.require_pin,
                                            source: "lan".to_string(),
                                            is_saved,
                                        },
                                    );
                                }
                            }
                            _ => {}
                        }
                    }
                }));
            }
            for h in recv_handles {
                let _ = h.await;
            }
        });

        // 1b) Listen for proactive Mac LAN announcements on UDP 47823
        let ann_found = Arc::clone(&found);
        let ann_saved = saved_ids.clone();
        let ann_budget = timeout;
        let ann_task = tokio::spawn(async move {
            let Ok(sock) = UdpSocket::bind(("0.0.0.0", ANNOUNCE_UDP_PORT)).await else {
                return;
            };
            let _ = sock.set_broadcast(true);
            let deadline = tokio::time::Instant::now() + ann_budget;
            let mut buf = [0u8; 1024];
            while tokio::time::Instant::now() < deadline {
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                match tokio::time::timeout(
                    remaining.min(std::time::Duration::from_millis(280)),
                    sock.recv_from(&mut buf),
                )
                .await
                {
                    Ok(Ok((len, src))) => {
                        if let Ok(beacon) = serde_json::from_slice::<DiscoveryBeacon>(&buf[..len]) {
                            let ip = pick_best_ip(Some(&beacon.ip), Some(&src.ip().to_string()))
                                .unwrap_or_else(|| src.ip().to_string());
                            let is_saved = ann_saved.contains(&beacon.host_id);
                            ann_found.lock().await.entry(beacon.host_id.clone()).or_insert(
                                DiscoveredHost {
                                    host_id: beacon.host_id,
                                    host_name: beacon.host_name,
                                    ip,
                                    ws_port: beacon.ws_port,
                                    mac_address: beacon.mac_address,
                                    broadcast_ip: beacon.broadcast_ip,
                                    require_pin: beacon.require_pin,
                                    source: "beacon".to_string(),
                                    is_saved,
                                },
                            );
                        }
                    }
                    _ => {}
                }
            }
        });

        // 2) Bonjour / mDNS discovery via mdns-sd (bounded by timeout so it can never hang)
        let mdns_found = Arc::clone(&found);
        let mdns_saved = saved_ids.clone();
        let mdns_budget = timeout;
        let mdns_task = tokio::time::timeout(
            timeout + std::time::Duration::from_millis(450),
            tokio::task::spawn_blocking(move || {
                let Ok(daemon) = ServiceDaemon::new() else {
                    return;
                };
                let Ok(rx) = daemon.browse(MDNS_SERVICE_TYPE) else {
                    let _ = daemon.shutdown();
                    return;
                };
                let deadline = std::time::Instant::now() + mdns_budget;
                while std::time::Instant::now() < deadline {
                    let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                    match rx.recv_timeout(remaining.min(std::time::Duration::from_millis(180))) {
                        Ok(ServiceEvent::ServiceResolved(info)) => {
                            let props = info.get_properties();
                            let txt_ip = props.get_property_val_str("ip");
                            let mdns_v4 = info
                                .get_addresses_v4()
                                .into_iter()
                                .find(|a| is_usable_lan_ipv4(**a))
                                .map(|a| a.to_string());
                            let Some(ip) = pick_best_ip(txt_ip, mdns_v4.as_deref()) else {
                                continue;
                            };
                            let host_id = props
                                .get_property_val_str("id")
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| format!("{ip}:{}", info.get_port()));
                            let host_name = props
                                .get_property_val_str("name")
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| {
                                    info.get_hostname()
                                        .trim_end_matches(".local.")
                                        .to_string()
                                });
                            let require_pin = props
                                .get_property_val_str("pin")
                                .is_some_and(|v| v == "1");
                            let mac_address = props
                                .get_property_val_str("mac")
                                .map(|s| s.to_string());
                            let broadcast_ip = props
                                .get_property_val_str("bcast")
                                .map(|s| s.to_string());
                            let is_saved = mdns_saved.contains(&host_id);
                            let mut map = mdns_found.blocking_lock();
                            map.entry(host_id.clone()).or_insert(DiscoveredHost {
                                host_id,
                                host_name,
                                ip,
                                ws_port: info.get_port(),
                                mac_address,
                                broadcast_ip,
                                require_pin,
                                source: "bonjour".to_string(),
                                is_saved,
                            });
                        }
                        Err(_) => {}
                        _ => {}
                    }
                }
                let _ = daemon.shutdown();
            }),
        );

        // 3) Parallel TCP HTTP /health sweep starts after 550ms if UDP/mDNS found nothing yet
        let sweep_found = Arc::clone(&found);
        let sweep_saved = saved_ids.clone();
        let sweep_lan_ips = lan_ips.clone().unwrap_or_default();
        let sweep_prefixes: Vec<[u8; 3]> = scan_prefixes.into_iter().take(2).collect();
        let sweep_task = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(550)).await;
            if !sweep_found.lock().await.is_empty() || sweep_prefixes.is_empty() {
                return;
            }
            let sem = Arc::new(tokio::sync::Semaphore::new(64));
            let mut handles = Vec::new();
            for prefix in sweep_prefixes {
                for host_octet in 1u8..=254u8 {
                    let target_ip =
                        format!("{}.{}.{}.{}", prefix[0], prefix[1], prefix[2], host_octet);
                    let sem_c = Arc::clone(&sem);
                    let found_c = Arc::clone(&sweep_found);
                    let saved_c = sweep_saved.clone();
                    let lan_c = sweep_lan_ips.clone();
                    handles.push(tokio::spawn(async move {
                        let Ok(_permit) = sem_c.acquire_owned().await else {
                            return;
                        };
                        if let Some(beacon) = probe_http_health(
                            &target_ip,
                            crate::protocol::DEFAULT_WS_PORT,
                            if lan_c.is_empty() { None } else { Some(lan_c.as_slice()) },
                        )
                        .await
                        {
                            let ip = pick_best_ip(Some(&beacon.ip), Some(&target_ip))
                                .unwrap_or(target_ip);
                            let is_saved = saved_c.contains(&beacon.host_id);
                            found_c
                                .lock()
                                .await
                                .entry(beacon.host_id.clone())
                                .or_insert(DiscoveredHost {
                                    host_id: beacon.host_id,
                                    host_name: beacon.host_name,
                                    ip,
                                    ws_port: beacon.ws_port,
                                    mac_address: beacon.mac_address,
                                    broadcast_ip: beacon.broadcast_ip,
                                    require_pin: beacon.require_pin,
                                    source: "subnet".to_string(),
                                    is_saved,
                                });
                        }
                    }));
                }
            }
            let _ = tokio::time::timeout(
                std::time::Duration::from_millis(2400),
                async move {
                    for h in handles {
                        let _ = h.await;
                    }
                },
            )
            .await;
        });

        let _ = tokio::join!(udp_task, ann_task, mdns_task, sweep_task);

        let mut list: Vec<DiscoveredHost> = found.lock().await.values().cloned().collect();
        list.sort_by(|a, b| {
            b.is_saved
                .cmp(&a.is_saved)
                .then_with(|| a.host_name.to_lowercase().cmp(&b.host_name.to_lowercase()))
        });
        list
    }

    pub async fn disconnect(&self) {
        self.connect_gen.fetch_add(1, Ordering::SeqCst);
        if let Some(tx) = self.tx.lock().await.take() {
            let _ = tx.send(Outbound::Close);
        }
        *self.status.write().await = "disconnected".to_string();
        *self.connected_host.write().await = None;
        *self.rtt_ms.write().await = None;
        *self.status_message.write().await = None;
        *self.last_error.write().await = None;
        self.notify_change().await;
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn connect(
        self: &Arc<Self>,
        host: String,
        port: u16,
        pin: Option<String>,
        host_id_hint: Option<String>,
        host_name_hint: Option<String>,
        mac_hint: Option<String>,
        bcast_hint: Option<String>,
        client_lan_ips: Option<Vec<String>>,
    ) -> Result<(), String> {
        let host = host
            .trim()
            .trim_start_matches("http://")
            .trim_start_matches("https://")
            .trim_start_matches("ws://")
            .trim_start_matches("wss://")
            .split('/')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let port = if port == 0 {
            crate::protocol::DEFAULT_WS_PORT
        } else {
            port
        };
        if host.is_empty() {
            return Err("Host address cannot be empty".to_string());
        }

        self.disconnect().await;
        let my_gen = self.connect_gen.load(Ordering::SeqCst);

        *self.status.write().await = "connecting".to_string();
        *self.last_error.write().await = None;
        *self.status_message.write().await = Some(format!("Connecting to {host}:{port}..."));
        self.push_log(format!(
            "connect start -> {host}:{port} (phone_ips={})",
            client_lan_ips
                .as_deref()
                .map(|v| v.join(","))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "none".to_string())
        ))
        .await;
        self.notify_change().await;

        let addr_str = format!("{host}:{port}");
        let mut last_err: Option<String> = None;
        let mut tcp_opt: Option<TcpStream> = None;

        // Try up to 2 times (handles dropped initial SYN on Wi-Fi power-save)
        for attempt in 0..2 {
            if self.connect_gen.load(Ordering::SeqCst) != my_gen {
                return Ok(());
            }
            if attempt > 0 {
                *self.status_message.write().await =
                    Some(format!("Retrying {host}:{port}..."));
                self.notify_change().await;
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                if self.connect_gen.load(Ordering::SeqCst) != my_gen {
                    return Ok(());
                }
            }
            let t0 = std::time::Instant::now();
            match connect_tcp_bound(
                &host,
                port,
                std::time::Duration::from_millis(2800),
                client_lan_ips.as_deref(),
            )
            .await
            {
                Ok((s, via)) => {
                    self.push_log(format!(
                        "TCP OK -> {host}:{port} via {via} ({}ms)",
                        t0.elapsed().as_millis()
                    ))
                    .await;
                    tcp_opt = Some(s);
                    break;
                }
                Err((err_str, timed_out)) => {
                    self.push_log(format!(
                        "TCP attempt {} FAIL ({}ms): {err_str}",
                        attempt + 1,
                        t0.elapsed().as_millis()
                    ))
                    .await;
                    last_err = Some(format_connect_error(
                        &host,
                        port,
                        &err_str,
                        timed_out,
                        client_lan_ips.as_deref(),
                    ));
                }
            }
        }

        if self.connect_gen.load(Ordering::SeqCst) != my_gen {
            return Ok(());
        }

        let Some(tcp) = tcp_opt else {
            let msg = last_err.unwrap_or_else(|| format!("Cannot reach {addr_str}"));
            *self.status.write().await = "error".to_string();
            *self.last_error.write().await = Some(msg.clone());
            self.notify_change().await;
            return Err(msg);
        };
        let _ = tcp.set_nodelay(true);

        let url = format!("ws://{addr_str}/");
        let (ws_stream, _) = match tokio::time::timeout(
            std::time::Duration::from_secs(5),
            tokio_tungstenite::client_async(url, tcp),
        )
        .await
        {
            Ok(Ok(pair)) => pair,
            Ok(Err(e)) => {
                let msg = format!("WebSocket handshake failed: {e}");
                *self.status.write().await = "error".to_string();
                *self.last_error.write().await = Some(msg.clone());
                self.notify_change().await;
                return Err(msg);
            }
            Err(_) => {
                let msg = format!("WebSocket handshake timed out for {addr_str}");
                *self.status.write().await = "error".to_string();
                *self.last_error.write().await = Some(msg.clone());
                self.notify_change().await;
                return Err(msg);
            }
        };

        if self.connect_gen.load(Ordering::SeqCst) != my_gen {
            return Ok(());
        }

        let store_snapshot = self.store.read().await.clone();
        let stored_token = store_snapshot
            .saved_hosts
            .iter()
            .find(|h| {
                host_id_hint.as_ref().is_some_and(|id| id == &h.host_id)
                    || (h.host == host && h.port == port)
            })
            .and_then(|h| h.auth_token.clone());

        let (mut ws_sink, mut ws_source) = ws_stream.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<Outbound>();
        *self.tx.lock().await = Some(tx.clone());

        // Send Hello immediately
        let hello = ClientMessage::Hello {
            v: PROTOCOL_VERSION,
            device_id: store_snapshot.device_id,
            device_name: store_snapshot.device_name,
            platform: current_platform().to_string(),
            token: stored_token,
            pin: pin.filter(|s| !s.trim().is_empty()),
        };
        let _ = tx.send(Outbound::Json(hello));

        // Writer task
        let writer = tokio::spawn(async move {
            while let Some(item) = rx.recv().await {
                let msg = match item {
                    Outbound::Binary(bytes) => Message::Binary(bytes.to_vec().into()),
                    Outbound::Json(payload) => match serde_json::to_string(&payload) {
                        Ok(txt) => Message::Text(txt.into()),
                        Err(_) => continue,
                    },
                    Outbound::Close => {
                        let _ = ws_sink.send(Message::Close(None)).await;
                        break;
                    }
                };
                if ws_sink.send(msg).await.is_err() {
                    break;
                }
            }
        });

        // Ping loop (binary 9-byte ping every 2 seconds)
        let ping_tx = tx.clone();
        let pinger = tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
            loop {
                interval.tick().await;
                if ping_tx.send(Outbound::Binary(encode_ping(now_ms()))).is_err() {
                    break;
                }
            }
        });

        // Reader task
        let me = Arc::clone(self);
        let reader_tx = tx.clone();
        tokio::spawn(async move {
            while let Some(Ok(msg)) = ws_source.next().await {
                match msg {
                    Message::Binary(bytes) => {
                        if let Some(BinaryFrame::Pong { ts }) = decode_binary_frame(&bytes) {
                            let rtt = now_ms().saturating_sub(ts);
                            *me.rtt_ms.write().await = Some(rtt);
                            me.notify_change().await;
                        }
                    }
                    Message::Text(text) => {
                        if let Ok(srv_msg) = serde_json::from_str::<ServerMessage>(&text) {
                            me.handle_server_message(
                                srv_msg,
                                &host,
                                port,
                                &mac_hint,
                                &bcast_hint,
                                &host_name_hint,
                                &reader_tx,
                            )
                            .await;
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }

            pinger.abort();
            writer.abort();
            let is_current = me
                .tx
                .lock()
                .await
                .as_ref()
                .is_some_and(|cur| cur.same_channel(&reader_tx));
            if is_current {
                *me.tx.lock().await = None;
                let st = me.status.read().await.clone();
                if st != "error" {
                    *me.status.write().await = "disconnected".to_string();
                }
                *me.rtt_ms.write().await = None;
                me.notify_change().await;
            }
        });

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn handle_server_message(
        &self,
        msg: ServerMessage,
        host: &str,
        port: u16,
        mac_hint: &Option<String>,
        bcast_hint: &Option<String>,
        host_name_hint: &Option<String>,
        tx: &mpsc::UnboundedSender<Outbound>,
    ) {
        match msg {
            ServerMessage::Welcome {
                host_id,
                host_name,
                ws_port,
                mac_address,
                broadcast_ip,
                accessibility_granted,
                auth_token,
                ..
            } => {
                let saved = SavedHost {
                    host_id,
                    host_name: if host_name.is_empty() {
                        host_name_hint.clone().unwrap_or_else(|| host.to_string())
                    } else {
                        host_name
                    },
                    host: host.to_string(),
                    port: if ws_port == 0 { port } else { ws_port },
                    auth_token,
                    mac_address: mac_address.or_else(|| mac_hint.clone()),
                    broadcast_ip: broadcast_ip.or_else(|| bcast_hint.clone()),
                    last_connected_ms: now_ms(),
                };
                self.upsert_saved_host(saved.clone()).await;
                *self.connected_host.write().await = Some(saved);
                *self.accessibility_granted.write().await = accessibility_granted;
                *self.status.write().await = "connected".to_string();
                *self.status_message.write().await = None;
                *self.last_error.write().await = None;
                let _ = tx.send(Outbound::Binary(encode_ping(now_ms())));
                let _ = tx.send(Outbound::Json(ClientMessage::DockListRequest));
                let _ = tx.send(Outbound::Json(ClientMessage::MediaRequest));
                self.notify_change().await;
            }
            ServerMessage::PairPending {
                host_name, message, ..
            } => {
                *self.status.write().await = "awaiting_approval".to_string();
                *self.status_message.write().await = Some(if message.is_empty() {
                    format!("Approve this phone on {host_name}")
                } else {
                    message
                });
                self.notify_change().await;
            }
            ServerMessage::PairResult {
                approved,
                auth_token,
                reason,
                host_id,
                host_name,
                mac_address,
                broadcast_ip,
                accessibility_granted,
            } => {
                if approved {
                    let saved = SavedHost {
                        host_id,
                        host_name,
                        host: host.to_string(),
                        port,
                        auth_token,
                        mac_address: mac_address.or_else(|| mac_hint.clone()),
                        broadcast_ip: broadcast_ip.or_else(|| bcast_hint.clone()),
                        last_connected_ms: now_ms(),
                    };
                    self.upsert_saved_host(saved.clone()).await;
                    *self.connected_host.write().await = Some(saved);
                    *self.accessibility_granted.write().await = accessibility_granted;
                    *self.status.write().await = "connected".to_string();
                    *self.status_message.write().await = None;
                    *self.last_error.write().await = None;
                    let _ = tx.send(Outbound::Binary(encode_ping(now_ms())));
                    let _ = tx.send(Outbound::Json(ClientMessage::DockListRequest));
                    let _ = tx.send(Outbound::Json(ClientMessage::MediaRequest));
                } else {
                    *self.status.write().await = "error".to_string();
                    *self.last_error.write().await =
                        Some(reason.unwrap_or_else(|| "Pairing declined".to_string()));
                }
                self.notify_change().await;
            }
            ServerMessage::Pong { ts } => {
                let rtt = now_ms().saturating_sub(ts);
                *self.rtt_ms.write().await = Some(rtt);
                self.notify_change().await;
            }
            ServerMessage::DockList { apps } => {
                *self.dock_apps.write().await = apps;
                self.notify_change().await;
            }
            ServerMessage::MediaState { state } => {
                *self.media.write().await = state;
                self.notify_change().await;
            }
            ServerMessage::Status {
                accessibility_granted,
                ..
            } => {
                *self.accessibility_granted.write().await = accessibility_granted;
                self.notify_change().await;
            }
            ServerMessage::Error { message, .. } => {
                *self.last_error.write().await = Some(message);
                self.notify_change().await;
            }
        }
    }

    async fn send_bin(&self, frame: [u8; 9]) {
        if let Some(tx) = self.tx.lock().await.as_ref() {
            let _ = tx.send(Outbound::Binary(frame));
        }
    }

    async fn send_json(&self, msg: ClientMessage) {
        if let Some(tx) = self.tx.lock().await.as_ref() {
            let _ = tx.send(Outbound::Json(msg));
        }
    }

    pub async fn send_pointer_move(&self, dx: f32, dy: f32) {
        self.send_bin(encode_pointer_move(dx, dy)).await;
    }

    pub async fn send_scroll(&self, dx: f32, dy: f32) {
        self.send_bin(encode_scroll(dx, dy)).await;
    }

    pub async fn send_mouse_button(&self, button: MouseBtn, action: ButtonAction) {
        self.send_json(ClientMessage::MouseButton { button, action })
            .await;
    }

    pub async fn send_key_text(&self, text: String, is_secret: bool) {
        if text.is_empty() {
            return;
        }
        self.send_json(ClientMessage::KeyText { text, is_secret })
            .await;
    }

    pub async fn send_key_combo(&self, key: String, modifiers: Vec<Modifier>) {
        self.send_json(ClientMessage::KeyCombo { key, modifiers })
            .await;
    }

    pub async fn send_key_event(&self, key: String, modifiers: Vec<Modifier>, down: bool) {
        self.send_json(ClientMessage::KeyEvent {
            key,
            modifiers,
            down,
        })
        .await;
    }

    pub async fn request_dock(&self) {
        self.send_json(ClientMessage::DockListRequest).await;
    }

    pub async fn activate_app(&self, bundle_id: Option<String>, name: String, path: Option<String>) {
        self.send_json(ClientMessage::DockActivate {
            bundle_id,
            name,
            path,
        })
        .await;
    }

    pub async fn space_action(&self, action: SpaceCmd) {
        self.send_json(ClientMessage::SpaceAction { action }).await;
    }

    pub async fn request_media(&self) {
        self.send_json(ClientMessage::MediaRequest).await;
    }

    pub async fn media_action(&self, action: MediaCmd) {
        self.send_json(ClientMessage::MediaAction { action }).await;
    }

    pub async fn set_volume(&self, level: u8, muted: Option<bool>) {
        self.send_json(ClientMessage::SetVolume { level, muted })
            .await;
    }

    pub async fn system_action(&self, action: SystemCmd) {
        self.send_json(ClientMessage::SystemAction { action }).await;
    }
}

/// Sends a standard Wake-on-LAN magic packet over UDP broadcast.
pub async fn send_wake_on_lan(mac: &str, broadcast_ip: Option<&str>) -> Result<(), String> {
    let packet = build_wol_packet(mac)?;
    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|e| format!("Failed to open UDP socket: {e}"))?;
    socket
        .set_broadcast(true)
        .map_err(|e| format!("Failed to enable UDP broadcast: {e}"))?;

    let mut targets: Vec<SocketAddr> = vec![
        "255.255.255.255:9".parse().unwrap(),
        "255.255.255.255:7".parse().unwrap(),
    ];
    if let Some(bc) = broadcast_ip.filter(|s| !s.trim().is_empty()) {
        if let Ok(ip) = bc.trim().parse::<Ipv4Addr>() {
            targets.push(SocketAddr::V4(SocketAddrV4::new(ip, 9)));
            targets.push(SocketAddr::V4(SocketAddrV4::new(ip, 7)));
        }
    } else if let Some(guessed) = guess_subnet_broadcast() {
        if let Ok(ip) = guessed.parse::<Ipv4Addr>() {
            targets.push(SocketAddr::V4(SocketAddrV4::new(ip, 9)));
        }
    }

    for _ in 0..3 {
        for addr in &targets {
            let _ = socket.send_to(&packet, addr).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    }

    Ok(())
}

fn is_usable_lan_ipv4(ip: Ipv4Addr) -> bool {
    !ip.is_loopback() && !ip.is_unspecified() && !ip.is_link_local() && !ip.is_multicast()
}

fn pick_best_ip(primary: Option<&str>, fallback: Option<&str>) -> Option<String> {
    for candidate in [primary, fallback].into_iter().flatten() {
        let trimmed = candidate.trim();
        if let Ok(ip) = trimmed.parse::<Ipv4Addr>() {
            if is_usable_lan_ipv4(ip) {
                return Some(ip.to_string());
            }
        }
    }
    None
}

fn format_connect_error(
    target_host: &str,
    port: u16,
    detail: &str,
    timed_out: bool,
    client_lan_ips: Option<&[String]>,
) -> String {
    let target_ip = target_host.parse::<Ipv4Addr>().ok();
    let phone_ips: Vec<Ipv4Addr> = client_lan_ips
        .unwrap_or(&[])
        .iter()
        .filter_map(|s| s.trim().parse::<Ipv4Addr>().ok())
        .filter(|ip| is_usable_lan_ipv4(*ip))
        .collect();

    if let Some(t) = target_ip {
        if t.is_loopback() {
            return if timed_out {
                format!(
                    "USB loopback ({target_host}:{port}) timed out. Run: adb reverse tcp:{port} tcp:{port}"
                )
            } else {
                format!(
                    "USB loopback ({target_host}:{port}) failed: {detail}. Run: adb reverse tcp:{port} tcp:{port}"
                )
            };
        }
        if !phone_ips.is_empty() {
            let t_oct = t.octets();
            let same_subnet = phone_ips.iter().any(|p| {
                let po = p.octets();
                po[0] == t_oct[0] && po[1] == t_oct[1] && po[2] == t_oct[2]
            });
            if !same_subnet {
                let p_str = phone_ips
                    .iter()
                    .map(|p| p.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                return format!(
                    "Different network: phone is {p_str}, Mac is {target_host}. Connect both to the same Wi-Fi."
                );
            }
            if timed_out {
                return format!(
                    "Timed out reaching {target_host}:{port} from {}. Detail: {detail}",
                    phone_ips[0]
                );
            }
        }
    }

    if timed_out {
        format!(
            "Timed out reaching {target_host}:{port}. Detail: {detail}"
        )
    } else {
        format!("Cannot reach {target_host}:{port}: {detail}")
    }
}

/// Connects a TCP stream, explicitly binding to the matching local Wi-Fi/Hotspot IPv4
/// when available so Android with 4G/5G active does not misroute RFC1918 LAN/Hotspot
/// traffic (`10.x.x.x`, `192.168.x.x`) over cellular data.
/// Returns `(stream, via_label)` or `(combined_error_detail, timed_out)`.
async fn connect_tcp_bound(
    target_host: &str,
    port: u16,
    timeout: std::time::Duration,
    client_lan_ips: Option<&[String]>,
) -> Result<(TcpStream, String), (String, bool)> {
    let addr_str = format!("{target_host}:{port}");
    let mut bound_err: Option<String> = None;

    if let Ok(target_ip) = target_host.parse::<Ipv4Addr>() {
        if let Some(ips) = client_lan_ips {
            let t_oct = target_ip.octets();
            if let Some(bind_ip) = ips
                .iter()
                .filter_map(|s| s.trim().parse::<Ipv4Addr>().ok())
                .find(|p| {
                    is_usable_lan_ipv4(*p) && {
                        let po = p.octets();
                        po[0] == t_oct[0] && po[1] == t_oct[1] && po[2] == t_oct[2]
                    }
                })
            {
                match tokio::net::TcpSocket::new_v4() {
                    Ok(sock) => match sock.bind(SocketAddr::V4(SocketAddrV4::new(bind_ip, 0))) {
                        Ok(()) => {
                            let target_addr = SocketAddr::V4(SocketAddrV4::new(target_ip, port));
                            match tokio::time::timeout(timeout, sock.connect(target_addr)).await {
                                Ok(Ok(stream)) => {
                                    return Ok((stream, format!("bound({bind_ip})")));
                                }
                                Ok(Err(e)) => {
                                    bound_err = Some(format!("bound({bind_ip}): {e}"));
                                }
                                Err(_) => {
                                    bound_err = Some(format!("bound({bind_ip}): timed out"));
                                }
                            }
                        }
                        Err(e) => {
                            bound_err = Some(format!("bind({bind_ip}): {e}"));
                        }
                    },
                    Err(e) => {
                        bound_err = Some(format!("socket: {e}"));
                    }
                }
            }
        }
    }

    match tokio::time::timeout(timeout, TcpStream::connect(&addr_str)).await {
        Ok(Ok(s)) => Ok((s, "unbound".to_string())),
        Ok(Err(e)) => {
            let msg = match bound_err {
                Some(b) => format!("{b} | unbound: {e}"),
                None => e.to_string(),
            };
            Err((msg, false))
        }
        Err(_) => {
            let msg = match bound_err {
                Some(b) => format!("{b} | unbound: timed out"),
                None => "timed out".to_string(),
            };
            Err((msg, true))
        }
    }
}

pub async fn probe_http_health(
    ip: &str,
    port: u16,
    client_lan_ips: Option<&[String]>,
) -> Option<DiscoveryBeacon> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let addr = format!("{ip}:{port}");
    let (mut stream, _) = connect_tcp_bound(
        ip,
        port,
        std::time::Duration::from_millis(420),
        client_lan_ips,
    )
    .await
    .ok()?;
    let req = format!("GET /health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    tokio::time::timeout(
        std::time::Duration::from_millis(300),
        stream.write_all(req.as_bytes()),
    )
    .await
    .ok()?
    .ok()?;
    let mut buf = [0u8; 1024];
    let n = tokio::time::timeout(
        std::time::Duration::from_millis(450),
        stream.read(&mut buf),
    )
    .await
    .ok()?
    .ok()?;
    let text = std::str::from_utf8(&buf[..n]).ok()?;
    let (_, body) = text.split_once("\r\n\r\n")?;
    serde_json::from_str::<DiscoveryBeacon>(body.trim()).ok()
}

fn guess_subnet_broadcast() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:80").ok()?;
    let ip = match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(v4) => v4,
        _ => return None,
    };
    let o = ip.octets();
    Some(format!("{}.{}.{}.255", o[0], o[1], o[2]))
}
