//! Zero-dependency Tokio HTTP/1.1 Server (`127.0.0.1:20285`) serving embedded `frontend/*`
//! and the complete `auto-win-dt` REST API + Native `nro-viewer.exe` & Web Canvas live endpoints.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::dt_manager::DtManager;
use crate::store::layout;
use crate::win32::tray;

pub async fn start_http_server(mgr: Arc<DtManager>, base_port: u16) -> Result<u16, String> {
    let mut listener_opt = None;
    let mut bound_port = base_port;
    for p in base_port..=base_port.saturating_add(20) {
        if let Ok(ln) = TcpListener::bind(("127.0.0.1", p)).await {
            listener_opt = Some(ln);
            bound_port = p;
            break;
        }
    }
    let listener = listener_opt.ok_or_else(|| format!("không thể mở cổng HTTP từ {}", base_port))?;

    let url_path = mgr.base_dir.join("data").join("ui.url");
    let _ = std::fs::create_dir_all(mgr.base_dir.join("data"));
    let _ = std::fs::write(&url_path, format!("http://127.0.0.1:{}\n", bound_port));

    tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let m = mgr.clone();
                    tokio::spawn(async move {
                        handle_conn(stream, m).await;
                    });
                }
                Err(_) => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
            }
        }
    });

    Ok(bound_port)
}

async fn handle_conn(mut stream: TcpStream, mgr: Arc<DtManager>) {
    let _ = stream.set_nodelay(true);
    let mut buf = vec![0u8; 8192];
    let mut read_len = 0usize;
    let header_end = loop {
        if read_len == buf.len() {
            if buf.len() >= 1_048_576 {
                return;
            }
            buf.resize(buf.len() * 2, 0);
        }
        let n = match tokio::time::timeout(
            std::time::Duration::from_secs(10),
            stream.read(&mut buf[read_len..]),
        )
        .await
        {
            Ok(Ok(0)) | Err(_) | Ok(Err(_)) => return,
            Ok(Ok(n)) => n,
        };
        read_len += n;
        if let Some(pos) = find_crlf2(&buf[..read_len]) {
            break pos;
        }
    };

    let head_str = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head_str.lines();
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let raw_target = parts.next().unwrap_or("/").to_string();

    let mut content_len = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().unwrap_or(0).min(4 * 1024 * 1024);
            }
        }
    }

    let body_start = header_end + 4;
    let mut body_bytes = buf[body_start..read_len].to_vec();
    while body_bytes.len() < content_len {
        let mut chunk = vec![0u8; (content_len - body_bytes.len()).min(16384)];
        match tokio::time::timeout(std::time::Duration::from_secs(10), stream.read(&mut chunk)).await {
            Ok(Ok(0)) | Err(_) | Ok(Err(_)) => break,
            Ok(Ok(n)) => body_bytes.extend_from_slice(&chunk[..n]),
        }
    }

    let (path, query_str) = match raw_target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (raw_target.as_str(), ""),
    };
    let query = parse_query(query_str);

    if method == "OPTIONS" {
        write_resp(&mut stream, 204, "text/plain", &[], &[]).await;
        return;
    }

    let body_json: Value = if body_bytes.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&body_bytes).unwrap_or_else(|_| json!({}))
    };

    match (method.as_str(), path) {
        ("GET", "/api/state") => {
            let v = mgr.build_state_json();
            write_json(&mut stream, 200, &v).await;
        }
        ("POST", "/api/accounts/add") => match mgr.add_accounts(&body_json) {
            Ok(v) => write_json(&mut stream, 200, &v).await,
            Err(e) => write_json(&mut stream, 400, &json!({ "ok": false, "error": e })).await,
        },
        ("POST", "/api/accounts/update") => match mgr.update_account(&body_json) {
            Ok(v) => write_json(&mut stream, 200, &v).await,
            Err(e) => write_json(&mut stream, 400, &json!({ "ok": false, "error": e })).await,
        },
        ("POST", "/api/accounts/delete") => {
            let v = mgr.delete_accounts(&body_json);
            write_json(&mut stream, 200, &v).await;
        }
        ("POST", "/api/accounts/action") => {
            let v = mgr.account_action(&body_json).await;
            write_json(&mut stream, 200, &v).await;
        }
        ("POST", "/api/config/features") => {
            let v = mgr.update_features(&body_json);
            write_json(&mut stream, 200, &v).await;
        }
        ("POST", "/api/batch") => {
            let v = mgr.update_batch(&body_json);
            write_json(&mut stream, 200, &v).await;
        }
        ("POST", "/api/gear") => match mgr.gear_action(&body_json) {
            Ok(v) => write_json(&mut stream, 200, &v).await,
            Err(e) => write_json(&mut stream, 400, &json!({ "ok": false, "error": e })).await,
        },
        ("GET", "/api/bag") => {
            let id = query.get("id").map(|s| s.as_str()).unwrap_or("");
            let v = mgr.build_bag_json(id);
            write_json(&mut stream, 200, &v).await;
        }
        ("GET", "/api/logs") => {
            let id = query.get("id").map(|s| s.as_str()).unwrap_or("");
            let v = mgr.get_logs_json(id);
            write_json(&mut stream, 200, &v).await;
        }
        ("GET", "/api/live/json") => {
            let id = query.get("id").map(|s| s.as_str()).unwrap_or("");
            if let Some(raw_line) = mgr.hub.latest_viewer_frame(id) {
                write_resp(&mut stream, 200, "application/json; charset=utf-8", raw_line.as_bytes(), &[]).await;
            } else {
                write_json(&mut stream, 200, &json!({ "waiting": true, "id": id })).await;
            }
        }
        ("POST", "/api/live/open") => {
            let id = body_json.get("id").and_then(|v| v.as_str()).unwrap_or("");
            match mgr.open_native_viewer(id) {
                Ok(()) => write_json(&mut stream, 200, &json!({ "ok": true })).await,
                Err(e) => write_json(&mut stream, 400, &json!({ "ok": false, "error": e })).await,
            }
        }
        ("POST", "/api/live/grid") => {
            mgr.arrange_native_viewers();
            write_json(&mut stream, 200, &json!({ "ok": true })).await;
        }
        ("POST", "/api/live/close") => {
            let id = body_json.get("id").and_then(|v| v.as_str()).unwrap_or("");
            mgr.detach_web_live(id);
            write_json(&mut stream, 200, &json!({ "ok": true })).await;
        }
        ("POST", "/api/live/input") => {
            mgr.send_live_input(&body_json);
            write_json(&mut stream, 200, &json!({ "ok": true })).await;
        }
        ("POST", "/api/sys/trim") => {
            let v = mgr.trim_ram();
            write_json(&mut stream, 200, &v).await;
        }
        ("POST", "/api/sys/quit") => {
            write_json(&mut stream, 200, &json!({ "ok": true })).await;
            tray::request_tray_quit();
        }
        ("GET", "/api/sys/export-nr") => {
            let (filename, csv) = mgr.export_nr_csv();
            let cd = format!("attachment; filename=\"{}\"", filename);
            write_resp(
                &mut stream,
                200,
                "text/csv; charset=utf-8",
                csv.as_bytes(),
                &[("Content-Disposition", cd.as_str())],
            )
            .await;
        }
        ("POST", "/api/captcha/check") => {
            let v = mgr.check_captcha(&body_json).await;
            write_json(&mut stream, 200, &v).await;
        }
        ("GET", "/favicon.ico") => {
            write_resp(&mut stream, 200, "image/x-icon", layout::APP_ICON_BYTES, &[]).await;
        }
        ("GET", _) => {
            let rel = if path == "/" || path.is_empty() {
                "index.html"
            } else {
                path.trim_start_matches('/')
            };
            if let Some((bytes, mime)) = layout::lookup_frontend_asset(rel) {
                write_resp(&mut stream, 200, mime, bytes, &[]).await;
            } else {
                write_resp(&mut stream, 404, "text/plain", b"Not Found", &[]).await;
            }
        }
        _ => {
            write_json(&mut stream, 404, &json!({ "ok": false, "error": "Not Found" })).await;
        }
    }
}

