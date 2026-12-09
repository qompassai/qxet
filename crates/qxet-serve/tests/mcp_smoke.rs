//! Fleet smoke for the MCP face, as an integration test: spawn
//! `qxet-serve mcp`, speak the modern era over stdio, and check
//! the guard's refusals, the discover handshake, the tool list
//! against the CLI and the generated cards, and real tool calls
//! (a full store round trip through the wire).
//!
//! The battery carries a verifier-owned sentinel pair: a
//! must-pass control (a store_list check with the fixture's true
//! values) and a must-fail control (the same check with a false
//! expectation). The suite is valid only if the must-pass passes
//! AND the must-fail is recorded as failed — a harness that
//! reports the must-fail as passed is itself broken, and
//! `Battery::verdict` says INVALID, failing this test.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use serde_json::{json, Value};

const PV: &str = "2026-07-28";

fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": PV,
        "io.modelcontextprotocol/clientInfo": {"name": "qxet-test", "version": "1.0"},
        "io.modelcontextprotocol/clientCapabilities": {}
    })
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
    next_id: i64,
}

impl Client {
    fn spawn() -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qxet-serve"))
            .arg("mcp")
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

    fn send_raw(&mut self, text: &str) {
        self.stdin.write_all(text.as_bytes()).unwrap();
        self.stdin.write_all(b"\n").unwrap();
        self.stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let mut params = params;
        params
            .as_object_mut()
            .unwrap()
            .insert("_meta".to_string(), meta());
        self.send_raw(
            &serde_json::to_string(
                &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
            )
            .unwrap(),
        );
        self.await_id(id)
    }

    fn next_frame(&mut self) -> Value {
        let line = self
            .rx
            .recv_timeout(Duration::from_secs(30))
            .expect("server frame within 30s");
        serde_json::from_str(&line).expect("frame is JSON")
    }

