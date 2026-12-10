//! The MCP Apps surface (SEP-1865, `io.modelcontextprotocol/ui`).
//!
//! One read-only App: the store manifest. The server advertises
//! the Apps extension in its capabilities, declares the manifest
//! as an ordinary `ui://` resource carrying the Apps MIME type,
//! and links it from `store_list` via the tool's
//! `_meta.ui.resourceUri`. The HTML is a single self-contained
//! file (no external origins — the resource's `_meta.ui.csp`
//! allows none) rendered at read time from a fresh `store_list`
//! dispatch against the serve defaults.
//!
//! The render bound: a resource read lists the one store the
//! serve defaults resolve to — manifests only, no chunk
//! rehashing (that is `store_verify`'s job, and no App read
//! runs it). It never writes, never creates a store, and never
//! spawns anything. With no store resolvable the payload is the
//! typed refusal as data, not a failed read.
//!
//! Graceful degradation is structural, not a fallback path:
//! `store_list` keeps returning its complete result as ordinary
//! text whether or not the client declared the extension. The
//! App is an enhancement for hosts that render it, never the
//! only path to the data.

use rmcp::model::{MetaObject, Resource};
use serde_json::{json, Map, Value};

use crate::dispatch::{self, ServeDefaults};

/// The Apps extension identifier (SEP-1865).
pub const UI_EXTENSION_ID: &str = "io.modelcontextprotocol/ui";

/// The one Apps resource this server serves.
pub const STORE_URI: &str = "ui://qxet/store-manifest";

/// The Apps profile MIME type the manifest is served as.
pub const APP_MIME_TYPE: &str = "text/html;profile=mcp-app";

/// The settings object advertised for the extension: the MIME
/// types this server can serve as Apps.
pub fn extension_settings() -> Map<String, Value> {
    let mut settings = Map::new();
    settings.insert(
        "mimeTypes".to_string(),
        json!(["text/html;profile=mcp-app"]),
    );
    settings
}

/// The resource-level `_meta` for the manifest: the Apps `ui`
/// object. The page is fully self-contained, so the CSP allows
/// no external origins of any kind and no host permissions are
/// requested.
pub fn resource_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert(
        "ui".to_string(),
        json!({
            "csp": {
                "connectDomains": [],
                "resourceDomains": [],
                "frameDomains": [],
                "baseUriDomains": [],
            },
            "permissions": {},
        }),
    );
    meta
}

/// The tool-level `_meta` linking a tool to its App resource.
pub fn tool_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert("ui".to_string(), json!({"resourceUri": STORE_URI}));
    meta
}

/// The store manifest as a listable resource.
pub fn store_resource() -> Resource {
    let mut resource = Resource::new(STORE_URI, "store-manifest");
    resource.title = Some("Store manifest".to_string());
    resource.description = Some(
        "Every artifact in the resolved qxet store, rendered as an MCP App: \
         content IDs, sizes, chunk counts, distinct stored bytes, and the \
         store's dedup totals. The same list is available as ordinary text \
         from the store_list tool."
            .to_string(),
    );
    resource.mime_type = Some(APP_MIME_TYPE.to_string());
    resource.meta = Some(resource_ui_meta());
    resource
}

/// Render the manifest from a fresh `store_list` dispatch,
/// taken at read time. A store that cannot be resolved or
/// listed carries its typed refusal in the payload instead of
/// failing the read.
pub fn render_manifest(defaults: &ServeDefaults) -> String {
    render_page(&manifest_payload(defaults))
}

fn manifest_payload(defaults: &ServeDefaults) -> Value {
    match dispatch::dispatch(defaults, "store_list", &json!({})) {
        Ok(mut listing) => {
            if let Some(object) = listing.as_object_mut() {
                object.insert("state".to_string(), json!("ok"));
            }
            listing
        }
        Err(error) => json!({
            "state": "error",
            "error": {"code": error.code, "message": error.message},
        }),
    }
}

