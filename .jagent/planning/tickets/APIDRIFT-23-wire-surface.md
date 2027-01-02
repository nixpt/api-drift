# APIDRIFT-23 — wire surface: a changed value is Breaking

| Field | Value |
|-------|--------|
| **Status** | in review |
| **Milestone** | M2 |
| **Size** | S |
| **Owner** | claude |
| **Created** | 2026-12-31 |
| **Updated** | 2026-12-31 |

## Problem

`CatalogSurface` is the only surface for a plain table, and a changed row there is
a `Warning` by design (APIDRIFT-14: a re-price). Used for an instruction set, that
rates a renumbered opcode as a `Warning`, though every compiled program then decodes
as something else. Found while applying api-drift to nixpt/crush-ast (CVM1 opcodes).

## Goal

A table whose values are the contract is rated by what a change does to data
already written, without changing what a catalog row means.

## Scope

- in: `WIRE_ATTR`, `WireSurface`, the two severity rules
- out: `ItemKind`. An attribute marker, as `re_export` already is, keeps downstream
  `match`es on `ItemKind` compiling and needs no new snapshot format.
  It also works on other kinds (an enum variant with a wire tag).

## Acceptance

- [x] changed `wire` entry → Breaking, also when the marker is dropped or added in the same change
- [x] added → Warning, removed → Breaking
- [x] a catalog row re-price is still a Warning
- [x] `cargo test --all-features`, clippy, rustdoc and fmt clean

## Notes

The released 0.1.0 has no `ItemKind::Row`, so it refuses a catalog or wire snapshot
with a JSON error. A build of main from before this change reads one but does not know
the marker, so it still rates a changed entry as a Warning.
