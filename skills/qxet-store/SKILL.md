---
name: qxet-store
description: Store, retrieve, and list large binary artifacts with the qxet content-addressed store — via the qxet-serve MCP tools (store_init, store_put, store_get, store_list) or the qxet CLI. Use when you need to stash a model, dataset, or checkpoint so it is deduplicated, content-addressed, and verifiable, or fetch one back by its content ID.
metadata:
  content_label: sfw
---

# Qxet store operations

Qxet is a local content-addressed store for large binary
artifacts. Files are split with FastCDC chunking; every chunk is
addressed by its SHA-256 and stored once; a manifest per artifact
records the ordered chunk list, and the manifest's ID (the
SHA-256 of its canonical form) is the artifact's content ID.
Reads rehash every chunk and fail closed on any mismatch.

## The four operations

- `store_init {"dir": "<dir>"}` — create a store in `<dir>/.qxet`
  (or open the existing one there). Idempotent.
- `store_put {"path": "<file>", "store": "<store>"}` — chunk and
  store a file. Returns `id` (`qxet:<sha256>`), `name`, sizes and
  chunk counts. Putting identical content again writes nothing
  new (`already_present: true`).
- `store_get {"id": "<id>", "out": "<file>"}` — reassemble an
  artifact, verifying every chunk. Use `out` for an exact path,
  `out_dir` for a directory (the recorded name is used), or
  neither for the recorded name in the working directory. A failed
  get leaves nothing behind.
- `store_list {"store": "<store>"}` — every artifact: ID, name,
  size, chunk count, distinct stored bytes, creation time.

## Store resolution

Every operation except `store_init` takes an optional `store`:
a `.qxet` directory itself, or any directory to discover the
store from (the search walks up). With no `store`, the serve
default (`--store` / `QXET_STORE` / config) applies, then
discovery from the working directory — exactly the `qxet` CLI's
rule. A store is user data at a user-chosen location; nothing
relocates it.

## Discipline

- Content IDs are the handle: record the `qxet:<id>` a put
  returns; names are metadata, IDs are identity.
- Typed failures (`QX-*` codes) are values, not crashes:
  `QX-NO-SUCH-ARTIFACT` means the ID is not in this store —
  check you are addressing the right store before retrying.
