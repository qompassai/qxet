# Capability doc — qxet

- **Server:** qxet-serve 0.2.0 (`ai.qompass/qxet`)
- **Implementation:** rmcp (`rmcp =3.8.0`, fleet pin)
- **Protocol era:** 2026-07-28
- **Transport:** stdio (`/opt/qxet/bin/qxet-serve mcp`)
- **Surface of record:**
  - The installed server at `/opt/qxet/bin/qxet-serve` (live probe, 2026-12-11)
  - This repo's source at `3511c9d` (main) — `crates/qxet-serve/src/mcp.rs`, `app.rs`, `dispatch.rs`, `card.rs`
  - The installed specs at `/opt/qxet/specs/server.json` and `/opt/qxet/specs/agent-card.json`
- **Evidence rule:** every claim below traces to the live probe (2026-12-11) or to source in this tree — file named where it matters.
- **Scope:** this doc is descriptive and prescriptive only; it changes no code.
- **Note on other faces:** the same binary also serves A2A over HTTP (`serve` / `a2a` verbs) and CLI verbs, all sharing `dispatch.rs`; this doc covers the MCP face only.

---

## Format spec — the fixed section set for every fleet capability doc

- Every fleet MCP server carries one capability doc in its repo's docs, following this exact section set, in this order:
  - **0. Header**
    - Server name, version, registry name, implementation, protocol era, transport
    - The surface of record (installed binary / card / specs) and the date of the probe the doc rests on
    - Example:
    ```markdown
    # Capability doc — qxet

    - **Server:** qxet-serve 0.2.0 (`ai.qompass/qxet`)
    - **Implementation:** rmcp
    - **Protocol era:** 2026-07-28
    - **Transport:** stdio
    - **Surface of record:** the installed server at `/opt/qxet/bin/qxet-serve` (probe date 2026-12-11)
    ```
  - **1. Instructions**
    - The server's `instructions` string, drafted to the surveyed pattern (see the fleet instructions survey)
    - First line ≤ 250 chars carrying the key rule (some clients show only the first 250 chars of a deferred server's first line)
    - Call rules paired with skip rules
    - Failure behaviour stated
    - Total ≤ 2,048 chars (the known client truncation ceiling)
    - The doc prints the string verbatim and its two counts
    - Example (excerpt — the string as entered, first and last lines shown):
    ```json
    "instructions": "Use qxet for content-addressed storage of large binaries: store_put returns the qxet:<sha256> content ID that store_get and every later call must use exactly — never invent, shorten, or guess an ID.\n…\nRead every failure by its typed code — QX-CORRUPT-CHUNK, QX-MISSING-CHUNK, QX-STORE-NOT-FOUND, QX-CONFIG, QX-ARG and the rest — in the isError payload {\"error\":{\"code\",\"message\"}} and stop: a hash mismatch or a failed get leaves nothing behind and is the store working, not an error to route around."
    ```
  - **2. Capability declarations**
    - Field by field, alphabetical (completions, experimental, extensions, logging, prompts, resources, tools)
    - Current declaration (from a live discover/probe or the code)
    - Recommended declaration
    - The behaviour that backs it — or why it stays undeclared
    - No recommended declaration without the behaviour that backs it
    - Example (one field, entered as qxet enters it):
    ```json
    "resources": {}
    ```
    - Example (the field's doc entry):
    ```markdown
    - **Current:** declared `{}`
    - **Recommended:** keep `{}`
    - **Why:** `list_resources` returns exactly one resource and `read_resource` renders it from live state; no `subscribe` (no update notifications exist) and no `listChanged` (the list is static per build).
    ```
  - **3. Per-tool annotations**
    - A table over *every* tool from a live `tools/list`
    - The four hints (readOnly, destructive, idempotent, openWorld)
    - Current value (or "unset → spec default") and recommended value
    - Each justified by what the tool does in code
    - The meaning of each hint, with its spec citation
    - Example (one tool's row, and the profile it comes from):
    ```markdown
    | store_verify | T | F | T | F | Rehashes every chunk referenced by every manifest; reports, changes nothing. |
    ```
    ```json
    "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
    ```
  - **4. Completions candidates**
    - Which prompt arguments / resource-template variables should complete, and from which server-held set
    - If no surface exists where completions apply, the doc says so plainly, with the evidence
    - Example (the exchange a candidate would serve):
    ```json
    → { "method": "completion/complete",
        "params": {
          "ref": { "type": "ref/prompt", "name": "recall" },
          "argument": { "name": "note", "value": "dec" } } }

    ← { "result": { "completion": {
          "values": ["decisions.md", "december-walk.md"],
          "total": 2, "hasMore": false } } }
    ```
    - Example (the no-surface verdict, as qxet's doc states it):
    ```markdown
    - **Verdict: none.** Live probes return `-32601` for `prompts/list` and `resources/templates/list`, and the single resource is a fixed URI with no template variables — there is no argument surface a `completion/complete` handler could serve.
    ```
  - **5. Structured-output candidates**
    - Which tools should declare `outputSchema` and return `structuredContent` (schema shape sketched for the top candidates)
    - Which stay text, and why
    - Example (one candidate's declaration):
    ```json
    "outputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "size_bytes": { "type": "integer" } }, "required": ["id"] }
    ```
  - **6. Gaps summary**
    - The delta between current and recommended, ordered by value
    - The implementation backlog this doc creates
    - Example (one gap entry):
    ```markdown
    - **1. No `instructions`.**
      - The highest-leverage gap: every client session currently meets qxet as a bare tool list.
      - Fix: set the §1 string in `get_info`. One string, no surface change.
    ```

---

## 1. Instructions

- **Current state: none.**
  - A live `server/discover` against the installed server returns `supportedVersions`, `capabilities`, and `serverInfo` (in `_meta`) — no `instructions`.
  - In source, `get_info` (`crates/qxet-serve/src/mcp.rs`, `impl ServerHandler for QxetServer`) builds server info, protocol version, and capabilities only; no instructions are set anywhere in the tree.
- **Counts:** 1,799 chars total; first line 198 chars.
- **Cite:** [MCP schema — `instructions` on the discover/initialize result](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter:**

```json
"instructions": "Use qxet for content-addressed storage of large binaries: store_put returns the qxet:<sha256> content ID that store_get and every later call must use exactly — never invent, shorten, or guess an ID.\nQxet is the content-addressed store MCP (qxet-serve). It chunks files with FastCDC, addresses every chunk by SHA-256 and deduplicates it, and records a JSON manifest whose ID is the SHA-256 of its canonical form; reads rehash every chunk and fail closed.\nCall store_init first only when no store exists at the target directory; re-initialising a healthy store is idempotent, but a chunking-parameter mismatch is refused. Otherwise resolve the store the CLI way: an explicit store argument wins, then the serve default (--store / QXET_STORE / config), then discovery from the working directory.\nCall store_put to store a file, store_list to see what a store holds, and store_verify before trusting a store you did not just write. Call store_get only with an ID store_put or store_list returned, and name one destination only: out, or out_dir, or neither — never both.\nCall store_gc as a dry run first (the default); only pass apply=true when deletion of unreferenced chunks is explicitly intended — apply=true is the one destructive call on this surface. Call selftest only as a positive control when the server or a store setup is in doubt; it works on a throwaway temp store.\nIf the task is not storing, retrieving, listing, verifying, or collecting a large binary artifact, do not call qxet at all.\nRead every failure by its typed code — QX-CORRUPT-CHUNK, QX-MISSING-CHUNK, QX-STORE-NOT-FOUND, QX-CONFIG, QX-ARG and the rest — in the isError payload {\"error\":{\"code\",\"message\"}} and stop: a hash mismatch or a failed get leaves nothing behind and is the store working, not an error to route around."
```

- **Drafting notes** — each rule forced by the live surface or by source:
  - The ID rule is first because it is the surface's main misuse mode: `store_get`'s `id` accepts `qxet:<sha256>` or bare 64-hex (`tool_specs()` in `mcp.rs`), and every other handle flows from IDs `store_put` / `store_list` returned.
  - The store-resolution sentence is `dispatch.rs`'s `resolve_store` rule verbatim in substance (explicit `store` → serve default → discovery from the working directory); callers who omit it land in whatever store discovery finds.
  - The gc sentence is load-bearing: `store_gc` is dry-run by default and `apply=true` deletes — the draft names it as the one destructive call, matching its annotation (§3).
  - The failure sentence names the typed-code payload shape from `dispatch.rs` (`ToolError::to_payload` → `{"error":{"code","message"}}`), not a generic "errors happen".
- **Status: DRAFT ONLY** — this string is a recommendation in this doc; no server code was changed to set it.

## 2. Capability declarations

- **Source:** the live `server/discover` result (installed server, 2026-12-11).
- **Current declarations, as returned:**

```json
"capabilities": {
  "extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } },
  "resources": {},
  "tools": {}
}
```

- **Net:**
  - The declared set is already honest.
  - The only capability-class gap is not in this object at all — it is the missing `instructions` (§1), which the era carries on the discover result, not inside `capabilities`.

### completions

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - No surface exists for completions to attach to: live `prompts/list` and `resources/templates/list` both answer `-32601` (method not found) (see §4).
  - Declaring it would promise a handler with nothing to complete.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (only if a surface existed — qxet enters nothing):

```json
"completions": {}
```

### experimental

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server offers no experimental, non-standard capability.
  - Everything it does is in the era's core surface or the one declared extension.
- **Cite:** [MCP schema — `experimental` capability map](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter** (qxet enters nothing):

```json
"experimental": {}
```

### extensions

- **Current:** `io.modelcontextprotocol/ui` with `mimeTypes: ["text/html;profile=mcp-app"]`
- **Recommended:** keep, unchanged
- **Why:**
  - Backed in code: `crates/qxet-serve/src/app.rs` serves the store manifest as the `ui://qxet/store-manifest` resource (SEP-1865), rendered at read time from a fresh `store_list` dispatch.
  - `store_list`'s tool definition carries the `_meta.ui.resourceUri` link.
  - Verified live: the extension is in discover, the resource is in `resources/list`, and the link is on the tool in `tools/list`.
- **Cite:** [MCP — Extensions overview](https://modelcontextprotocol.io/extensions/overview)
- **What you enter:**

```json
"extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } }
```

### logging

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server emits no `notifications/message`; its diagnostics go to stderr.
  - Logging is also deprecated in the 2026-07-28 era.
  - Nothing to declare.
- **Cite:** [MCP — Logging](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/logging)
- **What you enter** (qxet enters nothing):

```json
"logging": {}
```

### prompts

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server defines no prompts; the handler implements no `list_prompts`, and live `prompts/list` answers `-32601` rather than an empty list (see §6, gap 3).
  - Its guidance to callers belongs in `instructions` (§1), not in prompt templates it does not have.
- **Cite:** [MCP — Prompts](https://modelcontextprotocol.io/specification/2026-07-28/server/prompts)
- **What you enter** (qxet enters nothing):

```json
"prompts": { "listChanged": false }
```

### resources

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: `list_resources` returns exactly one resource (the Apps store-manifest board, `ui://qxet/store-manifest`) and `read_resource` renders it from live state; any other URI is a typed `invalid_params` refusal ("unknown resource").
  - No `subscribe` — no resource-update notifications exist.
  - No `listChanged` — the list is one static entry per build; both flags correctly absent.
  - Note the asymmetry: `resources/templates/list` is not implemented (`-32601` live) — there are no templates, but the method answer is a protocol error rather than an empty list (§6, gap 3).
- **Cite:** [MCP — Resources](https://modelcontextprotocol.io/specification/2026-07-28/server/resources)
- **What you enter:**

```json
"resources": {}
```

### tools

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: 7 tools served from compiled-in definitions (`tool_specs()` / `tool_definitions()` in `mcp.rs`); the live list matches `TOOL_NAMES`, the agent card, and both generated cards (asserted by `tests/mcp_smoke.rs`).
  - No `listChanged` — the tool list cannot change within a build, so the flag's absence is accurate.
- **Cite:** [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter:**

```json
"tools": {}
```

## 3. Per-tool annotations

- **Source:** live `tools/list` against the installed server — **7 tools**, and every one carries all four hints explicitly; qxet sets annotations from birth.
- **In source:** per-tool triples in `tool_specs()` (`crates/qxet-serve/src/mcp.rs`), expanded by `tool_definitions()` via `ToolAnnotations::from_raw(None, readOnly, destructive, idempotent, Some(false))` — so `openWorldHint` is explicitly `false` on all 7 and `title` is unset.
  - `READ` profile = (readOnly T, destructive F, idempotent T), used by `store_list`, `store_verify`, `selftest`.
  - Writes carry individual triples: `store_init` / `store_put` / `store_get` = (F, F, T); `store_gc` = (F, T, T).
- **Defaults:** "spec default" never applies, because nothing is unset.
- **Cite:** [MCP — Tools (annotations)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter — the read profile:**

```json
"annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
```

- **What you enter — the additive/idempotent write profile (`store_init`, `store_put`, `store_get`):**

```json
"annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
```

- **What you enter — the destructive write profile (`store_gc`):**

```json
"annotations": { "readOnlyHint": false, "destructiveHint": true, "idempotentHint": true, "openWorldHint": false }
```

- **What each hint means** (spec wording, [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)):
  - **`readOnlyHint`** — if true, the tool does not modify its environment.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`destructiveHint`** — if true, the tool may perform destructive updates to its environment; if false, the tool performs only additive updates.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`idempotentHint`** — if true, calling the tool repeatedly with the same arguments will have no additional effect on its environment.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`openWorldHint`** — if true, the tool may interact with an "open world" of external entities; if false, the tool's domain of interaction is closed.
    - The schema's own example: the world of a web search tool is open, whereas that of a memory tool is not.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **Standing caveat (the schema's own note):** all annotation properties are *hints* — they are not guaranteed to faithfully describe tool behaviour, and clients should never make tool-use decisions based on annotations received from untrusted servers.
    - Cite: [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

### All seven tools

- **Verdict:** the current profile is correct for all seven; no value change recommended.
- **Why:** each triple in `tool_specs()` matches what the corresponding `dispatch.rs` handler actually does — including the two non-obvious calls defended in the notes under the table.

| Tool | readOnly | destructive | idempotent | openWorld | Justification (from the tool definitions and `dispatch.rs`) |
|---|---|---|---|---|---|
| store_init | F | F | T | F | Creates a store's `.qxet/` directory (a write), or opens the existing one. Idempotent by its description and by `Store::init`: re-initialising a healthy store succeeds and changes nothing; a chunking-parameter mismatch is refused (`QX-CONFIG`), not overwritten — so destructive F is exact. |
| store_put | F | F | T | F | Additive only: FastCDC-chunks a file, deduplicates chunks into the store, records its manifest. Idempotent by construction — storing identical content again writes nothing new (`already_present` in the result says so). |
| store_get | F | F | T | F | Writes the reassembled artifact to a caller-named destination (`out`, `out_dir`, or the working directory), so not read-only. Not destructive: the destination is explicitly the caller's, the bytes are the hash-verified artifact requested, and a failed get leaves nothing behind. Idempotent: a repeat writes the same verified bytes to the same destination. |
| store_list | T | F | T | F | Pure read: content ID, recorded name, size, chunk count, distinct stored bytes, creation time per artifact. Also the Apps board's backing tool (the `_meta.ui` link is not an annotation concern). |
| store_verify | T | F | T | F | Pure read: rehashes every chunk referenced by every manifest and reports corruption without stopping at the first problem; changes nothing. |
| store_gc | F | T | T | F | The one destructive write — but only on `apply=true`: the default call is a dry run reporting orphan counts and bytes. Destructive T correctly covers the worst case a client must gate. Idempotent T: a repeated apply finds no orphans left to remove and converges. Refuses outright if any manifest fails to parse, so a partial mark set can never delete live chunks. |
| selftest | T | F | T | F | The positive control (init → put ×2 → list → get → verify → gc dry run). Annotated read-only — see the caveat note below: its writes are confined to a throwaway store in the temp dir, removed afterwards either way, and it never touches a caller's store. |

- **The `selftest` caveat, recorded plainly:**
  - Strictly, `selftest` does modify its environment transiently — `run_selftest` (`dispatch.rs`) creates files under the system temp dir before removing them.
  - The recommendation is to **keep readOnly T**: the hint's purpose is to tell a client whether a call can affect the caller's own state, and selftest's whole contract is that it cannot — no store argument exists, and the temp store is removed on both success and failure paths.
  - If the fleet later adopts a strict no-transient-writes reading of the hint, this is the one row that flips (to F / F / T / F); the doc records the tension rather than hiding it.
- **openWorld F is correct for all 7:** qxet interacts only with the local filesystem paths the caller names (a file, a store, a destination), never with an external or open set of entities.

## 4. Completions candidates

- **Verdict: none — plainly, with the evidence.**
- **Why:**
  - Completions attach to prompt arguments and resource-template variables.
  - Live probes of the installed server return `-32601` (method not found) for both `prompts/list` and `resources/templates/list`.
  - The single resource is a fixed URI (`ui://qxet/store-manifest`) with no template variables.
  - There is no argument surface a `completion/complete` handler could serve, so the `completions` capability stays undeclared (§2).
- **The near-miss worth recording:**
  - `store_get`'s `id` argument is chosen from a server-held set (content IDs returned by `store_put` / `store_list`), which *looks* like a completions candidate.
  - But completions do not apply to tool arguments — only to prompt arguments and resource-template variables.
  - Likewise the `store` argument is a filesystem path, which is the client's completion domain, not the server's.
  - If qxet ever grows prompts (e.g. a "retrieve" prompt taking an artifact argument), that argument becomes the first real candidate, completing from the resolved store's manifest list.
  - Until then: nothing to build.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (the exchange shape, for when a surface exists — qxet serves none today):

```json
→ { "method": "completion/complete",
    "params": {
      "ref": { "type": "ref/prompt", "name": "recall" },
      "argument": { "name": "note", "value": "dec" } } }

← { "result": { "completion": {
      "values": ["decisions.md", "december-walk.md"],
      "total": 2, "hasMore": false } } }
```

## 5. Structured-output candidates

- **The finding:**
  - No tool declares an `outputSchema`, and — unlike servers whose wrapper already emits it — no tool returns `structuredContent` either.
  - In source, `render()` (`crates/qxet-serve/src/mcp.rs`) wraps every success as a single text content block holding the dispatch result's JSON string, and every domain failure as an `isError` text block holding the typed payload.
  - The payloads underneath are already stable, self-describing JSON: every `dispatch.rs` handler returns a flat `json!({...})` object with named fields. The shape discipline exists; only the emission and the declaration are missing.
- **Recommendation:** make `render()` also set `structuredContent` from the same `Value` it already serialises, and declare `outputSchema` per tool — reads and the put receipt first.
- **Cite:** [MCP — Tools (`outputSchema` / `structuredContent`)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

- **Candidate 1 — store_list** (the listing every caller — and the Apps board — consumes first; shape verbatim from `dispatch.rs`, plus the manifest/dedup view the Apps resource renders from it)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "store_root": { "type": "string" }, "count": { "type": "integer" }, "artifacts": { "type": "array", "items": { "type": "object", "properties": { "id": { "type": "string" }, "id_hex": { "type": "string" }, "name": { "type": "string" }, "size_bytes": { "type": "integer" }, "chunk_count": { "type": "integer" }, "stored_bytes": { "type": "integer" }, "created_unix_secs": { "type": "integer" } } } } }, "required": ["store_root", "count", "artifacts"] }
```

- **Candidate 2 — store_put** (the receipt is the caller's handle: the content ID plus the dedup accounting)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "id_hex": { "type": "string" }, "name": { "type": "string" }, "size_bytes": { "type": "integer" }, "chunk_count": { "type": "integer" }, "new_chunk_count": { "type": "integer" }, "already_present": { "type": "boolean" }, "store_root": { "type": "string" } }, "required": ["id", "name", "size_bytes"] }
```

- **Candidate 3 — store_verify** (the integrity verdict; the dedup/corruption stats a client should consume as data, not parse from text)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "store_root": { "type": "string" }, "artifacts_checked": { "type": "integer" }, "chunks_checked": { "type": "integer" }, "corrupt_chunks": { "type": "array", "items": { "type": "string" } }, "corrupt_manifests": { "type": "array", "items": { "type": "string" } }, "clean": { "type": "boolean" } }, "required": ["clean", "artifacts_checked", "chunks_checked"] }
```

- **Candidate 4 — store_gc** (the dedup-reclaim stats; `dry_run` is the field a client must not have to scrape)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "store_root": { "type": "string" }, "dry_run": { "type": "boolean" }, "orphan_chunk_count": { "type": "integer" }, "orphan_bytes": { "type": "integer" }, "removed_chunk_count": { "type": "integer" }, "removed_bytes": { "type": "integer" }, "skipped_file_count": { "type": "integer" } }, "required": ["dry_run", "orphan_chunk_count", "removed_chunk_count"] }
```

- **Candidate 5 — store_init / store_get / selftest** (small, stable receipts; same pattern, lower urgency)
  - `store_init`: `{ "root": string, "store_dir": string }`.
  - `store_get`: `{ "id": string, "path": string, "store_root": string }`.
  - `selftest`: a `pass` flag plus the per-check outcomes (`run_selftest`'s report) — pin the exact field set from the handler's return value at implementation time.
  - **What you enter (store_get):**

```json
"outputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "path": { "type": "string" }, "store_root": { "type": "string" } }, "required": ["id", "path"] }
```

- **What stays text: error results, deliberately.**
  - A domain failure is a typed payload — `{"error":{"code":"QX-CORRUPT-CHUNK","message":"…"}}` — carried in an `isError` result.
  - The `code` is already the machine-readable part; forcing the whole refusal into an `outputSchema` (which describes success results) would spend schema budget where no client needs it.
  - Protocol-level failures stay protocol errors, as today: an unknown tool is `-32602` from `call_tool`, an unknown resource is `invalid_params`.

## 6. Gaps summary — the backlog this doc creates, ordered by value

- **1. No `instructions`.**
  - The highest-leverage gap: every client session currently meets qxet as a bare tool list.
  - The non-obvious rules (IDs are used exactly as returned, the store-resolution order, gc's dry-run default versus its one destructive mode, typed-failure semantics) are exactly what the field exists to carry.
  - Fix: set the §1 string in `get_info`. One string, no surface change.
- **2. `outputSchema` declared on 0 of 7 tools and `structuredContent` returned by none.**
  - Every dispatch handler already returns a flat, named-field JSON object; `render()` throws the structure away by serialising it into a text block.
  - A client that wants the manifest, the dedup accounting (`new_chunk_count` / `already_present`), or the verify/gc stats must parse JSON out of text today.
  - Fix: set `structured_content` in `render()` from the same `Value`, and declare the §5 schemas, `store_list` / `store_put` / `store_verify` / `store_gc` first. Declaration-plus-emission work against an existing payload discipline.
- **3. `prompts/list` and `resources/templates/list` answer `-32601` instead of empty lists.**
  - The handler implements neither method, so a client that probes the full list surface (as fleet probes do) gets method-not-found where sibling servers answer `[]`.
  - The declarations are honest (prompts undeclared, no templates exist) — this is a compatibility wart, not a false promise. The same probe also saw `ping` answered with a `-32601` error frame, which belongs in the same look.
  - Fix: implement the two list handlers returning empty lists (and check the ping path through the era guard). Small handler work, no surface change.
- **4. `selftest`'s readOnly hint rests on a confinement argument, not on a literal reading.**
  - It transiently writes a throwaway temp store (removed on both paths) while annotated readOnly T (§3 caveat).
  - Fix, only if the fleet adopts the strict reading: flip its triple to (F, F, T) in `tool_specs()`. One tuple, recorded here so the decision is made deliberately either way.
- **Everything else probed needs no work:**
  - The capability declarations, including the Apps extension
  - All seven tools' remaining annotation values
  - The absence of completions and prompts
  - The typed-error discipline (domain failures as `isError` payloads, unknown tool/resource as protocol errors)
