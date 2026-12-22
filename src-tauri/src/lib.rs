pub mod client;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod protocol;
pub mod qr;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod server;

use crate::client::{ClientPreferences, ClientSnapshot, MobileClient};
use crate::protocol::{
    parse_pair_uri, ButtonAction, DiscoveredHost, MediaCmd, Modifier, MouseBtn, PairUriPayload,
    SpaceCmd, SystemCmd,
};
use std::sync::Arc;
use tauri::{Emitter, Manager, State};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::protocol::{DockApp, NowPlaying};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::server::{HostServer, HostSnapshot};

struct AppState {
    client: Arc<MobileClient>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    server: Arc<HostServer>,
}

// ---------- Cross-platform metadata & helpers ----------

#[tauri::command]
fn get_platform() -> &'static str {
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

#[tauri::command]
fn parse_pair_uri_cmd(raw: String) -> Result<PairUriPayload, String> {
    parse_pair_uri(&raw)
}

#[tauri::command]
async fn send_wol(mac: String, broadcast_ip: Option<String>) -> Result<(), String> {
    client::send_wake_on_lan(&mac, broadcast_ip.as_deref()).await
}

// ---------- Client commands (Android phone/tablet + optional desktop remote) ----------

#[tauri::command]
async fn client_snapshot(state: State<'_, AppState>) -> Result<ClientSnapshot, String> {
    Ok(state.client.snapshot().await)
}

#[tauri::command]
async fn client_discover(
    state: State<'_, AppState>,
    timeout_ms: Option<u64>,
    extra_broadcasts: Option<Vec<String>>,
    lan_ips: Option<Vec<String>>,
) -> Result<Vec<DiscoveredHost>, String> {
    Ok(state
        .client
        .discover_hosts(timeout_ms.unwrap_or(1800), extra_broadcasts, lan_ips)
        .await)
}