fn find_crlf2(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(pct_decode(k), pct_decode(v));
        }
    }
    map
}

fn pct_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(hex) = std::str::from_utf8(&b[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            out.push(b[i]);
            i += 1;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

async fn write_json(stream: &mut TcpStream, code: u16, v: &Value) {
    let body = serde_json::to_vec(v).unwrap_or_else(|_| b"{}".to_vec());
    write_resp(stream, code, "application/json; charset=utf-8", &body, &[]).await;
}

async fn write_resp(
    stream: &mut TcpStream,
    code: u16,
    mime: &str,
    body: &[u8],
    extra: &[(&str, &str)],
) {
    let status = match code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Error",
    };
    let mut hdr = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n",
        code,
        status,
        mime,
        body.len()
    );
    for (k, v) in extra {
        hdr.push_str(&format!("{}: {}\r\n", k, v));
    }
    hdr.push_str("\r\n");
    let _ = stream.write_all(hdr.as_bytes()).await;
    if !body.is_empty() {
        let _ = stream.write_all(body).await;
    }
    let _ = stream.flush().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn http_rest_contract_add_state_features_export_delete() {
        let tmp = std::env::temp_dir().join(format!("modx_windt_http_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let mgr = DtManager::new(tmp.clone(), 0);
        let port = start_http_server(mgr.clone(), 29285).await.unwrap();

        // 1. Add pair via POST /api/accounts/add
        let add_resp = http_req(
            port,
            "POST",
            "/api/accounts/add",
            r#"{"mainUser":"tmain@ex.com","mainPass":"p1","subUser":"0999888777","subPass":"p2","server":21,"proxyMode":"1","proxy":""}"#,
        )
        .await;
        assert!(add_resp.contains("\"ok\":true"), "add failed: {}", add_resp);

        // 2. GET /api/state verifies pair + Super 3 server name
        let st_resp = http_req(port, "GET", "/api/state", "").await;
        assert!(st_resp.contains("tmain@ex.com"));
        assert!(st_resp.contains("Super 3"));

        // 3. GET /api/sys/export-nr returns UTF-8 BOM CSV
        let csv_resp = http_req(port, "GET", "/api/sys/export-nr", "").await;
        assert!(csv_resp.contains("ThongKe_NgocRong_") || csv_resp.contains("TỔNG"));

        // 4. POST /api/accounts/delete cleans up main + unshared sub
        let del_resp = http_req(port, "POST", "/api/accounts/delete", r#"{"ids":["acc1"]}"#).await;
        assert!(del_resp.contains("\"deleted\":2"), "del resp: {}", del_resp);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    async fn http_req(port: u16, method: &str, path: &str, body: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let req = format!(
            "{} {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            method,
            path,
            port,
            body.len(),
            body
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).await.unwrap();
        String::from_utf8_lossy(&out).to_string()
    }
}
