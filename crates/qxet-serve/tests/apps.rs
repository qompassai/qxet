//! The MCP Apps surface's protocol proof (SEP-1865).
//!
//! A scripted client drives the real binary over stdio through
//! two sessions against a fixture store:
//! - Session A declares `io.modelcontextprotocol/ui` in its
//!   client capabilities: discover must advertise the extension
//!   back, the store manifest must be listable and readable as
//!   a `ui://` resource with the Apps MIME type, rendered from
//!   the fixture store's live contents, and `store_list` must
//!   carry the `_meta.ui.resourceUri` link on its definition.
//! - Session B withholds the extension: `store_list` must
//!   still return the complete result as ordinary text,
//!   byte-identical to session A's — the App is an
//!   enhancement, never the only path.
//!
//! Plus adversarial reads: an unknown `ui://` URI is a typed
//! refusal, a URI-less read is refused at the era guard, and a
//! markup-carrying store path cannot break out of the page's
//! embedded data block. (The synthetic-payload case is a unit
//! test in src/app.rs.)
//!
//! The fixture store lives under a directory named `<` /
//! `script>` so its root path — rendered into the page's
//! payload by `store_list` — contains the literal string
//! `</script>`.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use serde_json::{json, Value};

use qxet_serve::app;
use qxet_serve::dispatch::{dispatch, ServeDefaults};

const PV: &str = "2026-07-28";

/// The fixture: a store holding one artifact whose file name
/// carries markup, under a markup-carrying directory path.
struct Fixture {
    root: PathBuf,
    store_dir: PathBuf,
}

fn fixture(tag: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("qxet-apps-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store_dir = root.join("<").join("script>").join("store");
    std::fs::create_dir_all(&store_dir).unwrap();
    let defaults = ServeDefaults::default();
    dispatch(
        &defaults,
        "store_init",
        &json!({"dir": store_dir.to_str().unwrap()}),
    )
    .expect("fixture store_init");
    let source = root.join("evil<script>alert(1).txt");
    std::fs::write(&source, b"qxet apps fixture payload\n").unwrap();
    dispatch(
        &defaults,
        "store_put",
        &json!({"path": source.to_str().unwrap(), "store": store_dir.to_str().unwrap()}),
    )
    .expect("fixture store_put");
    Fixture { root, store_dir }
}

fn meta(client_capabilities: Value) -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": PV,
        "io.modelcontextprotocol/clientInfo": {"name": "qxet-apps-test", "version": "1.0"},
        "io.modelcontextprotocol/clientCapabilities": client_capabilities
    })
}

