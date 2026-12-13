# CLAUDE.md — qxet (qxet-capdoc-20261211)

Read `AGENTS.md` first: it is the primary instruction file for this
repo. Do not assume another instruction file was auto-loaded. If
anything here conflicts with `AGENTS.md`, surface the conflict instead
of silently weakening the repo rules in `AGENTS.md`.

## What this repo is (from the evidence)

QXet: Quality AI eXchange — content-addressed storage for large binary
artifacts (model weights, datasets, checkpoints). Files are chunked
with FastCDC content-defined chunking, every chunk is addressed by its
SHA-256, identical chunks are stored once across all artifacts, and
every read verifies hashes and fails closed on any mismatch.
Local-first, no network. Design of record: `DESIGN.md`. Licensed
Apache-2.0.

## Claude Code notes

- Skills discovery: this repo carries skills under `skills/` —
  `qxet-integrity` (verify a store, collect garbage, selftest, via the
  qxet-serve MCP tools or the qxet CLI) and `qxet-store` (store,
  retrieve, and list artifacts via the qxet-serve MCP tools or the qxet
  CLI). Claude Code skills, if added in its own slot, live under
  `.claude/skills/`; do not confuse the two locations.
- Memory: the evidence shows memory at `.ai/memory/current.md` for
  this repo (status and standing rules, including that code changes
  are pushed only under the Owner's explicit direction). Read it
  before starting work.
- Workspace shape (from `Cargo.toml`): crates `qxet-core`, `qxet-cli`,
  and `qxet-serve` under `crates/`; `hf_xet/` and `data/` are excluded
  from the workspace and, per `.ai/memory/current.md`, are reference
  material that does not compile and that nothing in v0.1 depends on.
- Status per the evidence: v0.1.0's local store and CLI are implemented
  and gated (fmt, strict clippy, 39 tests); remotes, the Hub protocol,
  and Python bindings are v0.2 and do not exist yet. Do not describe
  them as present.
