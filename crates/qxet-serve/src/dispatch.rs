//! The shared dispatch: every qxet-serve face (MCP, A2A, the
//! serve binary's CLI verbs) calls [`dispatch`] with a tool name
//! and a JSON arguments object, and gets a JSON result or a typed
//! [`ToolError`]. One implementation of every operation, per the
//! dual-usability doctrine — the faces differ in transport only.
//!
//! Every tool maps to an operation qxet-core actually exposes
//! (census of record: `Store::init/open/discover`, `put_file`,
//! `get`/`get_to`, `list`, `verify`, `gc`); nothing is invented.
//!
//! Store resolution mirrors `qxet` (the CLI) exactly: an explicit
//! `store` argument wins, then the serve default (from `--store`,
//! `QXET_STORE`, or the XDG config file), then discovery from the
//! current directory. A path holding `config.toml` is opened as a
//! store root; any other path is a discovery start. Stores are
//! user data at user-chosen locations — resolution never creates,
//! moves, or defaults a store into an app directory.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use qxet_core::error::QxetError;
use qxet_core::store::Store;
use serde_json::{json, Value};

/// Serve-level defaults that participate in store resolution.
#[derive(Clone, Debug, Default)]
pub struct ServeDefaults {
    /// Default store path (`--store` / `QXET_STORE` / config).
    pub store: Option<PathBuf>,
}

/// A typed tool failure: an estate error code plus a message.
/// Domain failures ride back to callers as `{"error": {...}}`
/// payloads, never as transport faults.
#[derive(Clone, Debug)]
pub struct ToolError {
    /// Typed code (`QX-ARG`, `QX-CORRUPT-CHUNK`, ...).
    pub code: String,
    /// Human-readable detail.
    pub message: String,
}

impl ToolError {
    /// An argument-shape failure (missing, wrong type, conflict).
    pub fn arg(message: impl Into<String>) -> Self {
        ToolError {
            code: "QX-ARG".to_string(),
            message: message.into(),
        }
    }

    /// A qxet-core failure, mapped to its typed code.
    pub fn op(e: QxetError) -> Self {
        ToolError {
            code: code_for(&e).to_string(),
            message: e.to_string(),
        }
    }

    /// The wire payload: `{"error":{"code","message"}}`.
    pub fn to_payload(&self) -> String {
        json!({"error": {"code": self.code, "message": self.message}}).to_string()
    }
}

/// The typed code for each qxet-core error variant.
pub fn code_for(e: &QxetError) -> &'static str {
    match e {
        QxetError::ConfigMismatch(_) | QxetError::InvalidChunkParams(_) => "QX-CONFIG",
        QxetError::CorruptChunk { .. } => "QX-CORRUPT-CHUNK",
        QxetError::CorruptManifest { .. } => "QX-CORRUPT-MANIFEST",
        QxetError::InvalidId(_) => "QX-INVALID-ID",
        QxetError::InvalidName(_) => "QX-INVALID-NAME",
        QxetError::Io { .. } => "QX-IO",
        QxetError::MissingChunk(_) => "QX-MISSING-CHUNK",
        QxetError::NoSuchArtifact(_) => "QX-NO-SUCH-ARTIFACT",
        QxetError::StoreNotFound(_) => "QX-STORE-NOT-FOUND",
        QxetError::TooLarge(_) => "QX-TOO-LARGE",
    }
}

fn opt_str(args: &Value, key: &str) -> Result<Option<String>, ToolError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_str()
            .map(|s| Some(s.to_string()))
            .ok_or_else(|| ToolError::arg(format!("argument `{key}` must be a string"))),
    }
}

fn req_str(args: &Value, key: &str) -> Result<String, ToolError> {
    opt_str(args, key)?
        .ok_or_else(|| ToolError::arg(format!("argument `{key}` is required and must be a string")))
}

fn opt_bool(args: &Value, key: &str) -> Result<Option<bool>, ToolError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_bool()
            .map(Some)
            .ok_or_else(|| ToolError::arg(format!("argument `{key}` must be a boolean"))),
    }
}

/// Open the store a call addresses, mirroring the CLI's rule
/// (`open_store` in qxet-cli): an explicit path holding
/// `config.toml` opens directly; any other explicit path is a
/// discovery start; no path discovers from the current directory.
pub fn resolve_store(args: &Value, defaults: &ServeDefaults) -> Result<Store, ToolError> {
    let explicit = opt_str(args, "store")?.map(PathBuf::from);
    let chosen = explicit.or_else(|| defaults.store.clone());
    match chosen {
        Some(path) if path.join("config.toml").is_file() => {
            Store::open(&path).map_err(ToolError::op)
        }
        Some(path) => Store::discover(&path).map_err(ToolError::op),
        None => Store::discover(Path::new(".")).map_err(ToolError::op),
    }
}

