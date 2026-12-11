//! Derived artefacts: the agent card, the registry manifest, and
//! the MCP server card.
//!
//! Per the estate repo standard's derivation clause, all three
//! are generated from the server's real surface — the live tool
//! list in src/mcp.rs and the crate metadata — never
//! hand-maintained. `qxet-serve card`, `qxet-serve server-json`,
//! and `qxet-serve server-card` print them; the release gate
//! diffs the committed artefacts against these generators'
//! output. The A2A server serves the same card with its own
//! interface URL stamped in.

use serde_json::{json, Value};

use crate::mcp;

/// The generated-from stamp the artefacts carry (standard §5).
fn generated_from() -> Value {
    json!({
        "sourceCommit": env!("QXET_SOURCE_COMMIT"),
        "date": env!("QXET_BUILD_DATE"),
        "generator": "qxet-serve card (in-tree generator, from live tools/list)"
    })
}

/// Tool names from the live tool list, in list order.
fn live_tool_names() -> Vec<String> {
    let list = mcp::tools_list_json();
    list["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter_map(|t| t["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The card's `skills[]`: the live tools grouped into named
/// capabilities. A tool the grouping does not know lands in the
/// full-surface group, so the card can never silently omit a tool
/// the server actually exposes.
fn card_skills() -> Value {
    let groups: [(&str, &str, &str, &[&str]); 2] = [
        (
            "store-operations",
            "Store operations",
            "Content-addressed storage of large binary artifacts: create a store, put files (FastCDC chunking, SHA-256 chunk addressing, dedup), get them back with per-chunk hash verification, and list what a store holds (qxet store_init, store_put, store_get, store_list).",
            &["store_init", "store_put", "store_get", "store_list"],
        ),
        (
            "verify-and-collect",
            "Verify and collect",
            "Store integrity and hygiene: full rehash verification of every chunk against every manifest, garbage collection of unreferenced chunks (dry-run by default), and the selftest positive control (qxet store_verify, store_gc, selftest).",
            &["store_verify", "store_gc", "selftest"],
        ),
    ];
    let names = live_tool_names();
    let mut skills: Vec<Value> = Vec::new();
    let mut grouped: Vec<&str> = Vec::new();
    for (id, name, description, members) in groups {
        let present: Vec<&str> = members
            .iter()
            .copied()
            .filter(|m| names.iter().any(|n| n == m))
            .collect();
        if present.is_empty() {
            continue;
        }
        grouped.extend(present.iter().copied());
        skills.push(json!({
            "id": id,
            "name": name,
            "description": description,
            "tags": ["content-addressed-storage", "artifacts", "cas"],
            "tools": present
        }));
    }
    let rest: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|n| !grouped.contains(n))
        .collect();
    if !rest.is_empty() {
        skills.push(json!({
            "id": "full-surface",
            "name": "Full surface",
            "description": "Every remaining tool the server exposes.",
            "tags": ["cas"],
            "tools": rest
        }));
    }
    Value::Array(skills)
}

/// The agent card (the D-1606/D-1607 profile). `a2a_url` is the
/// A2A interface's public URL; the committed card carries the
/// default bind, and the A2A server re-stamps its own when
/// serving.
pub fn agent_card(a2a_url: Option<&str>) -> Value {
    let a2a_url = a2a_url.unwrap_or(crate::a2a::DEFAULT_URL);
    json!({
        "name": mcp::SERVER_NAME,
        "description": "Content-addressed store for large binary artifacts (model weights, datasets, checkpoints): FastCDC content-defined chunking, every chunk addressed by SHA-256 and deduplicated, JSON manifests whose ID is the SHA-256 of their canonical form, and reads that rehash every chunk and fail closed. This card is a discovery record and capability manifest for catalogues, registries, and client-config generators; qxet-serve speaks MCP over stdio (modern era only, 2026-07-28) and A2A over HTTP JSON-RPC, both over the same operations as the qxet CLI.",
        "provider": {"organization": "Qompass AI", "url": "https://qompass.ai"},
        "version": env!("CARGO_PKG_VERSION"),
        "documentationUrl": "https://github.com/qompassai/qxet",
        "defaultInputModes": ["application/json"],
        "defaultOutputModes": ["application/json"],
        "capabilities": {
            "streaming": false,
            "pushNotifications": false,
            "extensions": [{
                "uri": "https://qompass.ai/extensions/mcp-interface/v1",
                "description": "Qxet's primary face is an MCP server over stdio (modern era only). The params carry the invocation facts a client-config generator needs to wire the server from the card alone. Qxet also speaks A2A: the JSON-RPC interface in supportedInterfaces accepts message/send tasks whose data part names an MCP tool ({tool, arguments}); the same operations back both faces.",
                "required": false,
                "params": {
                    "implementation": "mcp",
                    "interface": "mcp",
                    "invocation": {
                        "command": "qxet-serve",
                        "args": ["mcp"],
                        "transport": "stdio",
                        "protocolEra": "2026-07-28"
                    },
                    "registryName": "ai.qompass/qxet",
                    "generatedFrom": generated_from()
                }
            }]
        },
        "supportedInterfaces": [
            {
                "url": "qxet-serve mcp (stdio)",
                "protocolBinding": "https://qompass.ai/extensions/mcp-interface/v1",
                "protocolVersion": "1.0"
            },
            {
                "url": a2a_url,
                "protocolBinding": "JSON-RPC",
                "protocolVersion": "1.0"
            }
        ],
        "skills": card_skills()
    })
}

/// The MCP Registry manifest (repo-root `server.json`), generated
/// from the same facts as the card.
pub fn server_json() -> Value {
    json!({
        "$schema": "https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json",
        "name": "ai.qompass/qxet",
        "title": "Qxet",
        "description": "Content-addressed store for large binary artifacts: FastCDC chunking, SHA-256-addressed deduplicated chunks, hash-verified fail-closed reads. MCP server (modern era only, 2026-07-28) with an A2A face; the qxet CLI surface is preserved whole in qxet-cli.",
        "version": env!("CARGO_PKG_VERSION"),
        "repository": {"source": "github", "url": "https://github.com/qompassai/qxet"},
        "websiteUrl": "https://qompass.ai/solutions/mcp-servers/",
        "packages": [{
            "registryType": "cargo",
            "identifier": "qxet-serve",
            "version": env!("CARGO_PKG_VERSION"),
            "transport": {"type": "stdio"}
        }],
        "_meta": {
            "io.modelcontextprotocol.registry/publisher-provided": {
                "ai.qompass/generated-from": generated_from(),
                "ai.qompass/identity": {
                    "publisher": "Qompass AI",
                    "about": "https://qompass.ai/about",
                    "contact": "mailto:map@qompass.ai",
                    "githubOrganization": "https://github.com/qompassai",
                    "githubMaintainer": "https://github.com/PhaedrusFlow",
                    "cratesIoMaintainer": "https://crates.io/users/PhaedrusFlow",
                    "orcid": "https://orcid.org/0000-0002-0302-4812",
                    "mcpCatalog": "https://qompass.ai/solutions/mcp-servers/",
                    "zenodoCommunity": "https://zenodo.org/communities/qompassai"
                }
            }
        }
    })
}

/// The MCP Server Card (SEP-1649 shape, `.well-known/mcp/
/// server-card.json`): the registry facts plus the live tool
/// list, from the same generator inputs as the agent card.
pub fn server_card() -> Value {
    json!({
        "name": "ai.qompass/qxet",
        "title": "Qxet",
        "description": "Content-addressed store for large binary artifacts (model weights, datasets, checkpoints). MCP server (modern era only, 2026-07-28) with an A2A face over the same operations.",
        "version": env!("CARGO_PKG_VERSION"),
        "repository": {"source": "github", "url": "https://github.com/qompassai/qxet"},
        "transport": {
            "type": "stdio",
            "command": "qxet-serve",
            "args": ["mcp"],
            "protocolEra": "2026-07-28"
        },
        "tools": mcp::tools_list_json()["tools"],
        "generatedFrom": generated_from()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_covers_every_live_tool() {
        let card = agent_card(None);
        let names = live_tool_names();
        assert_eq!(names.len(), crate::mcp::TOOL_NAMES.len());
        let mut covered: Vec<String> = Vec::new();
        for skill in card["skills"].as_array().unwrap() {
            for t in skill["tools"].as_array().unwrap() {
                covered.push(t.as_str().unwrap().to_string());
            }
        }
        covered.sort();
        let mut want = names.clone();
        want.sort();
        assert_eq!(covered, want);
    }

    #[test]
    fn card_is_not_pending_and_names_both_faces() {
        let card = agent_card(None);
        let text = card.to_string();
        assert!(!text.contains("\"pending\""));
        assert!(text.contains("2026-07-28"));
        assert_eq!(card["supportedInterfaces"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn card_name_is_the_live_server_name() {
        // gunsmith verify compares the card name against the MCP
        // serverInfo name (case-insensitively). The card once
        // carried the display title "Qxet" against the live
        // "qxet-serve" — the one-field disagreement of record.
        let card = agent_card(None);
        assert_eq!(card["name"], mcp::SERVER_NAME);
    }

    #[test]
    fn server_card_carries_the_live_tools() {
        let card = server_card();
        let tools = card["tools"].as_array().unwrap();
        assert_eq!(tools.len(), crate::mcp::TOOL_NAMES.len());
        assert_eq!(card["name"], "ai.qompass/qxet");
    }
}