fn ui_caps() -> Value {
    json!({"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}})
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
    next_id: i64,
}

impl Client {
    fn spawn(fx: &Fixture) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qxet-serve"))
            .arg("mcp")
            .env("QXET_STORE", &fx.store_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn qxet-serve mcp");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(l) => {
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        Client {
            child,
            stdin,
            rx,
            next_id: 0,
        }
    }

    fn request(&mut self, method: &str, params: Value, caps: &Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let mut params = params;
        params
            .as_object_mut()
            .unwrap()
            .insert("_meta".to_string(), meta(caps.clone()));
        let frame = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let mut line = serde_json::to_string(&frame).unwrap();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).unwrap();
        self.stdin.flush().unwrap();
        loop {
            let line = self
                .rx
                .recv_timeout(Duration::from_secs(30))
                .unwrap_or_else(|_| panic!("no response to {method} within 30s"));
            let frame: Value = serde_json::from_str(&line).expect("response is JSON");
            if frame["id"] == json!(id) {
                return frame;
            }
        }
    }

    fn discover(&mut self, caps: &Value) -> Value {
        let frame = self.request("server/discover", json!({}), caps);
        assert!(frame.get("result").is_some(), "discover failed: {frame}");
        frame["result"].clone()
    }

    fn list_text(&mut self, caps: &Value) -> String {
        let frame = self.request(
            "tools/call",
            json!({"name": "store_list", "arguments": {}}),
            caps,
        );
        let result = frame
            .get("result")
            .unwrap_or_else(|| panic!("no result: {frame}"));
        assert_ne!(
            result.get("isError").and_then(Value::as_bool),
            Some(true),
            "store_list errored: {frame}"
        );
        result["content"][0]["text"]
            .as_str()
            .expect("text content")
            .to_string()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

// ---------- validation half ----------

#[test]
fn apps_session_negotiates_fetches_and_falls_back() {
    let fx = fixture("proto");
    let caps_a = ui_caps();

    // Session A — the client declares the Apps extension.
    let mut a = Client::spawn(&fx);
    let discovered = a.discover(&caps_a);
    let extensions = &discovered["capabilities"]["extensions"];
    assert_eq!(
        extensions["io.modelcontextprotocol/ui"]["mimeTypes"],
        json!(["text/html;profile=mcp-app"]),
        "discover advertises the Apps extension: {discovered}"
    );
    assert!(
        discovered["capabilities"]["resources"].is_object(),
        "resources capability advertised"
    );

    let frame = a.request("tools/list", json!({}), &caps_a);
    let tools = frame["result"]["tools"].as_array().expect("tools array");
    let list_tool = tools
        .iter()
        .find(|t| t["name"] == "store_list")
        .expect("store_list served");
    assert_eq!(
        list_tool["_meta"]["ui"]["resourceUri"],
        app::STORE_URI,
        "the tool links its App resource"
    );

    let text_a = a.list_text(&caps_a);
    assert!(
        text_a.contains("evil<script>alert(1).txt"),
        "store_list returns the fixture artifact: {text_a}"
    );

    let frame = a.request("resources/list", json!({}), &caps_a);
    let resources = frame["result"]["resources"]
        .as_array()
        .expect("resources array");
    assert_eq!(resources.len(), 1, "exactly the store-manifest resource");
    let resource = &resources[0];
    assert_eq!(resource["uri"], app::STORE_URI);
    assert_eq!(resource["mimeType"], app::APP_MIME_TYPE);
    assert_eq!(
        resource["_meta"]["ui"]["csp"]["connectDomains"],
        json!([]),
        "resource _meta.ui carries the no-external-origins CSP"
    );
    assert_eq!(
        resource["_meta"]["ui"]["permissions"],
        json!({}),
        "no host permissions requested"
    );

    let frame = a.request("resources/read", json!({"uri": app::STORE_URI}), &caps_a);
    let contents = frame["result"]["contents"]
        .as_array()
        .expect("contents array");
    assert_eq!(contents.len(), 1);
    assert_eq!(contents[0]["mimeType"], app::APP_MIME_TYPE);
    let html = contents[0]["text"].as_str().expect("html text");
    assert!(html.contains("id=\"store-data\""), "payload block present");
    assert!(
        html.contains("\\u003c/script>"),
        "the markup store path is escaped in the payload: {html}"
    );
    assert_eq!(
        html.matches("</script>").count(),
        2,
        "the payload cannot close the embedded block"
    );
    assert!(
        html.contains("\"count\":1"),
        "the live manifest renders in the payload: {html}"
    );
    assert!(
        html.contains("evil\\u003cscript>alert(1).txt"),
        "the fixture artifact renders in the payload: {html}"
    );
    drop(a);

    // Session B — the client withholds the extension entirely.
    let mut b = Client::spawn(&fx);
    b.discover(&json!({}));
    let text_b = b.list_text(&json!({}));
    assert_eq!(
        text_a, text_b,
        "the store_list text is byte-identical with and without the extension"
    );
    drop(b);
    let _ = std::fs::remove_dir_all(&fx.root);
}

// ---------- adversarial half ----------

#[test]
fn unknown_resource_read_is_a_typed_refusal() {
    let fx = fixture("unknown");
    let mut s = Client::spawn(&fx);
    s.discover(&json!({}));
    let frame = s.request(
        "resources/read",
        json!({"uri": "ui://qxet/nope"}),
        &json!({}),
    );
    let error = frame.get("error").expect("error frame");
    assert_eq!(error["code"], -32602, "invalid params: {frame}");
    assert!(
        error["message"]
            .as_str()
            .unwrap_or("")
            .contains("unknown resource: ui://qxet/nope"),
        "message names the refused URI: {frame}"
    );
    drop(s);
    let _ = std::fs::remove_dir_all(&fx.root);
}

#[test]
fn read_without_uri_is_refused_at_the_guard() {
    let fx = fixture("guard");
    let mut s = Client::spawn(&fx);
    s.discover(&json!({}));
    let frame = s.request("resources/read", json!({}), &json!({}));
    let error = frame.get("error").expect("error frame");
    assert_eq!(error["code"], -32602, "guard params error: {frame}");
    assert_eq!(error["message"], "resources/read requires a uri");
    drop(s);
    let _ = std::fs::remove_dir_all(&fx.root);
}
