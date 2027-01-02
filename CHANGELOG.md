# Changelog

All notable changes to api-drift are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/) and versions follow
[Semantic Versioning](https://semver.org/); each released version matches a
`v*` git tag.

## [Unreleased]

## [0.2.0] - 2027-01-02

- Merge pull request #15 from nixpt/agent/claude/APIDRIFT-23-wire-tables
- feat: wire surface, and a widening check that reads parameters (APIDRIFT-23, APIDRIFT-24)
- chore(cli): satisfy clippy 1.100 map_unwrap_or
- Merge pull request #12 from nixpt/agent/vega/APIDRIFT-22-inherent-methods
- docs: APIDRIFT-22 ticket and changelog entry
- chore(producer): track inherent methods and associated consts (APIDRIFT-22)
- Merge pull request #11 from nixpt/agent/vega/APIDRIFT-CI-1
- ci: fix the three failing jobs (readme path, fmt/clippy, msrv lock)
- Merge pull request #10 from nixpt/agent/opencode/APIDRIFT-21-reexport-materialization
- memory: APIDRIFT-21 is PR #10 (open, mergeable)
- memory: record APIDRIFT-21 (re-export materialization + id normalization)
- producer: materialize re-exports + normalize rustdoc ids (APIDRIFT-21)
- Merge pull request #8 from nixpt/agent/nixp/APIDRIFT-15-20-fleet-consumers
- plan: file APIDRIFT-15..20 fleet consumers + docs/CONSUMERS.md (six producer→consumer pairs found 2026-09-16)
- handoff: session summary + gated next steps (bro-cli)
- APIDRIFT-10: api-drift CLI (check + note, --json; affected/release-hint stubbed)
- APIDRIFT-12: autoimmune_guard + Suggestion.confidence (evorium auto-apply guard)
- APIDRIFT-7: RustPublicSurface (producer as a Surface) + arniko rustdoc ledger demo
- APIDRIFT-8a: ProtocolSurface + schema_hash + protocol_surface! (8b/9 held: bro-cli in flux)
- APIDRIFT-14: ItemKind::Row + CatalogSurface + catalog_surface! for data contracts
- APIDRIFT-14: checkstand product catalog as a data surface (ItemKind::Row + CatalogSurface)
- APIDRIFT-13: survey checkstand (manual drift discipline -> borrow real-server bar, schemars schema sig, breadboard)
- APIDRIFT-6: workspace conversion + api-drift-ledger crate + Surface/enum_surface! + dogfood
- Merge pull request #6 from nixpt/agent/claude/APIDRIFT-PUBLISH-VERIFY
- ci(publish): verify_auth dispatch input proves the Trusted Publishing exchange without publishing
- Merge pull request #5 from nixpt/agent/claude/APIDRIFT-PUBLISH
- ci: tag-triggered crates.io publish workflow; exclude assets/ from the package; absolute README banner URL
- docs(branding): official logos, icons, banners, and brand guidelines (#4)
- Merge pull request #3 from nixpt/agent/claude/APIDRIFT-RELEASE
- ci: release channel — bump-version script + release workflow (squadron bump-version --install)



### Added

- `surface::WireSurface` and `snapshot::WIRE_ATTR` (APIDRIFT-23): a surface for
  wire and file-format tables (opcodes, record tags, format version constants).
  A changed entry is `Breaking`, because data already written carries the old
  value, and an added one is a `Warning`, because older readers do not know it.
  The format's version is the snapshot's version label. `CatalogSurface` is
  unchanged: a changed catalog row is still a `Warning`.
- `producer` (APIDRIFT-22): **inherent methods and associated consts** are now
  tracked. rustdoc lists an inherent method in `paths` only when something links
  to it, so a `paths`-only walk saw a fraction of a type's methods; the producer
  now walks each struct/enum's `impls`. Keys are `Type::member` (disambiguated
  as `Type::member@SelfType` when several inherent impls define the name),
  signatures include the impl's generics and self type, `#[doc(hidden)]` members
  are skipped (hiding a method reads as a removal), and local aliases of a type
  carry pointer entries. Existing entries keep their spelling, so snapshots
  grow by additions only. See `.jagent/planning/tickets/APIDRIFT-22-inherent-methods.md`.
- `producer` (APIDRIFT-21): **re-export materialization** — public `use` items
  now surface at their reachable local path. Named item re-exports emit one
  alias, module aliases expand their public contents (with a duplicate-segment
  collapse for `pub use zorro_io as io` over a crate that also has an `io`
  module), globs expand into the parent module (including globs of private
  local modules via the index tree), and local `use` chains are resolved.
  Aliases carry `snapshot::RE_EXPORT_ATTR` and a stable signature.
- `producer`: **signature normalization** — rustdoc ids in `resolved_path`,
  `impls`/`implementations`/`items`/`fields`/`variants`/`links` lists, and
  generic params no longer leak into signatures. Type paths prefer the shortest
  local re-export spelling when one exists.

### Fixed

- `classify` (APIDRIFT-24): a widened parameter no longer hides another change.
  The allowlist matched fragments anywhere in the signature text, so
  `f(x: &str)` → `f(x: impl Into<String>, y: u8)` came out `Compatible`. Now
  only parameter types may differ, position by position.
- `classify` (APIDRIFT-24): `Vec<T>` → `&[T]`, `T` → `impl Into<T>` and `&T` →
  `impl AsRef<T>` are `Breaking`. Each stops callers compiling: a mismatched
  type, an argument that no longer infers (`f(1)`, `f(x.into())`), and a missing
  `T: AsRef<T>`. `&Vec<T>` → `&[T]` is now recognised for any element type.
- `classify`: a signature change on a re-export-backed (`re_export`) item is a
  `Warning`, not `Breaking` — the defining crate owns that shape.
- `api-drift-ledger`: `API_DRIFT_UPDATE=1` now rewrites an **existing**
  snapshot and reports `Updated`; previously it only handled the first record.

## [0.1.0] - 2026-09-14

First release: the I/O-free core plus an opt-in rustdoc-JSON producer and an
opt-in serialization layer.

### Added

- `snapshot`: `ApiSnapshot`, `Item`, `ItemKind`; items carry optional
  attribute markers (`attrs`, e.g. `deprecated`, `non_exhaustive`) that
  producers observe and `classify` consumes.
- `diff`: `diff_snapshots` → `ApiDiff { added, removed, changed }`, indexed by
  item path, output sorted by path. Duplicate paths: last item wins on both
  sides.
- `classify`: `classify_diff` → `ClassifiedBreak` with `BreakKind`,
  `Severity`, and the item kind. Rules: additions are `Compatible` except new
  enum variants and struct fields (`Warning`, unless the parent is
  `non_exhaustive` or the item is `deprecated`); removals are `Breaking`;
  function and method signature changes are `Breaking` unless they match the
  widening allowlist (`&str` → `impl Into<String>`, `&T` → `impl AsRef<T>`,
  …); kind changes are `Breaking`.
- `suggest`: `suggest_for_breaks` → `Suggestion` with a structured
  `SuggestionAction` (`RenameCall`, `ReviewRename`, `RemoveItem`,
  `ReviewSignature`, `ReviewKind`, `AddMatchArm`, `ReviewField`, `NoOp`) and
  an `auto_appliable` flag. Rename detection requires the same parent module,
  the same item kind, and a signal: identical signature modulo the leaf name
  gives an auto-appliable `RenameCall`; a small edit distance gives a
  review-only `ReviewRename`.
- `producer` feature: `snapshot_from_rustdoc_json` / `snapshot_from_rustdoc_str`
  turn a `cargo +nightly rustdoc --output-format json` file into an
  `ApiSnapshot` (in-crate public items; unknown node shapes are skipped, never
  an error; built against rustdoc JSON format v61).
- `serde` feature: serde derives on all public types, snapshot file format v1
  (`api-drift/snapshot/v1` envelope with a sha256 content hash that is
  verified on parse), `render_snapshot_file`, `parse_snapshot_file`,
  `to_string_pretty`, `content_hash`.
- `tests/arniko_demo.rs`: an end-to-end demo of a synthetic
  `arniko 0.2.98 → 0.2.99` change through the whole pipeline.

[Unreleased]: https://github.com/nixpt/api-drift/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/nixpt/api-drift/releases/tag/v0.1.0
