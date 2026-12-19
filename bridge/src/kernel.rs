// kernel.rs — HTTP contract to the memory kernel (X-Tenant-ID header,
// optional x-umem-internal-token, JSON bodies).

use crate::config::Config;
use serde_json::Value;

fn with_headers(mut req: minreq::Request, cfg: &Config, json: bool) -> minreq::Request {
    req = req.with_header("X-Tenant-ID", &cfg.tenant);
    if let Some(ref tok) = cfg.kernel_token {
        req = req.with_header("x-umem-internal-token", tok);
    }
    if json {
        req = req.with_header("Content-Type", "application/json");
    }
    req.with_timeout(60)
}

pub fn get(cfg: &Config, path: &str) -> Result<Value, String> {
    let url = format!("{}{}", cfg.kernel_url, path);
    let req = with_headers(minreq::get(&url), cfg, false);
    let resp = req
        .send()
        .map_err(|e| format!("kernel get {}: {}", path, e))?;
    if resp.status_code != 200 {
        return Err(format!("kernel {path}: HTTP {}", resp.status_code));
    }
    let txt = resp
        .as_str()
        .map_err(|e| format!("kernel get {}: body is not utf8: {}", path, e))?
        .to_string();
    serde_json::from_str(&txt).map_err(|e| format!("kernel {}: response is not JSON: {}", path, e))
}

pub fn post(cfg: &Config, path: &str, body: &Value) -> Result<Value, String> {
    let url = format!("{}{}", cfg.kernel_url, path);
    let req = with_headers(minreq::post(&url), cfg, true)
        .with_json(body)
        .map_err(|e| format!("kernel post {}: {}", path, e))?;
    let resp = req
        .send()
        .map_err(|e| format!("kernel post {}: {}", path, e))?;

    if resp.status_code != 200 {
        return Err(format!("kernel {path}: HTTP {}", resp.status_code));
    }
    let txt = resp
        .as_str()
        .map_err(|e| format!("kernel post {}: body is not utf8: {}", path, e))?
        .to_string();
    let v: Value = serde_json::from_str(&txt)
        .map_err(|e| format!("kernel {}: response is not JSON: {}", path, e))?;
    if v["success"] == false || !v["error"].is_null() {
        return Err(format!("kernel rejected {path}"));
    }
    Ok(v)
}

pub fn health(cfg: &Config) -> Result<Value, String> {
    get(cfg, "/health")
}

/// Session start (one session per note path).
pub fn session_start(cfg: &Config, session_id: &str) -> Result<Value, String> {
    post(
        cfg,
        "/session/start",
        &serde_json::json!({"sessionId": session_id}),
    )
}

/// Batch write: the kernel must acknowledge exactly the expected number of messages.
pub fn message_batch(cfg: &Config, messages: &[Value]) -> Result<Value, String> {
    let r = post(
        cfg,
        "/message/batch",
        &serde_json::json!({"messages": messages}),
    )?;
    check_batch(&r, messages.len())?;
    Ok(r)
}
fn check_batch(r: &Value, n: usize) -> Result<(), String> {
    if r["processed"].as_u64() != Some(n as u64) || r["failed"].as_u64() != Some(0) {
        return Err(format!("Expected {n} confirmed writes and zero failures"));
    }
    Ok(())
}
#[test]
fn partial_or_missing_counts_are_errors() {
    use serde_json::json;
    assert!(check_batch(&json!({"processed":2,"failed":0}), 2).is_ok());
    for r in [
        json!({"processed":1,"failed":0}),
        json!({"processed":2,"failed":1}),
        json!({"processed":2}),
    ] {
        assert!(check_batch(&r, 2).is_err());
    }
}
