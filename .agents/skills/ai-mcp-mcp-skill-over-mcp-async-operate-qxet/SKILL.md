---
name: ai-mcp-mcp-skill-over-mcp-async-operate-qxet
description: "Qxet — the fleet's content-addressed store for large binary artifacts (model weights, datasets, checkpoints): FastCDC chunking, SHA-256-addressed deduplicated chunks, canonical-JSON manifests, hash-verified fail-closed reads. Faces: the qxet CLI (qxet-cli) and qxet-serve (MCP modern era 2026-07-28 + A2A on 127.0.0.1:8735 + CLI verbs over one shared dispatch). Use when storing, fetching, listing, verifying, or garbage-collecting large artifacts with content IDs, or wiring qxet into a pipeline."
compatibility: Requires the qxet CLI (qxet-cli) or qxet-serve (MCP modern era only, or A2A on loopback) and a store directory holding config.toml or discoverable from the working directory.
metadata:
  content_label: sfw
---

# Qxet

Qxet (Quality AI eXchange) is the estate's local content-addressed
store for large binary artifacts — model weights, datasets,
checkpoints. Its guarantees are the point:

- **Content-defined chunking** (FastCDC, 16 KiB min / 64 KiB avg /
  256 KiB max): identical content chunks identically, so dedup
  works across artifacts and near-duplicates share chunks.
- **SHA-256 addressing everywhere**: chunk files are named by
  their hash; a manifest's ID is the SHA-256 of its canonical
  JSON form. The content ID `qxet:<sha256>` is the handle.
- **Fail-closed reads**: every get rehashes every chunk; a
  mismatch or a missing chunk is a typed refusal and leaves
  nothing behind. Output is temp-file + rename, only after the
  whole artifact verifies.
- **Stores are user data**: a store lives where the user put it
  (`.qxet/` in a chosen directory). Store resolution mirrors the
  CLI exactly: explicit path (opened if it holds `config.toml`,
  else a discovery start) → serve default (`--store` /
  `QXET_STORE` / config) → discovery from the working directory.

## Faces

- **`qxet` (qxet-cli)** — the v0.1 CLI: `init`, `put`, `get`,
  `list`, `verify`, `gc` (gc is dry-run unless `--apply`).
- **`qxet-serve`** — the protocol faces over the same core, one
  shared dispatch:
  - MCP over stdio (`qxet-serve mcp`), modern era 2026-07-28
    only, behind the fleet era guard (legacy `initialize` →
    `-32022`). Tools: `store_init`, `store_put`, `store_get`,
    `store_list`, `store_verify`, `store_gc` (dry-run default),
    `selftest`.
  - A2A over HTTP (`qxet-serve a2a`, default `127.0.0.1:8735`):
    card at `/.well-known/agent-card.json`; `message/send` tasks
    whose data part is `{"tool": ..., "arguments": {...}}`.
  - Combined face (`qxet-serve serve`): the MCP stdio face and
    the A2A HTTP face served together in one process (the
    binary's own header: "`serve` (both)"; verified in source
    2026-12-19, `crates/qxet-serve/src/main.rs`).
  - CLI verbs (`init/put/get/list/verify/gc`, `tools-list`,
    `card`, `server-json`, `server-card`) over the same dispatch.

Typed failures are `QX-*` codes (`QX-ARG`, `QX-CONFIG`,
`QX-CORRUPT-CHUNK`, `QX-CORRUPT-MANIFEST`, `QX-INVALID-ID`,
`QX-INVALID-NAME`, `QX-IO`, `QX-MISSING-CHUNK`,
`QX-NO-SUCH-ARTIFACT`, `QX-STORE-NOT-FOUND`, `QX-TOO-LARGE`,
`QX-TOOL`, `QX-TIMEOUT`) — values callers can branch on, never
bare prose.

## Worked calls

The operator-grade call shapes (folded into this skill from the
in-repo pair `skills/qxet-store/` + `skills/qxet-integrity/` on
2026-12-20 under the M-7 ruling; the pair is retired in-repo and
this skill is the sole operator source). The same shapes serve
the CLI verbs and the A2A data part:

- `store_init {"dir": "<dir>"}` — create a store in `<dir>/.qxet`
  (or open the existing one there). Idempotent.
- `store_put {"path": "<file>", "store": "<store>"}` — chunk and
  store a file. Returns `id` (`qxet:<sha256>`), `name`, sizes and
  chunk counts. Putting identical content again writes nothing
  new (`already_present: true`).
- `store_get {"id": "<id>", "out": "<file>"}` — reassemble an
  artifact, verifying every chunk. Use `out` for an exact path,
  `out_dir` for a directory (the recorded name is used), or
  neither for the recorded name in the working directory. A
  failed get leaves nothing behind.
