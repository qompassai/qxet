//! The MCP face: an rmcp server (fleet pin, modern era only —
//! protocol 2026-07-28) whose tools are the qxet store operations.
//!
//! `initialize` is refused at the stdio front door by the era
//! guard (src/guard.rs) with the typed `-32022` error; the handler
//! pins the same era. Domain failures return as `isError` results
//! carrying the typed payload `{"error":{"code","message"}}`; an
//! unknown tool is a protocol error (`-32602`). Dispatch is shared
//! with the A2A face and the CLI verbs (src/dispatch.rs) — one
//! implementation of every operation, per the dual-usability
//! doctrine.

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ExtensionCapabilities,
    Implementation, InitializeResult, ListResourcesResult, ListToolsResult, PaginatedRequestParams,
    ProtocolVersion, ReadResourceRequestParams, ReadResourceResult, ResourceContents,
    ServerCapabilities, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::app;
use crate::dispatch::{self, ServeDefaults, ToolError};
use crate::guard;

/// Per-call execution bound. Tools are local file I/O, but a
/// verify or gc over a large store may take a while.
const CALL_TIMEOUT: Duration = Duration::from_secs(120);

/// The server's name in the MCP `serverInfo` — the one identity
/// the live face and every derived artefact (src/card.rs) share.
/// The agent card's `name` is this name, never the product's
/// display title: gunsmith verify compares the two.
pub const SERVER_NAME: &str = "qxet-serve";

/// The tool names, in brief order.
pub const TOOL_NAMES: [&str; 7] = [
    "store_init",
    "store_put",
    "store_get",
    "store_list",
    "store_verify",
    "store_gc",
    "selftest",
];

/// One tool's static contract: (name, description, schema,
/// (readOnly, destructive, idempotent)).
type Spec = (&'static str, &'static str, Value, (bool, bool, bool));

const READ: (bool, bool, bool) = (true, false, true);

fn tool_specs() -> Vec<Spec> {
    let path = json!({"type": "string", "minLength": 1});
    let store = json!({"type": "string", "minLength": 1,
        "description": "Store root (.qxet dir) or a directory to discover the store from. Optional: falls back to the serve default (--store / QXET_STORE / config), then discovery from the working directory — the qxet CLI's rule."});
    vec![
        (
            "store_init",
            "Create a qxet content-addressed store in a directory (its .qxet/ subdirectory), or open the existing one there. Idempotent: re-initializing a healthy store succeeds and changes nothing; a store built with different chunking parameters is refused (QX-CONFIG).",
            json!({"type": "object", "properties": {"dir": path}, "required": ["dir"]}),
            (false, false, true),
        ),
        (
            "store_put",
            "Chunk a file with FastCDC, deduplicate its chunks into the store, and record its manifest. Returns the content ID (qxet:<sha256 of the canonical manifest>), name, size, and chunk counts. Storing identical content again is idempotent and writes nothing new.",
            json!({"type": "object", "properties": {"path": path, "store": store},
                "required": ["path"]}),
            (false, false, true),
        ),
        (
            "store_get",
            "Reassemble an artifact by content ID, rehashing every chunk and failing closed on any mismatch (a failed get leaves nothing behind). Destination: `out` (exact file path), or `out_dir` (a directory the artifact's recorded name is written into), or neither (the recorded name in the working directory) — the qxet CLI's shapes.",
            json!({"type": "object", "properties": {
                "id": {"type": "string", "minLength": 1,
                    "description": "Content ID: qxet:<sha256> or bare 64-hex."},
                "out": path, "out_dir": path, "store": store},
                "required": ["id"]}),
            (false, false, true),
        ),
        (
            "store_list",
            "List every artifact in the store: content ID, recorded name, size, chunk count, distinct stored bytes, and creation time.",
            json!({"type": "object", "properties": {"store": store}}),
            READ,
        ),
        (
            "store_verify",
            "Rehash every chunk referenced by every manifest and report corruption without stopping at the first problem: artifacts and chunks checked, the corrupt chunk hashes and manifest IDs, and a clean flag.",
            json!({"type": "object", "properties": {"store": store}}),
            READ,
        ),
        (
            "store_gc",
            "Collect chunks no manifest references. DRY RUN BY DEFAULT: with no `apply` (or apply=false) it only reports orphan counts and bytes; apply=true actually deletes. Refuses to run if any manifest fails to parse, so a partial mark set can never delete live chunks.",
            json!({"type": "object", "properties": {
                "store": store,
                "apply": {"type": "boolean",
                    "description": "Actually delete orphan chunks. Default false (dry run)."}},
            }),
            (false, true, true),
        ),
        (
            "selftest",
            "Run the positive control: compose init, put (twice — the second must be idempotent), list, get (byte-exact round trip), verify, and a gc dry run against a throwaway store in the temp dir, and return every check's outcome. Takes no arguments.",
            json!({"type": "object", "properties": {}}),
            READ,
        ),
    ]
}

