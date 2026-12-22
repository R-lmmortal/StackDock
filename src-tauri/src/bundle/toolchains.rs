//! Toolchain hints written into a bundle and matched against local toolchains on import.

use super::*;

pub(super) fn make_toolchain_hint(
    id: Option<&str>,
    toolchains: &HashMap<String, Toolchain>,
) -> Option<BundleToolchainHint> {
    let tc = toolchains.get(id?)?;
    Some(BundleToolchainHint {
        kind: tc.kind.clone(),
        name: tc.name.clone(),
        version: tc.version.clone(),
    })
}

fn major_version(kind: &str, raw: &str) -> Option<u32> {
    let cleaned = raw.trim().trim_start_matches('v').trim_start_matches('V');
    if cleaned.is_empty() {
        return None;
    }
    let parts: Vec<&str> = cleaned
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let first = parts[0].parse::<u32>().ok()?;
    if kind == "jdk" && first == 1 {
        return parts.get(1).and_then(|p| p.parse::<u32>().ok());
    }
    Some(first)
}

/// `shop` from `Python 3.11.9 (Conda: shop)`.
fn conda_env(name: &str) -> Option<&str> {
    let (_, rest) = name.split_once("(Conda: ")?;
    rest.strip_suffix(')')
}

pub(super) fn match_local_toolchain<'a>(
    hint: &BundleToolchainHint,
    toolchains: &'a [Toolchain],
) -> Option<&'a Toolchain> {
    let same_kind: Vec<&Toolchain> = toolchains
        .iter()
        .filter(|tc| tc.kind.eq_ignore_ascii_case(&hint.kind))
        .collect();
    if same_kind.is_empty() {
        return None;
    }
    // A conda environment is identified by its name. Another one with the same Python version has
    // different packages.
    if let Some(wanted) = conda_env(&hint.name) {
        return same_kind
            .into_iter()
            .find(|tc| conda_env(&tc.name) == Some(wanted));
    }
    let want_ver = hint.version.trim();
    if !want_ver.is_empty() {
        if let Some(tc) = same_kind
            .iter()
            .find(|tc| tc.version.trim().eq_ignore_ascii_case(want_ver))
        {
            return Some(*tc);
        }
        if let Some(want_major) = major_version(&hint.kind, want_ver) {
            let mut by_major: Vec<&Toolchain> = same_kind
                .iter()
                .copied()
                .filter(|tc| major_version(&tc.kind, &tc.version) == Some(want_major))
                .collect();
            by_major.sort_by_key(|tc| !tc.is_default);
            if let Some(tc) = by_major.first() {
                return Some(*tc);
            }
        }
    }
    let want_name = hint.name.trim();
    if !want_name.is_empty() {
        if let Some(tc) = same_kind
            .iter()
            .find(|tc| tc.name.trim().eq_ignore_ascii_case(want_name))
        {
            return Some(*tc);
        }
    }
    None
}

pub(super) fn format_hint(hint: &BundleToolchainHint) -> String {
    let ver = hint.version.trim();
    if ver.is_empty() || hint.name.contains(ver) {
        hint.name.clone()
    } else {
        format!("{} ({ver})", hint.name)
    }
}
