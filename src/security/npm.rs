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

pub(super) fn scan(
    checkout: &Path,
    lockfiles: &[(&str, &str)],
    findings: &mut Vec<Finding>,
) -> Result<Coverage> {
    let before = findings.len();
    for &(path, blob) in lockfiles {
        let content = git(checkout, &["cat-file", "blob", blob])?;
        let lock: Lockfile = serde_json::from_str(&content)
            .map_err(|_| anyhow::anyhow!("invalid tracked npm lockfile at {path:?}"))?;
        match lock.lockfile_version {
            1 => {
                let legacy: LegacyLockfile = serde_json::from_str(&content)
                    .map_err(|_| anyhow::anyhow!("invalid tracked npm lockfile at {path:?}"))?;
                check_legacy(path, "", &legacy.dependencies, findings);
            }
            2 | 3 => {
                for (entry, package) in lock
                    .packages
                    .with_context(|| format!("npm packages map missing at {path:?}"))?
                {
                    if !entry.is_empty() {
                        check_dependency(path, &entry, &package, findings);
                    }
                }
            }
            _ => bail!("unsupported npm lockfile version at {path:?}"),
        }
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

fn check_legacy(
    path: &str,
    parent: &str,
    packages: &BTreeMap<String, LegacyDependency>,
    findings: &mut Vec<Finding>,
) {
    for (name, package) in packages {
        let entry = format!("{parent}node_modules/{name}");
        check_dependency(path, &entry, &package.entry, findings);
        check_legacy(path, &format!("{entry}/"), &package.dependencies, findings);
    }
}

fn check_dependency(path: &str, name: &str, package: &Dependency, findings: &mut Vec<Finding>) {
    if package.link {
        return;
    }
    let Some(source) = package.resolved.as_deref().or(package.version.as_deref()) else {
        return;
    };
    let scheme = source
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase());
    let mut record = |rule| {
        let package = (name.len() <= 240
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"@/_-.".contains(&b)))
        .then(|| name.to_owned());
        findings.push(Finding {
            rule,
            location: path.to_owned(),
            package,
            version: None,
        });
    };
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