fn tool_definitions() -> Vec<Tool> {
    tool_specs()
        .into_iter()
        .map(
            |(name, description, schema, (read_only, destructive, idempotent))| {
                let Value::Object(map) = schema else {
                    unreachable!("tool schemas are objects");
                };
                let annotations = ToolAnnotations::from_raw(
                    None,
                    Some(read_only),
                    Some(destructive),
                    Some(idempotent),
                    Some(false),
                );
                let mut tool = Tool::new(name, description, map).with_annotations(annotations);
                if name == "store_list" {
                    tool.meta = Some(app::tool_ui_meta());
                }
                tool
            },
        )
        .collect()
}

/// The `tools/list` payload as JSON (for the card generator,
/// measurement, and tests).
pub fn tools_list_json() -> Value {
    json!({"tools": serde_json::to_value(tool_definitions()).unwrap_or(Value::Null)})
}

fn render(result: Result<Value, ToolError>) -> CallToolResult {
    match result {
        Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
        Err(e) => CallToolResult::error(vec![ContentBlock::text(e.to_payload())]),
    }
}

/// The MCP server: the shared dispatch plus the serve defaults
/// that participate in store resolution.
pub struct QxetServer {
    defaults: Arc<ServeDefaults>,
}

impl ServerHandler for QxetServer {
    fn get_info(&self) -> InitializeResult {
        let mut server_info = Implementation::default();
        server_info.name = SERVER_NAME.to_string();
        server_info.version = env!("CARGO_PKG_VERSION").to_string();
        let mut info = InitializeResult::default();
        info.protocol_version = ProtocolVersion::V_2026_07_28;
        let mut capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .build();
        let mut extensions = ExtensionCapabilities::new();
        extensions.insert(app::UI_EXTENSION_ID.to_string(), app::extension_settings());
        capabilities.extensions = Some(extensions);
        info.capabilities = capabilities;
        info.server_info = server_info;
        info
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&[ProtocolVersion::V_2026_07_28])
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult {
            tools: tool_definitions(),
            ..Default::default()
        })
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult {
            resources: vec![app::store_resource()],
            ..Default::default()
        })
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::ReadResourceResponse, ErrorData> {
        if request.uri != app::STORE_URI {
            return Err(ErrorData::invalid_params(
                format!("unknown resource: {}", request.uri),
                None,
            ));
        }
        let defaults = Arc::clone(&self.defaults);
        let outcome = tokio::task::spawn_blocking(move || app::render_manifest(&defaults)).await;
        match outcome {
            Ok(html) => Ok(
                ReadResourceResult::new(vec![ResourceContents::TextResourceContents {
                    uri: app::STORE_URI.to_string(),
                    mime_type: Some(app::APP_MIME_TYPE.to_string()),
                    text: html,
                    meta: Some(app::resource_ui_meta()),
                }])
                .into(),
            ),
            Err(join) => Err(ErrorData::internal_error(
                format!("render task failed: {join}"),
                None,
            )),
        }
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.to_string();
        if !TOOL_NAMES.contains(&name.as_str()) {
            return Err(ErrorData::invalid_params(
                format!("unknown tool: {name}"),
                None,
            ));
        }
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let defaults = Arc::clone(&self.defaults);
        let work = tokio::task::spawn_blocking(move || {
            render(dispatch::dispatch(&defaults, &name, &arguments))
        });
        match tokio::time::timeout(CALL_TIMEOUT, work).await {
            Ok(Ok(result)) => Ok(result.into()),
            Ok(Err(join)) => Err(ErrorData::internal_error(
                format!("tool task failed: {join}"),
                None,
            )),
            Err(_elapsed) => Ok(render(Err(ToolError {
                code: "QX-TIMEOUT".to_string(),
                message: "tool exceeded its 120s timeout".to_string(),
            }))
            .into()),
        }
    }
}

