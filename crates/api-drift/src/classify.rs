//! Label each [`ApiDiff`] entry with a break kind + severity.
//!
//! Heuristics are string-based on purpose: real semantic analysis belongs in
//! the producer (rustdoc JSON types), not here. These labels drive the
//! mechanical [`suggest`](crate::suggest) layer and the human triage order.

use crate::diff::{ApiDiff, Changed};
use crate::snapshot::{Item, ItemKind, RE_EXPORT_ATTR, WIRE_ATTR};

/// How bad is this for a downstream consumer?
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Severity {
    /// Additive only (new item, new defaulted param): downstream still builds.
    Compatible,
    /// May break (signature widened, kind shuffled): builds, maybe misbehaves.
    Warning,
    /// Will break a build (removed item, removed param, kind changed).
    Breaking,
}

/// The shape of one break.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BreakKind {
    /// Path only in the new snapshot. Additive, compatible.
    Added,
    /// Path only in the old snapshot. Downstream refs fail to resolve.
    Removed,
    /// Same path, signature text moved. Could be rename, new/removed arg,
    /// return-type change — `suggest` refines it.
    SignatureChanged,
    /// Same path, `ItemKind` moved (struct -> enum, fn -> const…).
    KindChanged,
}

/// One diff entry with its label.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ClassifiedBreak {
    /// Canonical path of the affected item.
    pub path: String,
    /// What shape this break has.
    pub kind: BreakKind,
    /// What kind of item broke (mirrors the `Item`/`Changed` kinds, so
    /// `suggest` can require same-kind renames without re-diffing).
    pub item_kind: ItemKind,
    /// How bad it is for downstream.
    pub severity: Severity,
    /// Old signature (None for pure additions).
    pub old_sig: Option<String>,
    /// New signature (None for pure removals).
    pub new_sig: Option<String>,
    /// One-line human note, e.g. `removed fn arniko::Foo::bar`.
    pub note: String,
}