- `store_list {"store": "<store>"}` — every artifact: ID, name,
  size, chunk count, distinct stored bytes, creation time.
- `store_verify {"store": "<store>"}` — rehashes every chunk
  referenced by every manifest and reports — without stopping at
  the first problem — how many artifacts and chunks were
  checked, the corrupt chunk hashes, the corrupt manifest IDs,
  and a `clean` flag. Verification is read-only. A store that
  does not verify clean is not a source of truth: artifacts read
  from it fail closed at get time anyway (`QX-CORRUPT-CHUNK`,
  `QX-MISSING-CHUNK`), but verify finds the damage before a get
  depends on it.
- `store_gc {"store": "<store>"}` — collects chunks no manifest
  references. Dry run by default: with no `apply` it only reports
  `orphan_chunk_count` / `orphan_bytes`. Pass `"apply": true` to
  actually delete; the report then carries `removed_chunk_count`
  / `removed_bytes`. GC refuses to run if any manifest fails to
  parse — a partial mark set could delete live chunks, so a
  corrupt manifest blocks collection until it is dealt with.
- `selftest {}` — the positive control for the machinery itself:
  it composes init → put → put (idempotency) → list → get
  (byte-exact round trip) → verify → gc dry run against a
  throwaway store and returns every check's outcome.

Every operation except `store_init` takes an optional `store`: a
`.qxet` directory itself, or any directory to discover the store
from (the search walks up). With no `store`, the serve default
applies, then discovery from the working directory — exactly the
CLI's rule (see the store-resolution paragraph at the head of
this skill).

## Repo and standard

Repo: qompassai/qxet (mirror of record: primo
`~/.GH/Qompass/qxet`). Crates: `qxet-core` (the store),
`qxet-cli`, `qxet-serve`. Derived artefacts per the repo
standard: `server.json` (`ai.qompass/qxet`),
`.well-known/agent-card.json`, `.well-known/mcp/server-card.json`
— generated by `qxet-serve card|server-json|server-card` from the
live tools/list, never hand-maintained. The former in-repo skills
(`skills/qxet-store/`, `skills/qxet-integrity/`) were folded into
this skill on 2026-12-20 (M-7: registry skill governs) and
retired in-repo; this skill is the sole operator source.

## XDG conformance

qxet-serve's own config (`serve.toml`: bind, default store,
system-dirs opt-in) resolves per the fleet XDG standard:
`$XDG_CONFIG_HOME/qxet/serve.toml` (fallback `~/.config/...`),
per-user and rootless by default; system-wide XDG dirs are read
only under `--system-dirs` / `QXET_SYSTEM_DIRS=1`. Serve keeps no
other persistent state (the A2A task store is in-memory). Stores
themselves are NOT app state and are never relocated to XDG
locations.

## Discipline

- Record the `qxet:<id>` a put returns; names are metadata, IDs
  are identity.
- `QX-NO-SUCH-ARTIFACT` means the ID is not in this store —
  check you are addressing the right store before retrying.
- Verify before trusting a store you did not just write
  (`store_verify`); gc only after verify — gc refuses on a
  corrupt manifest by design.
- `selftest` is the health proof for an install: it composes the
  real operations against a throwaway store and touches nothing
  real.

## Guardrails

- Preconditions: the store in hand is the one the task names, resolved by the CLI's own order (explicit path, serve default, discovery from the working directory) before any verb runs against it.
- Forbidden: reading an artifact from a store that does not verify clean as if it were a source of truth — gets fail closed anyway, verify finds the damage first; running store_gc with apply on a store whose manifests do not all parse (GC refuses by design — a partial mark set could delete live chunks); treating a dry-run GC report as a deletion.
- Stop conditions: a chunk or manifest fails verification (QX-CORRUPT-CHUNK, QX-CORRUPT-MANIFEST, QX-MISSING-CHUNK) — stop; the typed refusal names the damage and nothing is left behind by a failed get.
- Owner-escalation acts: applying a GC, and destroying a store, are the store owner's acts; this skill's default GC posture is dry-run.

## Outputs

- Artefacts: the qxet acts of record — store initialisation, put results (content ID qxet:<sha256>, name, sizes, chunk counts, already_present where content dedupes), verified gets (temp-file plus rename, only after the whole artifact verifies), store listings, verify reports (artifacts and chunks checked, corrupt hashes and manifest IDs, clean flag), and GC reports (dry-run by default).
- Homes: the store the task names; fetched artifacts land at the out path or directory the get call names.
- Formats: canonical-JSON manifests; content IDs as qxet:<sha256>; typed QX-* failure codes callers can branch on, never bare prose.
- Verification: store_verify rehashes every chunk referenced by every manifest without stopping at the first problem; a get rehashes every chunk before its rename lands.
- Failure output: the typed QX-* refusal verbatim, naming the chunk, manifest, or store it failed on.
