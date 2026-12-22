#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop_e2e {
    use std::time::Duration;
    use tliminal_lib::client::MobileClient;
    use tliminal_lib::server::HostServer;
    use uuid::Uuid;

    fn temp_dir(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("tliminal-e2e-{label}-{}", Uuid::new_v4()))
    }

    #[tokio::test]
    async fn pin_pair_reconnect_ping_and_revoke() {
        let host_dir = temp_dir("host");
        let client_dir = temp_dir("client");

        let server = HostServer::new(host_dir.clone());
        let port = 48921u16;
        let snap = server
            .update_settings(
                Some("Test Mac".to_string()),
                Some(port),
                Some(true),
                Some(false),
                None,
            )
            .await
            .unwrap();
        let pin = snap.pairing_pin.clone();
        server.start().await.expect("server failed to start");

        let client = MobileClient::new(client_dir.clone());

        // 1. Pair with correct PIN
        client
            .connect(
                "127.0.0.1".to_string(),
                port,
                Some(pin),
                None,
                Some("Test Mac".to_string()),
                None,
                None,
                None,
            )
            .await
            .expect("client connect failed");

        let mut connected = false;
        for _ in 0..40 {
            let cs = client.snapshot().await;
            if cs.status == "connected" && cs.rtt_ms.is_some() {
                connected = true;
                assert!(cs
                    .connected_host
                    .as_ref()
                    .and_then(|h| h.auth_token.as_ref())
                    .is_some());
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(connected, "client should connect via PIN and receive pong RTT");

        // 2. Disconnect and reconnect WITHOUT pin using persisted token
        client.disconnect().await;
        client
            .connect(
                "127.0.0.1".to_string(),
                port,
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .await
            .expect("reconnect failed");

        let mut reconnected = false;
        for _ in 0..40 {
            if client.snapshot().await.status == "connected" {
                reconnected = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(reconnected, "client should silently reconnect with saved token");

        // 3. Revoke device from server -> client gets disconnected
        let dev_id = client.snapshot().await.device_id;
        server.revoke_device(&dev_id).await;
        let mut disconnected = false;
        for _ in 0..30 {
            if client.snapshot().await.status == "disconnected" {
                disconnected = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(disconnected, "revoked client should be disconnected");

        server.stop().await;
        let _ = std::fs::remove_dir_all(host_dir);
        let _ = std::fs::remove_dir_all(client_dir);
    }

    #[tokio::test]
    async fn tap_to_pair_approval_flow() {
        let host_dir = temp_dir("approve-host");
        let client_dir = temp_dir("approve-client");

        let server = HostServer::new(host_dir.clone());
        let port = 48922u16;
        server
            .update_settings(
                Some("Approve Mac".to_string()),
                Some(port),
                Some(false),
                Some(false),
                None,
            )
            .await
            .unwrap();
        server.start().await.expect("server failed to start");

        let client = MobileClient::new(client_dir.clone());
        client
            .connect("127.0.0.1".to_string(), port, None, None, None, None, None, None)
            .await
            .expect("connect failed");

        // Wait for server to show pending request
        let mut req_id = None;
        for _ in 0..40 {
            let ss = server.snapshot().await;
            if let Some(p) = ss.pending_pairs.first() {
                req_id = Some(p.request_id.clone());
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let req_id = req_id.expect("server should receive pending pair request");
        let mut awaiting = false;
        for _ in 0..20 {
            if client.snapshot().await.status == "awaiting_approval" {
                awaiting = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(awaiting, "client should transition to awaiting_approval");

        // Approve on Mac
        server.respond_pair_request(&req_id, true).await.unwrap();

        let mut approved = false;
        for _ in 0..40 {
            if client.snapshot().await.status == "connected" {
                approved = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(approved, "client should transition to connected once approved");

        server.stop().await;
        let _ = std::fs::remove_dir_all(host_dir);
        let _ = std::fs::remove_dir_all(client_dir);
    }

    #[tokio::test]
    async fn http_health_and_pair_launcher_page() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let host_dir = temp_dir("http-host");
        let server = HostServer::new(host_dir.clone());
        let port = 48923u16;
        server
            .update_settings(
                Some("mac’s MacBook Pro".to_string()),
                Some(port),
                Some(false),
                Some(false),
                None,
            )
            .await
            .unwrap();
        server.start().await.expect("server failed to start");

        // GET /health
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        s.write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut health_resp = String::new();
        s.read_to_string(&mut health_resp).await.unwrap();
        assert!(health_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(health_resp.contains("\"ws_port\":48923"));

        // GET /pair
        let mut s2 = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        s2.write_all(b"GET /pair?host=127.0.0.1 HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut pair_resp = String::new();
        s2.read_to_string(&mut pair_resp).await.unwrap();
        assert!(pair_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(pair_resp.contains("intent://pair?"));
        assert!(pair_resp.contains("package=com.tliminal.app"));
        assert!(pair_resp.contains("tliminal://pair?"));

        server.stop().await;
        let _ = std::fs::remove_dir_all(host_dir);
    }
}
