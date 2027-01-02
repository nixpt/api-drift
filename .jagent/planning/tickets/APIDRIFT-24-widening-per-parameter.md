# APIDRIFT-24 — widening allowlist matched text, not parameters

| Field | Value |
|-------|--------|
| **Status** | in review |
| **Milestone** | M2 |
| **Size** | S |
| **Owner** | claude |
| **Created** | 2026-12-31 |
| **Updated** | 2026-12-31 |

## Problem

`is_widening` asked whether the old signature contained one fragment and the new one
another, anywhere. A widened parameter therefore hid any other change in the same
signature, and each of these came out `Compatible`:

- `f(x: &str)` → `f(x: impl Into<String>, y: u8)`: a new required argument
- `f(x: &str) -> u8` → `f(x: impl Into<String>) -> u16`: a new return type

Three listed pairs also break callers by themselves (checked with rustc):

| Pair | Call that stops compiling | Error |
|---|---|---|
| `Vec<T>` → `&[T]` | `f(v)` | E0308 mismatched types |
| `T` → `impl Into<T>` | `f(1)` for `u64`, `f("x".into())` for `String` | E0277, E0283 |
| `&T` → `impl AsRef<T>` | `f(&foo)` for a type without `AsRef<Self>` | E0277 |

## What changed

Both signatures are split into the text before the parameters, the parameters, and
the text after. Everything must be equal except parameter types, compared position by
position, and each differing type must be an allowlisted pair. A signature that does
not split (rustdoc JSON payloads) is not a widening, as before.

`&Vec<T>` → `&[T]` now matches any element type, not only a parameter spelled `T`.
`widening_callers_compile` is the proof CONTRIBUTING.md asks for when a rule loosens.

## Known limits

- A widened **trait** method still breaks implementors. The signature text does not say
  whether a method belongs to a trait.
- `&str` → `impl Into<String>` keeps its old rating though an argument that relied on
  deref coercion from another type (`&Box<str>`) stops compiling.