/// Fill the page template with one payload.
fn render_page(payload: &Value) -> String {
    embed_payload(payload)
}

/// Embed a JSON payload in the page. The payload rides in an
/// `application/json` script block; `<` is escaped so an
/// artifact name or store path can never close the block early.
fn embed_payload(payload: &Value) -> String {
    let raw = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    let safe = raw.replace('<', "\\u003c");
    PAGE.replace("__STORE_PAYLOAD__", &safe)
}

const PAGE: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Qxet — store manifest</title>
<style>
  body { font-family: system-ui, sans-serif; margin: 1rem; color: #1a1a1a; }
  h1 { font-size: 1.15rem; margin: 0 0 .25rem; }
  .sub { color: #555; font-size: .85rem; margin-bottom: .75rem; }
  .chips { display: flex; flex-wrap: wrap; gap: .4rem; margin-bottom: .9rem; }
  .chip { border: 1px solid #bbb; border-radius: 999px; padding: .15rem .6rem; font-size: .8rem; }
  table { border-collapse: collapse; width: 100%; font-size: .85rem; }
  th, td { border-bottom: 1px solid #ddd; text-align: left; padding: .3rem .45rem; vertical-align: top; }
  .empty, .error { font-size: .85rem; }
  .error { color: #b3261e; }
  .mono { font-family: ui-monospace, monospace; font-size: .78rem; }
</style>
</head>
<body>
<h1>Store manifest</h1>
<div class="sub" id="sub">Loading store…</div>
<div class="chips" id="chips"></div>
<div id="artifacts"></div>
<script type="application/json" id="store-data">__STORE_PAYLOAD__</script>
<script>
"use strict";
function esc(s) {
  return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
    return {"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c];
  });
}
function chip(label, value) {
  var span = document.createElement("span");
  span.className = "chip";
  span.textContent = label + ": " + value;
  return span;
}
function render(payload) {
  var sub = document.getElementById("sub");
  var chips = document.getElementById("chips");
  var box = document.getElementById("artifacts");
  chips.innerHTML = "";
  box.innerHTML = "";
  if (!payload || payload.state === "error") {
    sub.textContent = "No store could be listed.";
    var err = document.createElement("p");
    err.className = "error";
    err.textContent = (payload && payload.error && payload.error.message) ||
      "store resolution failed";
    box.appendChild(err);
    return;
  }
  sub.textContent = payload.store_root || "";
  var artifacts = payload.artifacts || [];
  var size = 0, stored = 0, chunks = 0;
  artifacts.forEach(function (a) {
    size += a.size_bytes || 0;
    stored += a.stored_bytes || 0;
    chunks += a.chunk_count || 0;
  });
  chips.appendChild(chip("artifacts", artifacts.length));
  chips.appendChild(chip("chunks", chunks));
  chips.appendChild(chip("logical bytes", size));
  chips.appendChild(chip("stored bytes", stored));
  if (stored > 0) chips.appendChild(chip("dedup", (size / stored).toFixed(2) + "×"));
  if (!artifacts.length) {
    var p = document.createElement("p");
    p.className = "empty";
    p.textContent = "The store is empty. The store_put tool adds artifacts.";
    box.appendChild(p);
    return;
  }
  var table = document.createElement("table");
  table.innerHTML = "<thead><tr><th>Name</th><th>Content ID</th><th>Size</th>" +
    "<th>Chunks</th><th>Stored</th><th>Created</th></tr></thead>";
  var tbody = document.createElement("tbody");
  artifacts.forEach(function (a) {
    var tr = document.createElement("tr");
    var created = a.created_unix_secs ? new Date(a.created_unix_secs * 1000).toISOString() : "";
    tr.innerHTML = "<td>" + esc(a.name) + '</td><td class="mono">' + esc(a.id) +
      "</td><td>" + esc(a.size_bytes) + "</td><td>" + esc(a.chunk_count) +
      "</td><td>" + esc(a.stored_bytes) + "</td><td>" + esc(created) + "</td>";
    tbody.appendChild(tr);
  });
  table.appendChild(tbody);
  box.appendChild(table);
}
var initial = JSON.parse(document.getElementById("store-data").textContent);
render(initial);
// MCP Apps bridge (SEP-1865): when a host renders this page, it
// answers ui/initialize over postMessage; the app may then ask
// the host to call store_list and push a fresh manifest back.
// If no host answers, the embedded snapshot above stands —
// degradation is the default.
(function () {
  if (window.parent === window) return;
  var nextId = 1;
  var pending = {};
  window.addEventListener("message", function (ev) {
    var msg = ev.data;
    if (!msg || msg.jsonrpc !== "2.0") return;
    if (msg.id != null && pending[msg.id]) {
      var done = pending[msg.id];
      delete pending[msg.id];
      done(msg.result);
    } else if (msg.method === "ui/notifications/tool-result") {
      var content = (msg.params && msg.params.content) || [];
      for (var i = 0; i < content.length; i++) {
        if (content[i].type === "text") {
          try {
            var value = JSON.parse(content[i].text);
            if (value && value.artifacts) {
              value.state = "ok";
              render(value);
            }
          } catch (e) { /* keep the embedded snapshot */ }
        }
      }
    }
  });
  function send(method, params) {
    return new Promise(function (resolve) {
      var id = nextId++;
      pending[id] = resolve;
      window.parent.postMessage({jsonrpc: "2.0", id: id, method: method, params: params}, "*");
    });
  }
  function textOf(result) {
    var content = (result && result.content) || [];
    for (var i = 0; i < content.length; i++) {
      if (content[i].type === "text") return content[i].text;
    }
    return null;
  }
  send("ui/initialize", {
    protocolVersion: "2026-01-26",
    appInfo: {name: "qxet-store-manifest", version: "1"},
    appCapabilities: {}
  }).then(function () {
    return send("tools/call", {name: "store_list", arguments: {}});
  }).then(function (result) {
    var text = textOf(result);
    if (text) {
      try {
        var value = JSON.parse(text);
        value.state = "ok";
        render(value);
      } catch (e) { /* keep snapshot */ }
    }
  }).catch(function () { /* embedded snapshot stands */ });
})();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_cannot_close_the_script_block() {
        let payload = json!({"x": "</script><script>alert(1)</script>"});
        let page = render_page(&payload);
        // The only literal closing script tags are the template's own two.
        assert_eq!(page.matches("</script>").count(), 2);
        assert!(page.contains("\\u003c/script>"));
    }

    #[test]
    fn store_resource_carries_the_apps_shape() {
        let resource = store_resource();
        assert_eq!(resource.uri, STORE_URI);
        assert_eq!(resource.mime_type.as_deref(), Some(APP_MIME_TYPE));
        let meta = resource.meta.expect("resource _meta");
        let ui = meta.get("ui").expect("ui object");
        assert_eq!(ui["csp"]["connectDomains"], json!([]));
        assert_eq!(ui["csp"]["resourceDomains"], json!([]));
        assert_eq!(ui["csp"]["frameDomains"], json!([]));
        assert_eq!(ui["csp"]["baseUriDomains"], json!([]));
        assert_eq!(ui["permissions"], json!({}));
    }

    #[test]
    fn extension_settings_name_the_apps_mime_type() {
        let settings = extension_settings();
        assert_eq!(settings["mimeTypes"], json!([APP_MIME_TYPE]));
    }

    #[test]
    fn unresolvable_store_renders_the_typed_refusal() {
        let defaults = ServeDefaults {
            store: Some(std::path::PathBuf::from("/nonexistent-qxet-store-20261210")),
        };
        let page = render_manifest(&defaults);
        assert!(page.contains("id=\"store-data\""));
        assert!(
            page.contains("\"state\":\"error\""),
            "refusal as data: {page}"
        );
        assert!(!page.contains("src=\"http"), "no external resources");
    }
}