#[tauri::command]
async fn client_set_device_name(
    state: State<'_, AppState>,
    device_name: String,
) -> Result<ClientSnapshot, String> {
    Ok(state.client.set_device_name(device_name).await)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn client_connect(
    state: State<'_, AppState>,
    host: String,
    port: u16,
    pin: Option<String>,
    host_id: Option<String>,
    host_name: Option<String>,
    mac_address: Option<String>,
    broadcast_ip: Option<String>,
    client_lan_ips: Option<Vec<String>>,
) -> Result<(), String> {
    state
        .client
        .connect(
            host,
            port,
            pin,
            host_id,
            host_name,
            mac_address,
            broadcast_ip,
            client_lan_ips,
        )
        .await
}

#[tauri::command]
async fn client_connect_uri(
    state: State<'_, AppState>,
    raw: String,
    pin_override: Option<String>,
    client_lan_ips: Option<Vec<String>>,
) -> Result<PairUriPayload, String> {
    let payload = parse_pair_uri(&raw)?;
    let pin = pin_override.or_else(|| payload.pin.clone());
    state
        .client
        .connect(
            payload.host.clone(),
            payload.port,
            pin,
            payload.host_id.clone(),
            payload.host_name.clone(),
            payload.mac_address.clone(),
            payload.broadcast_ip.clone(),
            client_lan_ips,
        )
        .await?;
    Ok(payload)
}

#[tauri::command]
async fn client_probe_host(
    raw: String,
    client_lan_ips: Option<Vec<String>>,
) -> Result<crate::protocol::DiscoveryBeacon, String> {
    let payload = parse_pair_uri(&raw)?;
    client::probe_http_health(&payload.host, payload.port, client_lan_ips.as_deref())
        .await
        .ok_or_else(|| format!("No tliminal host responded at {}:{}", payload.host, payload.port))
}

#[tauri::command]
async fn client_disconnect(state: State<'_, AppState>) -> Result<(), String> {
    state.client.disconnect().await;
    Ok(())
}

#[tauri::command]
async fn client_clear_logs(state: State<'_, AppState>) -> Result<(), String> {
    state.client.clear_logs().await;
    Ok(())
}

#[tauri::command]
async fn client_forget_host(
    state: State<'_, AppState>,
    host_id: String,
) -> Result<ClientSnapshot, String> {
    Ok(state.client.forget_host(&host_id).await)
}

#[tauri::command]
async fn client_update_preferences(
    state: State<'_, AppState>,
    preferences: ClientPreferences,
    device_name: Option<String>,
) -> Result<ClientSnapshot, String> {
    Ok(state
        .client
        .update_preferences(preferences, device_name)
        .await)
}

#[tauri::command]
async fn client_pointer_move(state: State<'_, AppState>, dx: f32, dy: f32) -> Result<(), String> {
    state.client.send_pointer_move(dx, dy).await;
    Ok(())
}

#[tauri::command]
async fn client_scroll(state: State<'_, AppState>, dx: f32, dy: f32) -> Result<(), String> {
    state.client.send_scroll(dx, dy).await;
    Ok(())
}

#[tauri::command]
async fn client_mouse_button(
    state: State<'_, AppState>,
    button: MouseBtn,
    action: ButtonAction,
) -> Result<(), String> {
    state.client.send_mouse_button(button, action).await;
    Ok(())
}

#[tauri::command]
async fn client_key_text(
    state: State<'_, AppState>,
    text: String,
    is_secret: Option<bool>,
) -> Result<(), String> {
    state
        .client
        .send_key_text(text, is_secret.unwrap_or(false))
        .await;
    Ok(())
}

#[tauri::command]
async fn client_key_combo(
    state: State<'_, AppState>,
    key: String,
    modifiers: Option<Vec<Modifier>>,
) -> Result<(), String> {
    state
        .client
        .send_key_combo(key, modifiers.unwrap_or_default())
        .await;
    Ok(())
}

#[tauri::command]
async fn client_key_event(
    state: State<'_, AppState>,
    key: String,
    modifiers: Option<Vec<Modifier>>,
    down: bool,
) -> Result<(), String> {
    state
        .client
        .send_key_event(key, modifiers.unwrap_or_default(), down)
        .await;
    Ok(())
}

#[tauri::command]
async fn client_request_dock(state: State<'_, AppState>) -> Result<(), String> {
    state.client.request_dock().await;
    Ok(())
}

#[tauri::command]
async fn client_activate_app(
    state: State<'_, AppState>,
    bundle_id: Option<String>,
    name: String,
    path: Option<String>,
) -> Result<(), String> {
    state.client.activate_app(bundle_id, name, path).await;
    Ok(())
}

#[tauri::command]
async fn client_space_action(state: State<'_, AppState>, action: SpaceCmd) -> Result<(), String> {
    state.client.space_action(action).await;
    Ok(())
}

#[tauri::command]
async fn client_request_media(state: State<'_, AppState>) -> Result<(), String> {
    state.client.request_media().await;
    Ok(())
}

#[tauri::command]
async fn client_media_action(state: State<'_, AppState>, action: MediaCmd) -> Result<(), String> {
    state.client.media_action(action).await;
    Ok(())
}

#[tauri::command]
async fn client_set_volume(
    state: State<'_, AppState>,
    level: u8,
    muted: Option<bool>,
) -> Result<(), String> {
    state.client.set_volume(level, muted).await;
    Ok(())
}

#[tauri::command]
async fn client_system_action(
    state: State<'_, AppState>,
    action: SystemCmd,
) -> Result<(), String> {
    state.client.system_action(action).await;
    Ok(())
}

// ---------- Desktop host daemon commands ----------

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_snapshot(state: State<'_, AppState>) -> Result<HostSnapshot, String> {
    Ok(state.server.snapshot().await)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_start(state: State<'_, AppState>) -> Result<HostSnapshot, String> {
    state.server.start().await?;
    Ok(state.server.snapshot().await)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_stop(state: State<'_, AppState>) -> Result<HostSnapshot, String> {
    state.server.stop().await;
    Ok(state.server.snapshot().await)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_respond_pair(
    state: State<'_, AppState>,
    request_id: String,
    approve: bool,
) -> Result<HostSnapshot, String> {
    state.server.respond_pair_request(&request_id, approve).await?;
    Ok(state.server.snapshot().await)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_revoke_device(
    state: State<'_, AppState>,
    device_id: String,
) -> Result<HostSnapshot, String> {
    state.server.revoke_device(&device_id).await;
    Ok(state.server.snapshot().await)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_disconnect_client(
    state: State<'_, AppState>,
    device_id: String,
) -> Result<HostSnapshot, String> {
    state.server.disconnect_client(&device_id).await;
    Ok(state.server.snapshot().await)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_rotate_pin(state: State<'_, AppState>) -> Result<HostSnapshot, String> {
    let _ = state.server.rotate_pin().await;
    Ok(state.server.snapshot().await)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_update_settings(
    state: State<'_, AppState>,
    host_name: Option<String>,
    ws_port: Option<u16>,
    require_pin: Option<bool>,
    auto_start: Option<bool>,
    theme: Option<String>,
) -> Result<HostSnapshot, String> {
    state
        .server
        .update_settings(host_name, ws_port, require_pin, auto_start, theme)
        .await
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_clear_logs(state: State<'_, AppState>) -> Result<HostSnapshot, String> {
    state.server.clear_logs().await;
    Ok(state.server.snapshot().await)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_self_test(state: State<'_, AppState>) -> Result<HostSnapshot, String> {
    let _ = state.server.self_test().await;
    Ok(state.server.snapshot().await)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
fn server_open_log_file(state: State<'_, AppState>) -> Result<(), String> {
    let path = state.server.log_file_path();
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(&path);
    #[cfg(target_os = "macos")]
    std::process::Command::new("open")
        .arg("-R")
        .arg(&path)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_clear_devices(state: State<'_, AppState>) -> Result<HostSnapshot, String> {
    state.server.clear_paired_devices().await;
    Ok(state.server.snapshot().await)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
fn server_open_accessibility() -> Result<(), String> {
    server::open_accessibility_settings()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
fn server_request_accessibility() -> bool {
    server::check_accessibility(true)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_dock_preview() -> Result<Vec<DockApp>, String> {
    tokio::task::spawn_blocking(server::get_dock_apps)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_media_preview() -> Result<NowPlaying, String> {
    tokio::task::spawn_blocking(server::get_now_playing)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_activate_app(
    bundle_id: Option<String>,
    name: String,
    path: Option<String>,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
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
    .map_err(|e| e.to_string())?
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_media_action(action: MediaCmd) -> Result<NowPlaying, String> {
    tokio::task::spawn_blocking(move || {
        #[cfg(target_os = "macos")]
        macos::media_action(action);
        #[cfg(not(target_os = "macos"))]
        let _ = action;
        std::thread::sleep(std::time::Duration::from_millis(160));
        server::get_now_playing()
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
async fn server_set_volume(level: u8, muted: Option<bool>) -> Result<NowPlaying, String> {
    tokio::task::spawn_blocking(move || {
        #[cfg(target_os = "macos")]
        macos::set_volume(level, muted)?;
        #[cfg(not(target_os = "macos"))]
        let _ = (level, muted);
        Ok::<NowPlaying, String>(server::get_now_playing())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
fn server_space_action(action: SpaceCmd) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    macos::space_action(action);
    #[cfg(not(target_os = "macos"))]
    let _ = action;
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
fn server_system_action(action: SystemCmd) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::system_action(action);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = action;
        Ok(())
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn setup_tray(app: &tauri::App, server_arc: Arc<HostServer>) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let show_i = MenuItem::with_id(app, "show", "Open tliminal", true, None::<&str>)?;
    let toggle_i = MenuItem::with_id(app, "toggle", "Toggle LAN Server", true, None::<&str>)?;
    let wake_i = MenuItem::with_id(app, "wake_display", "Wake Display", true, None::<&str>)?;
    let quit_i = MenuItem::with_id(app, "quit", "Quit tliminal", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_i, &toggle_i, &wake_i, &quit_i])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("tliminal — LAN Trackpad & Remote")
        .show_menu_on_left_click(false)
        .on_menu_event(move |app_handle, event| match event.id.as_ref() {
            "show" => {
                if let Some(w) = app_handle.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            "toggle" => {
                let srv = Arc::clone(&server_arc);
                tauri::async_runtime::spawn(async move {
                    let snap = srv.snapshot().await;
                    if snap.running {
                        srv.stop().await;
                    } else {
                        let _ = srv.start().await;
                    }
                });
            }
            "wake_display" => {
                #[cfg(target_os = "macos")]
                let _ = macos::system_action(SystemCmd::WakeDisplay);
            }
            "quit" => {
                app_handle.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app_handle = tray.app_handle();
                if let Some(w) = app_handle.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("tliminal"));

            let client = MobileClient::new(app_data_dir.clone());
            let app_handle_c = app.handle().clone();
            let client_listener = Arc::clone(&client);
            tauri::async_runtime::spawn(async move {
                client_listener
                    .set_change_listener(Arc::new(move || {
                        let _ = app_handle_c.emit("client-state-changed", ());
                    }))
                    .await;
            });

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                let server = HostServer::new(app_data_dir);
                let app_handle_s = app.handle().clone();
                let server_listener = Arc::clone(&server);
                let server_autostart = Arc::clone(&server);
                let server_tray = Arc::clone(&server);

                tauri::async_runtime::spawn(async move {
                    server_listener
                        .set_change_listener(Arc::new(move || {
                            let _ = app_handle_s.emit("server-state-changed", ());
                        }))
                        .await;
                    if server_autostart.is_auto_start().await {
                        let _ = server_autostart.start().await;
                    }
                });

                let _ = setup_tray(app, server_tray);
                app.manage(AppState { client, server });
            }

            #[cfg(any(target_os = "android", target_os = "ios"))]
            {
                app.manage(AppState { client });
            }

            Ok(())
        });

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_platform,
            parse_pair_uri_cmd,
            send_wol,
            client_snapshot,
            client_discover,
            client_set_device_name,
            client_connect,
            client_connect_uri,
            client_probe_host,
            client_disconnect,
            client_clear_logs,
            client_forget_host,
            client_update_preferences,
            client_pointer_move,
            client_scroll,
            client_mouse_button,
            client_key_text,
            client_key_combo,
            client_key_event,
            client_request_dock,
            client_activate_app,
            client_space_action,
            client_request_media,
            client_media_action,
            client_set_volume,
            client_system_action,
            server_snapshot,
            server_start,
            server_stop,
            server_respond_pair,
            server_revoke_device,
            server_disconnect_client,
            server_rotate_pin,
            server_update_settings,
            server_clear_logs,
            server_self_test,
            server_open_log_file,
            server_clear_devices,
            server_open_accessibility,
            server_request_accessibility,
            server_dock_preview,
            server_media_preview,
            server_activate_app,
            server_media_action,
            server_set_volume,
            server_space_action,
            server_system_action
        ]);

    #[cfg(any(target_os = "android", target_os = "ios"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        get_platform,
        parse_pair_uri_cmd,
        send_wol,
        client_snapshot,
        client_discover,
        client_set_device_name,
        client_connect,
        client_connect_uri,
        client_probe_host,
        client_disconnect,
        client_clear_logs,
        client_forget_host,
        client_update_preferences,
        client_pointer_move,
        client_scroll,
        client_mouse_button,
        client_key_text,
        client_key_combo,
        client_key_event,
        client_request_dock,
        client_activate_app,
        client_space_action,
        client_request_media,
        client_media_action,
        client_set_volume,
        client_system_action
    ]);

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let app = builder
            .build(tauri::generate_context!())
            .expect("error while building tliminal application");
        app.run(|app_handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    let srv = Arc::clone(&state.server);
                    tauri::async_runtime::block_on(async move {
                        srv.stop().await;
                    });
                }
            }
        });
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    builder
        .run(tauri::generate_context!())
        .expect("error while running tliminal application");
}
