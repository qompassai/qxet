# CLAUDE.md — Qompass/qxet

`AGENTS.md` in this repo is the primary instruction file. Read it
first, together with `.ai/memory/INDEX.md` and
`.ai/memory/current.md` at session start, and follow its Project
Memory Protocol. This file only adds Claude Code notes specific to
qxet.

## What this repo is

QXet (Quality AI eXchange): local-first, content-addressed storage
for large binary artifacts — model weights, datasets, checkpoints.
Files are chunked with FastCDC content-defined chunking, every
chunk is addressed by its SHA-256 and stored once, manifests are
canonical JSON whose ID is the SHA-256 of their canonical form,
and every read rehashes and fails closed on mismatch. `DESIGN.md`
is the design of record.

## Claude Code notes

- Workspace layout: `crates/qxet-core` (chunking, CAS, manifests,
  verify-on-read, gc), `crates/qxet-cli` (`init`/`put`/`get`/
  `list`/`verify`/`gc`), and `crates/qxet-serve` (the MCP server,
  `ai.qompass/qxet`, modern MCP era only). The CLI surface is
  preserved whole alongside the MCP surface.
- The tool surface's operator skill is the fleet registry skill
  SK-0041 (`ai-mcp-mcp-skill-over-mcp-async-operate-qxet`). The
  former in-repo skills (`skills/qxet-store`,
  `skills/qxet-integrity`) were folded into it and retired
  2026-12-20 (M-7: registry skill governs). Use SK-0041 before
  inventing a store workflow.
- `hf_xet/` and `data/` are reference fragments excluded from the
  workspace; they do not compile and nothing may depend on them.
- Integrity is the product: never add a read path that skips hash
  verification, and keep `gc` dry-run by default (`--apply`
  deletes). Gates are fmt, strict clippy, and the test suite
  including the FastCDC known-answer vectors and corruption suite,
  on the toolchain pinned in `rust-toolchain.toml`.
- Remotes, the Hub protocol, and Python bindings are v0.2 scope
  and do not exist yet; do not document them as available.