fn store_init(args: &Value) -> Result<Value, ToolError> {
    let dir = req_str(args, "dir")?;
    let store = Store::init(Path::new(&dir)).map_err(ToolError::op)?;
    Ok(json!({
        "root": store.root().display().to_string(),
        "store_dir": qxet_core::store::STORE_DIR_NAME,
    }))
}

fn store_put(args: &Value, defaults: &ServeDefaults) -> Result<Value, ToolError> {
    let path = req_str(args, "path")?;
    let store = resolve_store(args, defaults)?;
    let outcome = store.put_file(Path::new(&path)).map_err(ToolError::op)?;
    Ok(json!({
        "id": format!("qxet:{}", outcome.id),
        "id_hex": outcome.id,
        "name": outcome.name,
        "size_bytes": outcome.size_bytes,
        "chunk_count": outcome.chunk_count,
        "new_chunk_count": outcome.new_chunk_count,
        "already_present": outcome.already_present,
        "store_root": store.root().display().to_string(),
    }))
}

fn store_get(args: &Value, defaults: &ServeDefaults) -> Result<Value, ToolError> {
    let id = req_str(args, "id")?;
    let out = opt_str(args, "out")?;
    let out_dir = opt_str(args, "out_dir")?;
    if out.is_some() && out_dir.is_some() {
        return Err(ToolError::arg(
            "arguments `out` and `out_dir` conflict: name one destination",
        ));
    }
    let store = resolve_store(args, defaults)?;
    let written = match (out, out_dir) {
        (Some(path), _) => store.get_to(&id, Path::new(&path)),
        (_, Some(dir)) => store.get(&id, Path::new(&dir)),
        (None, None) => store.get(&id, Path::new(".")),
    }
    .map_err(ToolError::op)?;
    Ok(json!({
        "id": id,
        "path": written.display().to_string(),
        "store_root": store.root().display().to_string(),
    }))
}

fn store_list(args: &Value, defaults: &ServeDefaults) -> Result<Value, ToolError> {
    let store = resolve_store(args, defaults)?;
    let artifacts = store.list().map_err(ToolError::op)?;
    let rows: Vec<Value> = artifacts
        .iter()
        .map(|a| {
            json!({
                "id": format!("qxet:{}", a.id),
                "id_hex": a.id,
                "name": a.name,
                "size_bytes": a.size_bytes,
                "chunk_count": a.chunk_count,
                "stored_bytes": a.stored_bytes,
                "created_unix_secs": a.created_unix_secs,
            })
        })
        .collect();
    Ok(json!({
        "store_root": store.root().display().to_string(),
        "count": rows.len(),
        "artifacts": rows,
    }))
}

fn store_verify(args: &Value, defaults: &ServeDefaults) -> Result<Value, ToolError> {
    let store = resolve_store(args, defaults)?;
    let report = store.verify().map_err(ToolError::op)?;
    Ok(json!({
        "store_root": store.root().display().to_string(),
        "artifacts_checked": report.artifacts_checked,
        "chunks_checked": report.chunks_checked,
        "corrupt_chunks": report.corrupt_chunks,
        "corrupt_manifests": report.corrupt_manifests,
        "clean": report.is_clean(),
    }))
}

fn store_gc(args: &Value, defaults: &ServeDefaults) -> Result<Value, ToolError> {
    // Dry-run is the default, matching the CLI: deletion happens
    // only on an explicit `apply: true`.
    let apply = opt_bool(args, "apply")?.unwrap_or(false);
    let store = resolve_store(args, defaults)?;
    let report = store.gc(!apply).map_err(ToolError::op)?;
    Ok(json!({
        "store_root": store.root().display().to_string(),
        "dry_run": report.dry_run,
        "orphan_chunk_count": report.orphan_chunk_count,
        "orphan_bytes": report.orphan_bytes,
        "removed_chunk_count": report.removed_chunk_count,
        "removed_bytes": report.removed_bytes,
        "skipped_file_count": report.skipped_file_count,
    }))
}

/// Dispatch one tool call. `name` must be one of the seven tools;
/// anything else is a typed `QX-TOOL` failure (the MCP handler
/// additionally refuses unknown names at the protocol level).
pub fn dispatch(defaults: &ServeDefaults, name: &str, args: &Value) -> Result<Value, ToolError> {
    match name {
        "store_init" => store_init(args),
        "store_put" => store_put(args, defaults),
        "store_get" => store_get(args, defaults),
        "store_list" => store_list(args, defaults),
        "store_verify" => store_verify(args, defaults),
        "store_gc" => store_gc(args, defaults),
        "selftest" => Ok(run_selftest()),
        _ => Err(ToolError {
            code: "QX-TOOL".to_string(),
            message: format!("unknown tool: {name}"),
        }),
    }
}

