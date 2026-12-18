---
name: qxet-integrity
description: Verify a qxet store's integrity and collect its garbage — via the qxet-serve MCP tools store_verify, store_gc, and selftest (or the qxet CLI). Use when a store may be corrupt, before trusting artifacts read from it, when reclaiming space from unreferenced chunks, or when proving the store machinery itself is healthy.
metadata:
  content_label: sfw
---

# Qxet integrity: verify, gc, selftest

## store_verify

`store_verify {"store": "<store>"}` rehashes every chunk
referenced by every manifest and reports — without stopping at
the first problem — how many artifacts and chunks were checked,
the corrupt chunk hashes, the corrupt manifest IDs, and a
`clean` flag. Verification is read-only. A store that does not
verify clean is not a source of truth: artifacts read from it
fail closed at get time anyway (`QX-CORRUPT-CHUNK`,
`QX-MISSING-CHUNK`), but verify finds the damage before a get
depends on it.

## store_gc

`store_gc {"store": "<store>"}` collects chunks no manifest
references. **Dry run by default**: with no `apply` it only
reports `orphan_chunk_count` / `orphan_bytes`. Pass
`"apply": true` to actually delete; the report then carries
`removed_chunk_count` / `removed_bytes`. GC refuses to run if
any manifest fails to parse — a partial mark set could delete
live chunks, so a corrupt manifest blocks collection until it
is dealt with.

Order of work on a suspect store: verify first, gc second. GC
on a store with corrupt manifests is refused by design, not by
accident.

## selftest

`selftest {}` is the positive control for the machinery itself:
it composes init → put → put (idempotency) → list → get
(byte-exact round trip) → verify → gc dry run against a
throwaway store and returns every check's outcome. Run it when
a qxet-serve install or upgrade needs a health proof that does
not touch any real store.