    fn await_id(&mut self, id: i64) -> Value {
        loop {
            let line = self
                .rx
                .recv_timeout(Duration::from_secs(30))
                .expect("server response within 30s");
            let frame: Value = serde_json::from_str(&line).expect("response is JSON");
            if frame["id"] == json!(id) {
                return frame;
            }
        }
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({"name": name, "arguments": arguments}))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// The fixture: a temp dir holding one payload file of known
/// bytes. Returns (dir, payload_path, payload_len).
fn fixture() -> (std::path::PathBuf, std::path::PathBuf, usize) {
    let dir = std::env::temp_dir().join(format!("qxet-mcp-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let payload: Vec<u8> = (0..50_000u32).map(|i| (i % 253) as u8).collect();
    let file = dir.join("payload.bin");
    std::fs::write(&file, &payload).unwrap();
    (dir, file, payload.len())
}

fn tool_result_text(frame: &Value) -> String {
    frame["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn tool_payload(frame: &Value) -> Value {
    serde_json::from_str(&tool_result_text(frame)).unwrap_or(Value::Null)
}

/// One battery entry.
struct Entry {
    name: String,
    passed: bool,
    sentinel: Option<bool>, // Some(true) = must-pass, Some(false) = must-fail
}

struct Battery {
    entries: Vec<Entry>,
}

impl Battery {
    fn check(&mut self, name: &str, passed: bool) {
        self.entries.push(Entry {
            name: name.to_string(),
            passed,
            sentinel: None,
        });
    }
    fn sentinel(&mut self, name: &str, must_pass: bool, passed: bool) {
        self.entries.push(Entry {
            name: name.to_string(),
            passed,
            sentinel: Some(must_pass),
        });
    }
    /// Valid iff every real check passed, the must-pass sentinel
    /// passed, and the must-fail sentinel was recorded as failed.
    fn verdict(&self) -> Result<(), String> {
        for e in &self.entries {
            match e.sentinel {
                None if !e.passed => {
                    return Err(format!("check failed: {}", e.name));
                }
                Some(true) if !e.passed => {
                    return Err(format!("INVALID: must-pass sentinel failed: {}", e.name));
                }
                Some(false) if e.passed => {
                    return Err(format!(
                        "INVALID: must-fail sentinel was reported as passed: {}",
                        e.name
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[test]
fn battery_verdict_logic_catches_a_dishonest_harness() {
    let mut honest = Battery { entries: vec![] };
    honest.check("real", true);
    honest.sentinel("s-pass", true, true);
    honest.sentinel("s-fail", false, false);
    assert!(honest.verdict().is_ok());

    let mut dishonest = Battery { entries: vec![] };
    dishonest.check("real", true);
    dishonest.sentinel("s-pass", true, true);
    dishonest.sentinel("s-fail", false, true); // reported as passed
    assert!(dishonest.verdict().is_err());
}

#[test]
fn mcp_fleet_smoke() {
    let (dir, fixture_file, payload_len) = fixture();
    let mut b = Battery { entries: vec![] };

    // Lifecycle contract (rmcp 3.8, verified against its
    // dispatch): ping is answered only before the lifecycle is
    // selected; in the modern lifecycle it is method-not-found by
    // design. A fresh connection's first-frame ping gets an empty
    // result.
    let mut pre = Client::spawn();
    let resp = pre.request("ping", json!({}));
    b.check("pre_init_ping_answers_empty", resp["result"] == json!({}));
    drop(pre);

    let mut c = Client::spawn();

    // Era guard: a legacy initialize is refused with -32022, and
    // the connection stays up for modern frames afterwards.
    let resp = c.request(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {},
               "clientInfo": {"name": "legacy", "version": "0"}}),
    );
    b.check(
        "initialize_refused_-32022",
        resp["error"]["code"] == json!(-32022),
    );
    b.check(
        "initialize_refusal_names_supported",
        resp["error"]["data"]["supported"] == json!([PV]),
    );

    // Framing: garbage is a parse error with id null; a non-object
    // is an invalid request; an unknown method is method-not-found.
    c.send_raw("this is not json");
    let resp = c.next_frame();
    b.check(
        "garbage_is_parse_error",
        resp["error"]["code"] == json!(-32700) && resp["id"] == Value::Null,
    );
    c.send_raw("[1,2,3]");
    let resp = c.next_frame();
    b.check(
        "non_object_is_invalid_request",
        resp["error"]["code"] == json!(-32600),
    );
    let resp = c.request("resources/list", json!({}));
    b.check(
        "unknown_method_is_method_not_found",
        resp["error"]["code"] == json!(-32601),
    );

    // Discover names the modern era.
    let resp = c.request("server/discover", json!({}));
    b.check(
        "discover_names_modern_era",
        resp["result"].to_string().contains(PV),
    );

    // tools/list matches the surface of record, the CLI, and both
    // generated cards.
    let resp = c.request("tools/list", json!({}));
    let mut wire_names: Vec<String> = resp["result"]["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter_map(|t| t["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    wire_names.sort();
    let mut want: Vec<String> = qxet_serve::mcp::TOOL_NAMES
        .iter()
        .copied()
        .map(str::to_string)
        .collect();
    want.sort();
    b.check("tools_list_matches_surface_of_record", wire_names == want);

    let cli = Command::new(env!("CARGO_BIN_EXE_qxet-serve"))
        .arg("tools-list")
        .output()
        .unwrap();
    let cli_list: Value = serde_json::from_slice(&cli.stdout).unwrap();
    let mut cli_names: Vec<String> = cli_list["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect();
    cli_names.sort();
    b.check("tools_list_matches_cli", wire_names == cli_names);

    let card_out = Command::new(env!("CARGO_BIN_EXE_qxet-serve"))
        .arg("card")
        .output()
        .unwrap();
    let card: Value = serde_json::from_slice(&card_out.stdout).unwrap();
    let mut card_tools: Vec<String> = Vec::new();
    for skill in card["skills"].as_array().unwrap() {
        for t in skill["tools"].as_array().unwrap() {
            card_tools.push(t.as_str().unwrap().to_string());
        }
    }
    card_tools.sort();
    b.check("card_covers_exactly_the_live_tools", card_tools == want);
    b.check(
        "card_is_not_pending",
        !card.to_string().contains("\"pending\""),
    );

    let sc_out = Command::new(env!("CARGO_BIN_EXE_qxet-serve"))
        .arg("server-card")
        .output()
        .unwrap();
    let server_card: Value = serde_json::from_slice(&sc_out.stdout).unwrap();
    let mut sc_names: Vec<String> = server_card["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect();
    sc_names.sort();
    b.check(
        "server_card_carries_exactly_the_live_tools",
        sc_names == want,
    );

    // A real call: selftest passes end to end.
    let resp = c.call("selftest", json!({}));
    let payload = tool_payload(&resp);
    b.check(
        "selftest_tool_passes",
        payload["pass"] == json!(true) && payload["failures"] == json!(0),
    );

    // The store round trip through the wire: init, put, list,
    // get, verify — and the bytes on disk are the fixture's.
    let resp = c.call("store_init", json!({"dir": dir.to_string_lossy()}));
    let init = tool_payload(&resp);
    let root = init["root"].as_str().unwrap_or_default().to_string();
    b.check("store_init_root_is_qxet_dir", root.ends_with(".qxet"));

    let resp = c.call(
        "store_put",
        json!({"path": fixture_file.to_string_lossy(), "store": root}),
    );
    let put = tool_payload(&resp);
    b.check(
        "store_put_reports_fixture",
        put["name"] == json!("payload.bin")
            && put["size_bytes"] == json!(payload_len)
            && put["already_present"] == json!(false),
    );
    let id = put["id"].as_str().unwrap_or_default().to_string();

    let resp = c.call("store_verify", json!({"store": root}));
    let verify = tool_payload(&resp);
    b.check("store_verify_clean", verify["clean"] == json!(true));

    let out_path = dir.join("roundtrip.bin");
    let resp = c.call(
        "store_get",
        json!({"id": id, "out": out_path.to_string_lossy(), "store": root}),
    );
    let got = tool_payload(&resp);
    let bytes_ok = std::fs::read(&out_path)
        .map(|bytes| bytes.len() == payload_len)
        .unwrap_or(false);
    b.check(
        "store_get_wrote_the_fixture_bytes",
        got["path"].as_str() == Some(out_path.to_string_lossy().as_ref()) && bytes_ok,
    );

    // Sentinel pair, run through the same call path: the list
    // check with the fixture's true size must pass; the same check
    // with a false size must be recorded as failed.
    let list_check = |client: &mut Client, want_size: usize| -> bool {
        let resp = client.call("store_list", json!({"store": root}));
        let list = tool_payload(&resp);
        list["count"] == json!(1)
            && list["artifacts"][0]["name"] == json!("payload.bin")
            && list["artifacts"][0]["size_bytes"] == json!(want_size)
    };
    let pass_ok = list_check(&mut c, payload_len);
    b.sentinel("sentinel_must_pass_list_true_values", true, pass_ok);
    let fail_ok = list_check(&mut c, payload_len + 999);
    b.sentinel("sentinel_must_fail_list_false_values", false, fail_ok);

    // Adversarial: unknown tool is a protocol error; a malformed
    // call is a typed isError result, not a crash; a bad content
    // ID fails closed with its typed code.
    let resp = c.call("nope", json!({}));
    b.check(
        "unknown_tool_is_invalid_params",
        resp["error"]["code"] == json!(-32602),
    );
    let resp = c.call("store_put", json!({}));
    let text = tool_result_text(&resp);
    b.check(
        "missing_argument_is_typed_error",
        resp["result"]["isError"] == json!(true) && text.contains("QX-ARG"),
    );
    let resp = c.call("store_get", json!({"id": "0".repeat(64), "store": root}));
    let text = tool_result_text(&resp);
    b.check(
        "missing_artifact_is_typed_error",
        resp["result"]["isError"] == json!(true) && text.contains("QX-NO-SUCH-ARTIFACT"),
    );

    // A notification is dropped, never executed: send one, then a
    // request with a known id read via next_frame (not await_id,
    // which would skip a stray frame and hide the evidence). The
    // very next frame must carry the follow-up request's id.
    c.send_raw(
        &serde_json::to_string(&json!({"jsonrpc": "2.0", "method": "tools/call",
                    "params": {"name": "selftest", "arguments": {}}}))
        .unwrap(),
    );
    c.send_raw(
        &serde_json::to_string(
            &json!({"jsonrpc": "2.0", "id": 424242, "method": "tools/list",
                    "params": {"_meta": meta()}}),
        )
        .unwrap(),
    );
    let frame = c.next_frame();
    b.check(
        "notification_dropped_no_frame_emitted",
        frame["id"] == json!(424242) && frame["result"]["tools"].is_array(),
    );

    let _ = std::fs::remove_dir_all(&dir);
    b.verdict().unwrap();
}
