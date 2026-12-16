use super::{Coverage, Finding};
use crate::process::git;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lockfile {
    lockfile_version: u64,
    #[serde(default)]
    packages: Option<BTreeMap<String, Dependency>>,
}

#[derive(Deserialize)]
struct Dependency {
    version: Option<String>,
    resolved: Option<String>,
    integrity: Option<String>,
    #[serde(default)]
    link: bool,
}

// Version 1 nests dependency records. Versions 2 and 3 instead key them by
// installation path and use "dependencies" for version ranges.
#[derive(Deserialize)]
struct LegacyDependency {
    #[serde(flatten)]
    entry: Dependency,
    #[serde(default)]
    dependencies: BTreeMap<String, LegacyDependency>,
}

#[derive(Deserialize)]
struct LegacyLockfile {
    #[serde(default)]
    dependencies: BTreeMap<String, LegacyDependency>,
}

pub(super) fn is_lockfile(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.eq_ignore_ascii_case("package-lock.json")
        || name.eq_ignore_ascii_case("npm-shrinkwrap.json")
}

pub(super) fn scan(
    checkout: &Path,
    lockfiles: &[(&str, &str)],
    findings: &mut Vec<Finding>,
) -> Result<Coverage> {
    let before = findings.len();
    for &(path, blob) in lockfiles {
        findings.extend(
            scan_lockfile(checkout, path, blob)?
                .into_iter()
                .map(|(entry, rule)| finding(path, entry, rule)),
        );
    }
    Ok(Coverage {
        check: "Cloudflare supply-chain controls for npm lockfiles",
        status: if lockfiles.is_empty() {
            "no tracked npm lockfiles in scope"
        } else {
            "completed"
        },
        paths_checked: Some(lockfiles.len()),
        findings: findings.len() - before,
    })
}

type Match = (String, &'static str);

pub(super) fn added_findings(
    checkout: &Path,
    path: &str,
    blob: &str,
    baseline: Option<(&str, &str)>,
) -> Result<Vec<Finding>> {
    let mut previous = BTreeMap::new();
    if let Some((old_path, old_blob)) = baseline {
        for matched in scan_lockfile(checkout, old_path, old_blob)? {
            *previous.entry(matched).or_insert(0) += 1;
        }
    }
    let mut findings = Vec::new();
    for matched in scan_lockfile(checkout, path, blob)? {
        if let Some(count) = previous.get_mut(&matched).filter(|count| **count > 0) {
            *count -= 1;
        } else {
            let (entry, rule) = matched;
            findings.push(finding(path, entry, rule));
        }
    }
    Ok(findings)
}

fn scan_lockfile(checkout: &Path, path: &str, blob: &str) -> Result<Vec<Match>> {
    let content = git(checkout, &["cat-file", "blob", blob])?;
    let lock: Lockfile = serde_json::from_str(&content)
        .map_err(|_| anyhow::anyhow!("invalid tracked npm lockfile at {path:?}"))?;
    let mut matches = Vec::new();
    match lock.lockfile_version {
        1 => {
            let legacy: LegacyLockfile = serde_json::from_str(&content)
                .map_err(|_| anyhow::anyhow!("invalid tracked npm lockfile at {path:?}"))?;
            check_legacy("", &legacy.dependencies, &mut matches);
        }
        2 | 3 => {
            for (entry, package) in lock
                .packages
                .with_context(|| format!("npm packages map missing at {path:?}"))?
            {
                if !entry.is_empty() {
                    check_dependency(&entry, &package, &mut matches);
                }
            }
        }
        _ => bail!("unsupported npm lockfile version at {path:?}"),
    }
    Ok(matches)
}

fn finding(path: &str, entry: String, rule: &'static str) -> Finding {
    let safe_name = entry.len() <= 240
        && entry
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@/_-.".contains(&b));
    Finding {
        rule,
        location: path.to_owned(),
        package: safe_name.then_some(entry),
        version: None,
    }
}

fn check_legacy(
    parent: &str,
    packages: &BTreeMap<String, LegacyDependency>,
    matches: &mut Vec<Match>,
) {
    for (name, package) in packages {
        let entry = format!("{parent}node_modules/{name}");
        check_dependency(&entry, &package.entry, matches);
        check_legacy(&format!("{entry}/"), &package.dependencies, matches);
    }
}

fn check_dependency(name: &str, package: &Dependency, matches: &mut Vec<Match>) {
    if package.link {
        return;
    }
    let Some(source) = package.resolved.as_deref().or(package.version.as_deref()) else {
        return;
    };
    let scheme = source
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase());
    let mut record = |rule| matches.push((name.to_owned(), rule));
    match scheme.as_deref() {
        Some("http" | "https") => {
            if scheme.as_deref() == Some("http") {
                record("npm-dependency-uses-http");
            }
            if package
                .integrity
                .as_deref()
                .is_none_or(|value| value.trim().is_empty())
            {
                record("npm-dependency-missing-integrity");
            }
        }
        Some(scheme)
            if matches!(scheme, "git" | "github" | "gitlab" | "bitbucket")
                || scheme.starts_with("git+") =>
        {
            if !has_git_commit(source) {
                record("npm-git-dependency-not-pinned");
            }
        }
        _ => {}
    }
}

fn has_git_commit(source: &str) -> bool {
    source.rsplit_once('#').is_some_and(|(_, commit)| {
        matches!(commit.len(), 40 | 64) && commit.bytes().all(|b| b.is_ascii_hexdigit())
    })
}