/// Label every entry of `diff`. Output sorted by path for stable goldens.
pub fn classify_diff(diff: &ApiDiff) -> Vec<ClassifiedBreak> {
    let mut out: Vec<ClassifiedBreak> = Vec::with_capacity(diff.len());
    for item in &diff.added {
        out.push(classify_added(item));
    }
    for item in &diff.removed {
        out.push(classify_removed(item));
    }
    for c in &diff.changed {
        out.push(classify_changed(c));
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn classify_added(item: &Item) -> ClassifiedBreak {
    // New enum variants / new public fields break exhaustive matches and
    // struct literals downstream: Warning, not Compatible — unless the enum
    // is `non_exhaustive` (downstream must already wildcard) or the item is
    // `deprecated` (signals don't-use, not don't-compile). Everything else
    // additive stays Compatible.
    //
    // A new wire value is a Warning whatever its kind and markers: data
    // written with it cannot be read by a reader that predates it.
    let severity = match item.kind {
        _ if item.has_attr(WIRE_ATTR) => Severity::Warning,
        ItemKind::Variant | ItemKind::Field => {
            if item.has_attr("non_exhaustive") || item.has_attr("deprecated") {
                Severity::Compatible
            } else {
                Severity::Warning
            }
        }
        _ => Severity::Compatible,
    };
    ClassifiedBreak {
        path: item.path.clone(),
        kind: BreakKind::Added,
        item_kind: item.kind,
        severity,
        old_sig: None,
        new_sig: Some(item.sig.clone()),
        note: if item.attrs.is_empty() {
            format!("added {:?} {}", item.kind, item.path)
        } else {
            format!(
                "added {:?} {} [{}]",
                item.kind,
                item.path,
                item.attrs.join(", ")
            )
        },
    }
}

fn classify_removed(item: &Item) -> ClassifiedBreak {
    // Deprecated removals were announced; still Breaking (refs fail to
    // resolve) but the note says so, so triage reads it first.
    let note = if item.has_attr("deprecated") {
        format!("removed deprecated {:?} {}", item.kind, item.path)
    } else {
        format!("removed {:?} {}", item.kind, item.path)
    };
    ClassifiedBreak {
        path: item.path.clone(),
        kind: BreakKind::Removed,
        item_kind: item.kind,
        severity: Severity::Breaking,
        old_sig: Some(item.sig.clone()),
        new_sig: None,
        note,
    }
}

fn classify_changed(c: &Changed) -> ClassifiedBreak {
    let marked = |attr: &str| c.old_attrs.iter().chain(&c.new_attrs).any(|a| a == attr);
    let re_export = marked(RE_EXPORT_ATTR);
    let (kind, severity) = if c.old_kind == c.new_kind {
        // Rust has no default args: any fn/method signature move is Breaking
        // unless it matches the widening allowlist (purely more permissive
        // input, e.g. `&str` -> `impl Into<String>`).
        let sev = if marked(WIRE_ATTR) {
            // Data already written carries the old value, so nothing else
            // about the item can soften this: the new reader misreads it.
            Severity::Breaking
        } else if re_export {
            // The path is a `pub use`: the defining crate owns the shape and
            // tracks it in its own ledger. Report as Warning, not a break.
            Severity::Warning
        } else {
            match c.old_kind {
                ItemKind::Function | ItemKind::Method => {
                    if is_widening(&c.old_sig, &c.new_sig) {
                        Severity::Compatible
                    } else {
                        Severity::Breaking
                    }
                }
                _ => Severity::Warning,
            }
        };
        (BreakKind::SignatureChanged, sev)
    } else {
        (BreakKind::KindChanged, Severity::Breaking)
    };
    ClassifiedBreak {
        path: c.path.clone(),
        kind,
        item_kind: c.new_kind,
        severity,
        old_sig: Some(c.old_sig.clone()),
        new_sig: Some(c.new_sig.clone()),
        note: if re_export {
            format!(
                "re-export-backed change {} (shape owned by the defining crate)",
                c.path
            )
        } else {
            format!("changed {}: `{}` -> `{}`", c.path, c.old_sig, c.new_sig)
        },
    }
}

/// Purely-more-permissive input widenings: old call sites keep compiling.
///
/// The two signatures must match exactly (whitespace aside) apart from
/// parameter types, position by position, and every type that differs must be
/// a [`is_wider_type`] pair. An added, removed or reordered parameter, a new
/// return type, or a signature this cannot split is not a widening.
/// Conservative on purpose: the ledger auto-applies what `suggest` marks auto,
/// so unknown shapes must fail closed.
fn is_widening(old_sig: &str, new_sig: &str) -> bool {
    let (Some(old), Some(new)) = (split_fn_sig(old_sig), split_fn_sig(new_sig)) else {
        return false;
    };
    if old.before != new.before || old.after != new.after || old.params.len() != new.params.len() {
        return false;
    }
    let mut widened = false;
    for (o, n) in old.params.iter().zip(&new.params) {
        if o == n {
            continue;
        }
        match (o.split_once(':'), n.split_once(':')) {
            (Some((o_name, o_ty)), Some((n_name, n_ty)))
                if o_name == n_name && is_wider_type(o_ty, n_ty) =>
            {
                widened = true;
            }
            _ => return false,
        }
    }
    widened
}

/// True when every argument accepted as `old` is accepted as `new`. Both are
/// whitespace-free.
///
/// Left out because they do break callers (`widening_callers_compile` and the
/// changelog have the cases): `T` -> `impl Into<T>` (`f(1)` and `f(x.into())`
/// stop inferring), `&T` -> `impl AsRef<T>` (`T: AsRef<T>` is not a blanket
/// impl) and `Vec<T>` -> `&[T]` (an owned argument is a type mismatch).
fn is_wider_type(old: &str, new: &str) -> bool {
    match (old, new) {
        ("&str", "implInto<String>" | "implAsRef<str>") | ("&String", "implAsRef<str>") => true,
        _ => {
            let elem = |ty: &str, open: &str, close: &str| {
                ty.strip_prefix(open)
                    .and_then(|t| t.strip_suffix(close))
                    .map(str::to_owned)
            };
            let vec_elem = elem(old, "&Vec<", ">");
            vec_elem.is_some() && vec_elem == elem(new, "&[", "]")
        }
    }
}

/// A `fn` signature cut around its parameter list, all whitespace removed.
struct FnSig {
    before: String,
    params: Vec<String>,
    after: String,
}

/// Split `… fn name<…>(params) …`. `None` when the text is not a Rust `fn`
/// signature (the rustdoc producer's JSON signatures, for one).
fn split_fn_sig(sig: &str) -> Option<FnSig> {
    // Start at the `fn` keyword: `pub(crate)` has parentheses of its own.
    let name_at = sig.find("fn ")? + "fn ".len();
    let strip = |s: &str| s.split_whitespace().collect::<String>();

    // `depth` counts every bracket kind; the `>` of `->` is not one.
    let mut depth = 0usize;
    let mut open = None;
    let mut param_at = 0;
    let mut params = Vec::new();
    let mut prev = ' ';
    for (i, ch) in sig.char_indices().skip_while(|(i, _)| *i < name_at) {
        match ch {
            '(' if depth == 0 && open.is_none() => {
                open = Some(i);
                param_at = i + 1;
                depth = 1;
            }
            '(' | '[' | '{' | '<' => depth += 1,
            '>' if prev == '-' => {}
            ')' | ']' | '}' | '>' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 && open.is_some() {
                    params.push(strip(&sig[param_at..i]));
                    params.retain(|p| !p.is_empty());
                    return Some(FnSig {
                        before: strip(&sig[..open?]),
                        params,
                        after: strip(&sig[i + 1..]),
                    });
                }
            }
            ',' if depth == 1 && open.is_some() => {
                params.push(strip(&sig[param_at..i]));
                param_at = i + 1;
            }
            _ => {}
        }
        prev = ch;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::Changed;
    use crate::snapshot::{ApiSnapshot, Item, ItemKind};

    fn snap(items: Vec<Item>) -> ApiSnapshot {
        ApiSnapshot::new("v", items)
    }

    #[test]
    fn added_is_compatible() {
        let d = crate::diff::diff_snapshots(
            &snap(vec![]),
            &snap(vec![Item::new("a::f", ItemKind::Function, "pub fn f()")]),
        );
        let out = classify_diff(&d);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, BreakKind::Added);
        assert_eq!(out[0].severity, Severity::Compatible);
    }

    #[test]
    fn removed_is_breaking() {
        let d = crate::diff::diff_snapshots(
            &snap(vec![Item::new("a::f", ItemKind::Function, "pub fn f()")]),
            &snap(vec![]),
        );
        let out = classify_diff(&d);
        assert_eq!(out[0].kind, BreakKind::Removed);
        assert_eq!(out[0].severity, Severity::Breaking);
    }

    #[test]
    fn sig_change_breaking_unless_widening() {
        // New required arg: Breaking (the reported bug — was Warning).
        let d = crate::diff::diff_snapshots(
            &snap(vec![Item::new(
                "a::f",
                ItemKind::Function,
                "pub fn f(x: u8)",
            )]),
            &snap(vec![Item::new(
                "a::f",
                ItemKind::Function,
                "pub fn f(x: u8, y: u8)",
            )]),
        );
        let out = classify_diff(&d);
        assert_eq!(out[0].kind, BreakKind::SignatureChanged);
        assert_eq!(out[0].severity, Severity::Breaking);

        let kind = classify_diff(&ApiDiff {
            added: vec![],
            removed: vec![],
            changed: vec![Changed {
                path: "a::T".to_owned(),
                old_kind: ItemKind::Struct,
                new_kind: ItemKind::Enum,
                old_sig: "pub struct T".to_owned(),
                new_sig: "pub enum T".to_owned(),
                old_attrs: vec![],
                new_attrs: vec![],
            }],
        });
        assert_eq!(kind[0].kind, BreakKind::KindChanged);
        assert_eq!(kind[0].severity, Severity::Breaking);
    }

    #[test]
    fn re_export_signature_change_is_warning() {
        let d = ApiDiff {
            added: vec![],
            removed: vec![],
            changed: vec![Changed {
                path: "a::Thing".to_owned(),
                old_kind: ItemKind::Struct,
                new_kind: ItemKind::Struct,
                old_sig: "{\"fields\":[]}".to_owned(),
                new_sig: "re-export of ext::Thing".to_owned(),
                old_attrs: vec![],
                new_attrs: vec![RE_EXPORT_ATTR.to_owned()],
            }],
        };
        let out = classify_diff(&d);
        assert_eq!(out[0].kind, BreakKind::SignatureChanged);
        assert_eq!(out[0].severity, Severity::Warning);
        assert!(out[0].note.contains("re-export-backed"));
    }

    #[test]
    fn widening_allowlist_stays_compatible() {
        let d = crate::diff::diff_snapshots(
            &snap(vec![Item::new(
                "arniko::Alert::new",
                ItemKind::Function,
                "pub fn new(message: &str) -> Self",
            )]),
            &snap(vec![Item::new(
                "arniko::Alert::new",
                ItemKind::Function,
                "pub fn new(message: impl Into<String>) -> Self",
            )]),
        );
        let out = classify_diff(&d);
        assert_eq!(out[0].kind, BreakKind::SignatureChanged);
        assert_eq!(out[0].severity, Severity::Compatible);
    }

    #[test]
    fn added_variant_and_field_are_warning() {
        let d = crate::diff::diff_snapshots(
            &snap(vec![]),
            &snap(vec![
                Item::new("e::E::V", ItemKind::Variant, "V"),
                Item::new("s::S::f", ItemKind::Field, "pub f: u8"),
                Item::new("m::f", ItemKind::Function, "pub fn f()"),
            ]),
        );
        let out = classify_diff(&d);
        let sev = |p: &str| out.iter().find(|b| b.path == p).unwrap().severity;
        // The bro-desktop case: new BackendEvent variants must warn, not pass
        // as Compatible.
        assert_eq!(sev("e::E::V"), Severity::Warning);
        assert_eq!(sev("s::S::f"), Severity::Warning);
        assert_eq!(sev("m::f"), Severity::Compatible);
    }

    /// Severity of `old` -> `new` as the signature of one function.
    fn fn_change(old: &str, new: &str) -> Severity {
        let one = |sig| snap(vec![Item::new("a::f", ItemKind::Function, sig)]);
        let out = classify_diff(&crate::diff::diff_snapshots(&one(old), &one(new)));
        assert_eq!(out.len(), 1, "{old} -> {new}");
        out[0].severity
    }

    #[test]
    fn widening_must_not_hide_another_change() {
        for (old, new) in [
            // The allowlist used to match fragments anywhere in the text, so
            // each of these came out Compatible.
            ("fn f(x: &str)", "fn f(x: impl Into<String>, y: u8)"),
            ("fn f(x: &str, y: u8)", "fn f(x: impl Into<String>)"),
            ("fn f(x: &str) -> u8", "fn f(x: impl Into<String>) -> u16"),
            ("fn f(x: &str, y: u8)", "fn f(x: impl AsRef<str>, y: u16)"),
            ("fn f(x: u8) -> &str", "fn f(x: impl Into<String>) -> &str"),
            ("fn f(x: &str, y: u8)", "fn f(y: u8, x: impl Into<String>)"),
            ("fn f(x: &str)", "unsafe fn f(x: impl Into<String>)"),
            // Pairs that were on the list and do break callers.
            ("fn f<T>(x: Vec<T>)", "fn f<T>(x: &[T])"),
            ("fn f<T>(x: T)", "fn f<T>(x: impl Into<T>)"),
            ("fn f<T>(x: &T)", "fn f<T>(x: impl AsRef<T>)"),
            // Different element type.
            ("fn f(x: &Vec<u8>)", "fn f(x: &[u16])"),
        ] {
            assert_eq!(fn_change(old, new), Severity::Breaking, "{old} -> {new}");
        }
    }

    #[test]
    fn widening_is_read_per_parameter() {
        for (old, new) in [
            ("fn f(x: &str)", "fn f(x: impl AsRef<str>)"),
            ("fn f(x: &String)", "fn f(x: impl AsRef<str>)"),
            ("fn f(x: &Vec<u8>) -> u8", "fn f(x: &[u8]) -> u8"),
            (
                "pub(crate) fn f<F: Fn(u8, u8) -> u8>(&self, g: F, x: &str, y: (u8, u8),) -> [u8; 2]",
                "pub(crate) fn f<F: Fn(u8, u8) -> u8>(&self, g: F, x: impl Into<String>, y: (u8, u8)) -> [u8; 2]",
            ),
        ] {
            assert_eq!(fn_change(old, new), Severity::Compatible, "{old} -> {new}");
        }
    }

    /// The accepted pairs, compiled: one argument list, both signatures.
    #[test]
    fn widening_callers_compile() {
        fn str_old(s: &str) -> usize {
            s.len()
        }
        fn str_into(s: impl Into<String>) -> usize {
            s.into().len()
        }
        fn str_as_ref(s: impl AsRef<str>) -> usize {
            s.as_ref().len()
        }
        #[allow(clippy::ptr_arg)]
        fn string_old(s: &String) -> usize {
            s.len()
        }
        #[allow(clippy::ptr_arg)]
        fn vec_old<T>(v: &Vec<T>) -> usize {
            v.len()
        }
        fn slice_new<T>(v: &[T]) -> usize {
            v.len()
        }
        let (owned, v) = (String::from("ab"), vec![1u8, 2]);
        assert_eq!([str_old("ab"), str_into("ab"), str_as_ref("ab")], [2, 2, 2]);
        assert_eq!(
            [str_old(&owned), str_into(&owned), str_as_ref(&owned)],
            [2, 2, 2]
        );
        assert_eq!([string_old(&owned), str_as_ref(&owned)], [2, 2]);
        assert_eq!([vec_old(&v), slice_new(&v)], [2, 2]);
    }

    #[test]
    fn wire_marker_makes_a_changed_value_breaking() {
        let change = |old_attrs: &[&str], new_attrs: &[&str]| {
            let one = |sig, attrs: &[&str]| {
                snap(vec![
                    Item::new("op::ADD", ItemKind::Row, sig).with_attrs(attrs)
                ])
            };
            let d = crate::diff::diff_snapshots(&one("0x10", old_attrs), &one("0x11", new_attrs));
            classify_diff(&d)[0].severity
        };
        // A plain row keeps its meaning (a re-price).
        assert_eq!(change(&[], &[]), Severity::Warning);
        assert_eq!(change(&[WIRE_ATTR], &[WIRE_ATTR]), Severity::Breaking);
        // Dropping or adding the marker in the same change hides nothing.
        assert_eq!(change(&[WIRE_ATTR], &[]), Severity::Breaking);
        assert_eq!(change(&[], &[WIRE_ATTR]), Severity::Breaking);
        // Nor does a marker that would otherwise soften it.
        assert_eq!(
            change(&[WIRE_ATTR, RE_EXPORT_ATTR], &[WIRE_ATTR, RE_EXPORT_ATTR]),
            Severity::Breaking
        );
    }

    #[test]
    fn output_sorted_by_path() {
        let d = crate::diff::diff_snapshots(
            &snap(vec![]),
            &snap(vec![
                Item::new("z::f", ItemKind::Function, "s"),
                Item::new("a::f", ItemKind::Function, "s"),
            ]),
        );
        let out = classify_diff(&d);
        assert_eq!(out[0].path, "a::f");
        assert_eq!(out[1].path, "z::f");
    }
}
