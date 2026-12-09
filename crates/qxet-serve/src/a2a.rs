//! The A2A face: an HTTP JSON-RPC server in the fleet's A2A
//! dialect (phlow-a2a's shapes: hand-rolled std::net HTTP, one
//! request per connection, the agent card at
//! `/.well-known/agent-card.json`, task states under their
//! `TASK_STATE_*` names).
//!
//! Operations ride as tasks: a `message/send` whose message
//! carries a data part `{"tool": "<name>", "arguments": {...}}`
//! dispatches through the same `dispatch` the MCP tools use, and
//! the result returns as the task's artifact. Execution is
//! synchronous — a task is terminal when `message/send` returns —
//! so `tasks/cancel` on an existing task answers the spec's
//! not-cancelable error, and on an unknown id the not-found error.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::card;
use crate::dispatch::{self, ServeDefaults};

/// Default loopback bind for the A2A face.
pub const DEFAULT_BIND: &str = "127.0.0.1:8735";
/// The card's A2A interface URL at the default bind.
pub const DEFAULT_URL: &str = "http://127.0.0.1:8735/";

const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
const MAX_PARTS: usize = 64;
const MAX_TEXT_BYTES: usize = 256 * 1024;

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;
const TASK_NOT_FOUND: i32 = -32001;
const TASK_NOT_CANCELABLE: i32 = -32002;

// ---------- task store ----------

struct Store {
    tasks: Mutex<BTreeMap<String, Value>>,
    counter: AtomicU64,
}

impl Store {
    fn new() -> Arc<Self> {
        Arc::new(Store {
            tasks: Mutex::new(BTreeMap::new()),
            counter: AtomicU64::new(0),
        })
    }
    fn next_id(&self) -> String {
        let n = self.counter.fetch_add(1, Ordering::SeqCst) + 1;
        format!("task-{n:06}")
    }
    fn put(&self, task: Value) {
        let id = task["id"].as_str().unwrap_or_default().to_string();
        self.tasks.lock().unwrap().insert(id, task);
    }
    fn get(&self, id: &str) -> Option<Value> {
        self.tasks.lock().unwrap().get(id).cloned()
    }
    fn all(&self) -> Vec<Value> {
        self.tasks.lock().unwrap().values().cloned().collect()
    }
}

/// RFC 3339 UTC timestamp for the current instant.
fn now_rfc3339() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ---------- JSON-RPC ----------

fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn rpc_result(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn agent_text_part(text: &str) -> Value {
    json!({"text": text})
}

fn status(state: &str, message: Option<Value>) -> Value {
    let mut s = json!({"state": state, "timestamp": now_rfc3339()});
    if let Some(m) = message {
        s["message"] = m;
    }
    s
}

fn agent_message(text: &str) -> Value {
    json!({
        "messageId": format!("msg-{}", now_rfc3339()),
        "role": "ROLE_AGENT",
        "parts": [agent_text_part(text)]
    })
}

/// Validate an inbound A2A message and extract the requested
/// (tool, arguments). Shape failures are protocol-level
/// (`Err` → -32602); a well-formed message that simply does not
/// name a tool is a domain outcome (`Ok(None)`) the task records
/// as FAILED with instructions, not a protocol error.
fn parse_send(params: &Value) -> Result<(String, Option<(String, Value)>), String> {
    let message = params
        .get("message")
        .filter(|m| m.is_object())
        .ok_or("params.message is required and must be an object")?;
    let message_id = message
        .get("messageId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or("message.messageId must be a non-empty string")?;
    let _ = message_id;
    let parts = message
        .get("parts")
        .and_then(Value::as_array)
        .ok_or("message.parts is required and must be an array")?;
    if parts.is_empty() || parts.len() > MAX_PARTS {
        return Err(format!(
            "message.parts must carry 1..={MAX_PARTS} parts, got {}",
            parts.len()
        ));
    }
    let mut call: Option<(String, Value)> = None;
    for part in parts {
        if !part.is_object() {
            return Err("every message part must be an object".to_string());
        }
        if let Some(text) = part.get("text") {
            let text = text
                .as_str()
                .ok_or("a text part's `text` must be a string")?;
            if text.len() > MAX_TEXT_BYTES {
                return Err(format!(
                    "text part has {} bytes; the bound is {MAX_TEXT_BYTES}",
                    text.len()
                ));
            }
        }
        if let Some(data) = part.get("data") {
            if let Some(tool) = data.get("tool").and_then(Value::as_str) {
                let arguments = data.get("arguments").cloned().unwrap_or_else(|| json!({}));
                if !arguments.is_object() {
                    return Err("the tool data part's `arguments` must be an object".to_string());
                }
                call = Some((tool.to_string(), arguments));
            }
        }
    }
    let context_id = message
        .get("contextId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("default")
        .to_string();
    Ok((context_id, call))
}

fn handle_send(
    store: &Store,
    defaults: &ServeDefaults,
    params: &Value,
) -> Result<Value, (i32, String)> {
    let (context_id, call) = parse_send(params).map_err(|e| (INVALID_PARAMS, e))?;
    let id = store.next_id();
    let mut task = json!({
        "id": id,
        "contextId": context_id,
        "status": status("TASK_STATE_SUBMITTED", None),
        "artifacts": [],
        "history": []
    });
    let Some((tool, arguments)) = call else {
        task["status"] = status(
            "TASK_STATE_FAILED",
            Some(agent_message(
                "no operation requested: send a data part {\"tool\": \"<name>\", \"arguments\": {...}} naming one of qxet's tools (store_init, store_put, store_get, store_list, store_verify, store_gc, selftest)",
            )),
        );
        store.put(task.clone());
        return Ok(task);
    };
    task["status"] = status("TASK_STATE_WORKING", None);
    match dispatch::dispatch(defaults, &tool, &arguments) {
        Ok(result) => {
            task["status"] = status("TASK_STATE_COMPLETED", None);
            task["artifacts"] = json!([{
                "artifactId": "artifact-1",
                "name": tool,
                "description": "tool result",
                "parts": [{"data": result}]
            }]);
        }
        Err(e) => {
            task["status"] = status("TASK_STATE_FAILED", Some(agent_message(&e.to_payload())));
        }
    }
    store.put(task.clone());
    Ok(task)
}

fn handle_rpc(store: &Store, defaults: &ServeDefaults, frame: &Value) -> Value {
    let Some(object) = frame.as_object() else {
        return rpc_error(
            &Value::Null,
            INVALID_REQUEST,
            "request must be a JSON object",
        );
    };
    let id = object.get("id").cloned().unwrap_or(Value::Null);
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return rpc_error(&id, INVALID_REQUEST, "request must carry a string method");
    };
    let params = object.get("params").cloned().unwrap_or_else(|| json!({}));
    match method {
        "message/send" | "SendMessage" => match handle_send(store, defaults, &params) {
            Ok(task) => rpc_result(&id, task),
            Err((code, message)) => rpc_error(&id, code, &message),
        },
        "tasks/get" | "GetTask" => {
            let tid = params
                .get("id")
                .or_else(|| params.get("taskId"))
                .and_then(Value::as_str)
                .unwrap_or("");
            match store.get(tid) {
                Some(task) => rpc_result(&id, task),
                None => rpc_error(&id, TASK_NOT_FOUND, &format!("task not found: {tid}")),
            }
        }
        "tasks/list" | "ListTasks" => {
            let tasks = store.all();
            rpc_result(
                &id,
                json!({"tasks": tasks, "totalSize": tasks.len(), "pageSize": tasks.len(), "nextPageToken": ""}),
            )
        }
        "tasks/cancel" | "CancelTask" => {
            let tid = params
                .get("id")
                .or_else(|| params.get("taskId"))
                .and_then(Value::as_str)
                .unwrap_or("");
            match store.get(tid) {
                Some(_) => rpc_error(
                    &id,
                    TASK_NOT_CANCELABLE,
                    "task is already in a terminal state (qxet executes synchronously)",
                ),
                None => rpc_error(&id, TASK_NOT_FOUND, &format!("task not found: {tid}")),
            }
        }
        _ => rpc_error(&id, METHOD_NOT_FOUND, "method not found"),
    }
}

// ---------- HTTP plumbing (deliberately minimal) ----------

fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<(String, String, Vec<u8>)>> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > MAX_BODY_BYTES {
            return Ok(None);
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }
    if content_length > MAX_BODY_BYTES {
        return Ok(None);
    }
    let mut body = buf[header_end..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);
    Ok(Some((method, path, body)))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn respond(stream: &mut TcpStream, status: u16, reason: &str, body: &Value) {
    let text = serde_json::to_string(body).unwrap_or_default();
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        text.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(text.as_bytes());
    let _ = stream.flush();
}

fn handle_connection(
    store: &Store,
    defaults: &ServeDefaults,
    base_url: &str,
    mut stream: TcpStream,
) {
    let Ok(Some((method, path, body))) = read_request(&mut stream) else {
        return;
    };
    match (method.as_str(), path.as_str()) {
        ("GET", "/.well-known/agent-card.json") => {
            respond(&mut stream, 200, "OK", &card::agent_card(Some(base_url)));
        }
        ("POST", "/" | "/a2a") => {
            let frame: Value = match serde_json::from_slice(&body) {
                Ok(v) => v,
                Err(_) => {
                    respond(
                        &mut stream,
                        200,
                        "OK",
                        &rpc_error(&Value::Null, PARSE_ERROR, "parse error"),
                    );
                    return;
                }
            };
            let reply = handle_rpc(store, defaults, &frame);
            respond(&mut stream, 200, "OK", &reply);
        }
        _ => {
            respond(
                &mut stream,
                404,
                "Not Found",
                &json!({"error": "not found"}),
            );
        }
    }
}

/// Serve the A2A face until the process ends. `bind` defaults to
/// the loopback [`DEFAULT_BIND`].
pub fn serve(bind: Option<&str>, defaults: &ServeDefaults) -> Result<(), String> {
    let bind = bind.unwrap_or(DEFAULT_BIND);
    let listener = TcpListener::bind(bind).map_err(|e| format!("bind {bind}: {e}"))?;
    let base_url = format!("http://{bind}/");
    eprintln!("qxet-serve a2a: listening on {base_url}");
    let store = Store::new();
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let store = Arc::clone(&store);
                let base_url = base_url.clone();
                let defaults = defaults.clone();
                std::thread::spawn(move || handle_connection(&store, &defaults, &base_url, stream));
            }
            Err(_) => continue,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> ServeDefaults {
        ServeDefaults::default()
    }

    fn send_frame(store: &Store, params: Value) -> Value {
        handle_rpc(
            store,
            &defaults(),
            &json!({"jsonrpc": "2.0", "id": 1, "method": "message/send", "params": params}),
        )
    }

    #[test]
    fn send_without_tool_fails_the_task_with_instructions() {
        let store = Store::new();
        let reply = send_frame(
            &store,
            json!({"message": {"messageId": "m1", "role": "ROLE_USER", "parts": [{"text": "hello"}]}}),
        );
        assert_eq!(reply["result"]["status"]["state"], "TASK_STATE_FAILED");
        let text = reply["result"]["status"]["message"]["parts"][0]["text"]
            .as_str()
            .unwrap();
        assert!(text.contains("no operation requested"));
    }

    #[test]
    fn send_with_tool_completes_and_stores_the_task() {
        let store = Store::new();
        let reply = send_frame(
            &store,
            json!({"message": {"messageId": "m2", "role": "ROLE_USER", "parts": [
                {"data": {"tool": "selftest", "arguments": {}}}
            ]}}),
        );
        let task = &reply["result"];
        assert_eq!(task["status"]["state"], "TASK_STATE_COMPLETED");
        assert_eq!(task["artifacts"][0]["name"], "selftest");
        assert_eq!(task["artifacts"][0]["parts"][0]["data"]["pass"], true);
        let got = handle_rpc(
            &store,
            &defaults(),
            &json!({"jsonrpc": "2.0", "id": 2, "method": "tasks/get", "params": {"id": task["id"]}}),
        );
        assert_eq!(got["result"]["id"], task["id"]);
    }

    #[test]
    fn malformed_sends_are_protocol_errors() {
        let store = Store::new();
        for params in [
            json!({}),
            json!({"message": {"parts": [{"text": "x"}]}}),
            json!({"message": {"messageId": "m", "parts": []}}),
            json!({"message": {"messageId": "m", "parts": [{"data": {"tool": "store_list", "arguments": []}}]}}),
        ] {
            let reply = send_frame(&store, params.clone());
            assert_eq!(
                reply["error"]["code"], INVALID_PARAMS,
                "params {params} must be refused"
            );
        }
    }

    #[test]
    fn unknown_task_and_terminal_cancel_are_typed_errors() {
        let store = Store::new();
        let got = handle_rpc(
            &store,
            &defaults(),
            &json!({"jsonrpc": "2.0", "id": 1, "method": "tasks/get", "params": {"id": "task-999999"}}),
        );
        assert_eq!(got["error"]["code"], TASK_NOT_FOUND);
        let reply = send_frame(
            &store,
            json!({"message": {"messageId": "m3", "role": "ROLE_USER", "parts": [
                {"data": {"tool": "selftest", "arguments": {}}}
            ]}}),
        );
        let cancel = handle_rpc(
            &store,
            &defaults(),
            &json!({"jsonrpc": "2.0", "id": 3, "method": "tasks/cancel",
                    "params": {"id": reply["result"]["id"]}}),
        );
        assert_eq!(cancel["error"]["code"], TASK_NOT_CANCELABLE);
    }

    #[test]
    fn unknown_method_is_method_not_found() {
        let store = Store::new();
        let reply = handle_rpc(
            &store,
            &defaults(),
            &json!({"jsonrpc": "2.0", "id": 1, "method": "message/stream", "params": {}}),
        );
        assert_eq!(reply["error"]["code"], METHOD_NOT_FOUND);
    }
}