/// Duplex buffer between the era guard and the SDK service.
const DUPLEX_BUFFER_BYTES: usize = 1024 * 1024;
/// Bound on the pump drain at shutdown.
const PUMP_DRAIN_SECS: u64 = 2;

async fn run_stdio(defaults: Arc<ServeDefaults>) -> std::io::Result<()> {
    use rmcp::transport::async_rw::AsyncRwTransport;
    use rmcp::ServiceExt;

    let (client_side, server_side) = tokio::io::duplex(DUPLEX_BUFFER_BYTES);
    let (server_read, server_write) = tokio::io::split(server_side);
    let (client_read, client_write) = tokio::io::split(client_side);
    let stdout: guard::SharedStdout = Arc::new(Mutex::new(tokio::io::stdout()));
    let ordering = guard::Ordering::new();
    let server = QxetServer { defaults };
    let serve = tokio::spawn(async move {
        let transport = AsyncRwTransport::new_server(server_read, server_write);
        match server.serve(transport).await {
            Ok(running) => running
                .waiting()
                .await
                .map(|_| ())
                .map_err(|e| std::io::Error::other(e.to_string())),
            // Bare EOF before any lifecycle frame is a clean end.
            Err(rmcp::service::ServerInitializeError::ConnectionClosed(_)) => Ok(()),
            Err(e) => Err(std::io::Error::other(e.to_string())),
        }
    });
    let mut pump = tokio::spawn(guard::pump(
        client_read,
        Arc::clone(&stdout),
        Arc::clone(&ordering),
    ));
    let guard_result = guard::run(tokio::io::stdin(), client_write, stdout, ordering).await;
    let serve_result = match serve.await {
        Ok(result) => result,
        Err(e) => Err(std::io::Error::other(e.to_string())),
    };
    let drain = std::time::Duration::from_secs(PUMP_DRAIN_SECS);
    if tokio::time::timeout(drain, &mut pump).await.is_err() {
        pump.abort();
    }
    guard_result.and(serve_result)
}

/// Entry point for the `mcp` and `serve` verbs. With `with_a2a`,
/// the A2A HTTP face runs on its own thread alongside the stdio
/// MCP face, sharing the same serve defaults.
pub fn run_blocking(with_a2a: bool, bind: Option<&str>, defaults: ServeDefaults) -> i32 {
    let defaults = Arc::new(defaults);
    if with_a2a {
        let bind = bind.map(str::to_string);
        let a2a_defaults = Arc::clone(&defaults);
        std::thread::spawn(move || {
            if let Err(e) = crate::a2a::serve(bind.as_deref(), &a2a_defaults) {
                eprintln!("qxet-serve a2a: {e}");
            }
        });
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("qxet-serve: cannot start runtime: {e}");
            return 1;
        }
    };
    match runtime.block_on(run_stdio(defaults)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("qxet-serve: serve loop ended: {e}");
            1
        }
    }
}