// ---------- selftest ----------

static SELFTEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct Check {
    name: &'static str,
    ok: bool,
    detail: String,
}

fn check(name: &'static str, ok: bool, detail: impl Into<String>) -> Check {
    Check {
        name,
        ok,
        detail: detail.into(),
    }
}

/// The positive control: compose the proven operations against a
/// throwaway store in the system temp dir (init → put → put again
/// → list → get → verify → gc dry-run) and report every check.
/// Composes only census-proven operations; the temp store is
/// removed afterwards either way.
pub fn run_selftest() -> Value {
    let mut checks: Vec<Check> = Vec::new();
    let n = SELFTEST_COUNTER.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!("qxet-selftest-{}-{n}", std::process::id()));
    let outcome = selftest_body(&base, &mut checks);
    let _ = std::fs::remove_dir_all(&base);
    if let Err(e) = outcome {
        checks.push(check("selftest_body", false, e));
    }
    let failures = checks.iter().filter(|c| !c.ok).count();
    json!({
        "checks": checks
            .iter()
            .map(|c| json!({"name": c.name, "ok": c.ok, "detail": c.detail}))
            .collect::<Vec<_>>(),
        "failures": failures,
        "pass": failures == 0
    })
}

fn selftest_body(base: &Path, checks: &mut Vec<Check>) -> Result<(), String> {
    std::fs::create_dir_all(base).map_err(|e| format!("create temp dir: {e}"))?;
    // Deterministic payload, large enough to span several chunks.
    let payload: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let file = base.join("payload.bin");
    std::fs::write(&file, &payload).map_err(|e| format!("write payload: {e}"))?;

    let store = Store::init(base).map_err(|e| format!("init: {e}"))?;
    checks.push(check("init", true, store.root().display().to_string()));

    let first = store.put_file(&file).map_err(|e| format!("put: {e}"))?;
    checks.push(check(
        "put_new",
        !first.already_present && first.size_bytes == payload.len() as u64,
        format!("{} bytes, {} chunks", first.size_bytes, first.chunk_count),
    ));

    let second = store
        .put_file(&file)
        .map_err(|e| format!("put again: {e}"))?;
    checks.push(check(
        "put_idempotent",
        second.already_present && second.id == first.id && second.new_chunk_count == 0,
        format!("id stable at qxet:{}", second.id),
    ));

    let listed = store.list().map_err(|e| format!("list: {e}"))?;
    checks.push(check(
        "list_matches",
        listed.len() == 1
            && listed[0].id == first.id
            && listed[0].name == "payload.bin"
            && listed[0].size_bytes == payload.len() as u64,
        format!("{} artifact(s)", listed.len()),
    ));

    let out = base.join("roundtrip.bin");
    store
        .get_to(&first.id, &out)
        .map_err(|e| format!("get: {e}"))?;
    let back = std::fs::read(&out).map_err(|e| format!("read back: {e}"))?;
    checks.push(check(
        "get_roundtrip_bytes",
        back == payload,
        format!("{} bytes reassembled, hash-verified per chunk", back.len()),
    ));

    let report = store.verify().map_err(|e| format!("verify: {e}"))?;
    checks.push(check(
        "verify_clean",
        report.is_clean() && report.artifacts_checked == 1,
        format!("{} chunk(s) rehashed", report.chunks_checked),
    ));

    let gc = store.gc(true).map_err(|e| format!("gc: {e}"))?;
    checks.push(check(
        "gc_dry_run_no_orphans",
        gc.dry_run && gc.orphan_chunk_count == 0 && gc.removed_chunk_count == 0,
        format!(
            "{} orphan(s) in a fully-referenced store",
            gc.orphan_chunk_count
        ),
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> ServeDefaults {
        ServeDefaults::default()
    }

    #[test]
    fn error_codes_are_typed_per_variant() {
        assert_eq!(
            code_for(&QxetError::InvalidId("zz".to_string())),
            "QX-INVALID-ID"
        );
        assert_eq!(
            code_for(&QxetError::NoSuchArtifact("ab".to_string())),
            "QX-NO-SUCH-ARTIFACT"
        );
        assert_eq!(
            code_for(&QxetError::MissingChunk("cd".to_string())),
            "QX-MISSING-CHUNK"
        );
        assert_eq!(
            code_for(&QxetError::StoreNotFound(PathBuf::from("/x"))),
            "QX-STORE-NOT-FOUND"
        );
        assert_eq!(
            code_for(&QxetError::CorruptChunk {
                hash: "ef".to_string(),
                reason: "bad".to_string()
            }),
            "QX-CORRUPT-CHUNK"
        );
        assert_eq!(
            code_for(&QxetError::TooLarge("big".to_string())),
            "QX-TOO-LARGE"
        );
    }

    #[test]
    fn unknown_tool_is_qx_tool() {
        let err = dispatch(&defaults(), "nope", &json!({})).unwrap_err();
        assert_eq!(err.code, "QX-TOOL");
        assert!(err.to_payload().contains("QX-TOOL"));
    }

    #[test]
    fn argument_shape_failures_are_qx_arg() {
        // store_init without dir.
        let err = dispatch(&defaults(), "store_init", &json!({})).unwrap_err();
        assert_eq!(err.code, "QX-ARG");
        // store_put with a non-string path.
        let err = dispatch(&defaults(), "store_put", &json!({"path": 7})).unwrap_err();
        assert_eq!(err.code, "QX-ARG");
        // store_get with conflicting destinations.
        let err = dispatch(
            &defaults(),
            "store_get",
            &json!({"id": "ab", "out": "x", "out_dir": "y"}),
        )
        .unwrap_err();
        assert_eq!(err.code, "QX-ARG");
        // store_gc with a non-boolean apply.
        let err = dispatch(&defaults(), "store_gc", &json!({"apply": "yes"})).unwrap_err();
        assert_eq!(err.code, "QX-ARG");
    }

    #[test]
    fn round_trip_through_dispatch() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_string_lossy().to_string();
        let init = dispatch(&defaults(), "store_init", &json!({"dir": base})).unwrap();
        assert!(init["root"].as_str().unwrap().ends_with(".qxet"));

        let file = dir.path().join("blob.bin");
        std::fs::write(&file, b"qxet dispatch round trip").unwrap();
        let store_arg = init["root"].as_str().unwrap().to_string();
        let put = dispatch(
            &defaults(),
            "store_put",
            &json!({"path": file.to_string_lossy(), "store": store_arg}),
        )
        .unwrap();
        assert_eq!(put["already_present"], false);
        assert_eq!(put["name"], "blob.bin");

        let list = dispatch(
            &defaults(),
            "store_list",
            &json!({"store": init["root"].as_str().unwrap()}),
        )
        .unwrap();
        assert_eq!(list["count"], 1);
        assert_eq!(list["artifacts"][0]["id"], put["id"]);

        let out = dir.path().join("out.bin");
        let got = dispatch(
            &defaults(),
            "store_get",
            &json!({"id": put["id"], "out": out.to_string_lossy(),
                    "store": init["root"].as_str().unwrap()}),
        )
        .unwrap();
        assert_eq!(got["path"], out.to_string_lossy().as_ref());
        assert_eq!(std::fs::read(&out).unwrap(), b"qxet dispatch round trip");

        let verify = dispatch(
            &defaults(),
            "store_verify",
            &json!({"store": init["root"].as_str().unwrap()}),
        )
        .unwrap();
        assert_eq!(verify["clean"], true);

        // gc defaults to a dry run.
        let gc = dispatch(
            &defaults(),
            "store_gc",
            &json!({"store": init["root"].as_str().unwrap()}),
        )
        .unwrap();
        assert_eq!(gc["dry_run"], true);
        assert_eq!(gc["removed_chunk_count"], 0);
    }

    #[test]
    fn missing_store_and_bad_id_fail_closed_with_typed_codes() {
        let dir = tempfile::tempdir().unwrap();
        let err = dispatch(
            &defaults(),
            "store_list",
            &json!({"store": dir.path().to_string_lossy()}),
        )
        .unwrap_err();
        assert_eq!(err.code, "QX-STORE-NOT-FOUND");

        let base = dir.path().to_string_lossy().to_string();
        dispatch(&defaults(), "store_init", &json!({"dir": base})).unwrap();
        let root = dir.path().join(".qxet").to_string_lossy().to_string();
        let err = dispatch(
            &defaults(),
            "store_get",
            &json!({"id": "not-an-id", "store": root.clone()}),
        )
        .unwrap_err();
        assert_eq!(err.code, "QX-INVALID-ID");
        let err = dispatch(
            &defaults(),
            "store_get",
            &json!({"id": "0".repeat(64), "store": root}),
        )
        .unwrap_err();
        assert_eq!(err.code, "QX-NO-SUCH-ARTIFACT");
    }

    #[test]
    fn selftest_passes() {
        let report = run_selftest();
        assert_eq!(report["pass"], true, "selftest report: {report}");
        assert_eq!(report["failures"], 0);
    }
}
