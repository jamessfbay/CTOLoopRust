use crate::{
    config::{relative, Audit},
    process::{git, run},
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const PRIVATE_KEY_MARKER: &str = "^-----BEGIN ([A-Z0-9]+ )*PRIVATE KEY-----[[:space:]]*$";

pub mod cloudflare;
mod npm;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Quick,
    #[default]
    Standard,
    Deep,
}

#[derive(Debug, Serialize)]
pub struct Finding {
    pub rule: &'static str,
    pub location: String,
    pub package: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub revision: String,
    pub profile: Profile,
    pub paths_checked: usize,
    pub dependencies: &'static str,
    pub database: Option<String>,
    pub packages_checked: Option<usize>,
    pub advisory_warnings: Vec<Finding>,
    pub findings: Vec<Finding>,
    pub scopes: Vec<String>,
    pub coverage: Vec<Coverage>,
    pub artifacts: Option<PathBuf>,
}

#[derive(Debug, Serialize)]
pub struct Coverage {
    check: &'static str,
    status: &'static str,
    paths_checked: Option<usize>,
    findings: usize,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.findings.is_empty()
    }

    pub fn summary(&self) -> String {
        format!(
            "Local security checks completed for `{}`. Profile `{:?}`, {} paths checked and {} findings. Dependency check {}. See the local audit artifacts for details.",
            self.revision, self.profile, self.paths_checked, self.findings.len(), self.dependencies
        )
    }

    /// Keep detailed audit artifacts on the operator's host.
    pub fn persist(&mut self, root: &Path, repository: &str) -> Result<()> {
        fs::create_dir_all(root)?;
        let staging = tempfile::Builder::new().prefix("audit-").tempdir_in(root)?;
        let path = staging.path();
        fs::write(
            path.join("coverage-ledger.json"),
            serde_json::to_vec_pretty(&json!({
                "revision": self.revision, "profile": self.profile, "scopes": self.scopes,
                "paths_in_scope": self.paths_checked, "checks": self.coverage,
            }))?,
        )?;
        fs::write(
            path.join("findings.json"),
            serde_json::to_vec_pretty(&json!({
                "revision": self.revision, "findings": self.findings,
                "advisory_warnings": self.advisory_warnings,
            }))?,
        )?;
        fs::write(path.join("REPORT.md"), self.text())?;
        fs::write(
            path.join("run-metadata.json"),
            serde_json::to_vec_pretty(&json!({
                "schema_version": 1, "repository": repository, "revision": self.revision,
                "profile": self.profile, "execution_policy": "static-only", "completed_at": crate::db::now(),
            }))?,
        )?;
        self.artifacts = Some(staging.keep());
        Ok(())
    }

    pub fn text(&self) -> String {
        let mut text = format!(
            "Security checks for {}\n{} tracked paths checked. Dependency check {}.\n",
            self.revision, self.paths_checked, self.dependencies,
        );
        if let Some(count) = self.packages_checked {
            text.push_str(&format!(
                "{count} packages checked, {} advisory warnings.\n",
                self.advisory_warnings.len()
            ));
        }
        if let Some(database) = &self.database {
            text.push_str(&format!("RustSec snapshot {database}\n"));
        }
        for check in &self.coverage {
            text.push_str(&format!(
                "- Coverage {} · {} · {} findings\n",
                check.check, check.status, check.findings
            ));
        }
        if let Some(path) = &self.artifacts {
            text.push_str(&format!("Audit artifacts at {path:?}\n"));
        }
        if self.passed() {
            text.push_str("No findings in the selected checks.\n");
        }
        for finding in &self.findings {
            text.push_str(&format!(
                "- {} at {:?}{}\n",
                finding.rule,
                finding.location,
                finding
                    .package
                    .as_ref()
                    .map(|p| format!(
                        " ({:?} {:?})",
                        p,
                        finding.version.as_deref().unwrap_or_default(),
                    ))
                    .unwrap_or_default()
            ));
        }
        for warning in &self.advisory_warnings {
            text.push_str(&format!(
                "- Advisory warning {} at {:?} ({:?} {:?})\n",
                warning.rule, warning.location, warning.package, warning.version
            ));
        }
        text
    }
}

#[derive(Deserialize)]
struct RustSec {
    lockfile: Lockfile,
    settings: Settings,
    vulnerabilities: Vulnerabilities,
    warnings: std::collections::BTreeMap<String, Vec<AdvisoryWarning>>,
}

#[derive(Deserialize)]
struct Lockfile {
    #[serde(rename = "dependency-count")]
    dependency_count: usize,
}

#[derive(Deserialize)]
struct Settings {
    ignore: Vec<String>,
    target_arch: Vec<String>,
    target_os: Vec<String>,
    severity: Option<String>,
}

#[derive(Deserialize)]
struct Vulnerabilities {
    count: usize,
    found: bool,
    list: Vec<AdvisoryMatch>,
}

#[derive(Deserialize)]
struct AdvisoryMatch {
    advisory: Advisory,
    package: Package,
}
#[derive(Deserialize)]
struct AdvisoryWarning {
    advisory: Option<Advisory>,
    package: Package,
}

#[derive(Deserialize)]
struct Advisory {
    id: String,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    version: String,
}

fn dependencies(config: &Audit, lock: &str, report: &mut Report) -> Result<()> {
    let database = if let Some(db) = &config.advisory_db {
        db.clone()
    } else {
        std::env::home_dir()
            .context("home directory unavailable")?
            .join(".cargo/advisory-db")
    };
    let revision = git(&database, &["log", "-1", "--format=%H %cI"])
        .context("RustSec database unavailable. Configure security_audit.advisory_db")?;
    // The tool receives lockfile bytes through stdin. Its working directory
    // contains no repository-controlled cargo configuration or scripts.
    let scratch = tempfile::tempdir()?;
    let mut command = Command::new("cargo-audit");
    command
        .current_dir(scratch.path())
        .args(["audit", "--no-fetch", "--json", "--file", "-", "--db"])
        .arg(&database);
    let output =
        run(&mut command, lock, 120).context("cargo-audit is required for Cargo.lock checks")?;
    let audit: RustSec = serde_json::from_str(&output.text)
        .context("cargo-audit did not return a complete JSON report. Check the tool and refresh the advisory database")?;
    ensure!(
        audit.settings.ignore.is_empty()
            && audit.settings.target_arch.is_empty()
            && audit.settings.target_os.is_empty()
            && audit.settings.severity.is_none(),
        "cargo-audit settings exclude part of the dependency check"
    );
    let vulnerabilities = audit.vulnerabilities;
    ensure!(
        vulnerabilities.count == vulnerabilities.list.len()
            && vulnerabilities.found == (vulnerabilities.count > 0)
            && output.code == i32::from(vulnerabilities.found),
        "cargo-audit exited with an inconsistent result"
    );
    // Check advisory coordinates against the pinned input independently of the scanner output.
    let lock: toml::Table =
        toml::from_str(lock).map_err(|_| anyhow::anyhow!("invalid Cargo.lock"))?;
    let packages: std::collections::HashSet<_> = lock
        .get("package")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p.get("name")?.as_str()?, p.get("version")?.as_str()?)))
        .collect();
    let reported = vulnerabilities
        .list
        .iter()
        .map(|m| &m.package)
        .chain(audit.warnings.values().flatten().map(|m| &m.package));
    ensure!(
        reported
            .into_iter()
            .all(|p| packages.contains(&(p.name.as_str(), p.version.as_str()))),
        "cargo-audit reported a package absent from Cargo.lock"
    );
    report.dependencies = "completed";
    report.database = Some(revision);
    report.packages_checked = Some(audit.lockfile.dependency_count);
    for (kind, warnings) in audit.warnings {
        let rule = match kind.as_str() {
            "unmaintained" => "rustsec-unmaintained",
            "unsound" => "rustsec-unsound",
            "yanked" => "rustsec-yanked",
            _ => "rustsec-notice",
        };
        for warning in warnings {
            let finding = Finding {
                rule,
                location: warning.advisory.map_or_else(String::new, |a| a.id),
                package: Some(warning.package.name),
                version: Some(warning.package.version),
            };
            if matches!(report.profile, Profile::Deep) {
                report.findings.push(finding);
            } else {
                report.advisory_warnings.push(finding);
            }
        }
    }
    for finding in vulnerabilities.list {
        ensure!(
            finding.advisory.id.starts_with("RUSTSEC-")
                && finding
                    .advisory
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-'),
            "invalid RustSec advisory ID"
        );
        report.findings.push(Finding {
            rule: "rustsec-advisory",
            location: finding.advisory.id,
            package: Some(finding.package.name),
            version: Some(finding.package.version),
        });
    }
    Ok(())
}

pub(crate) fn revision(checkout: &Path, reference: &str) -> Result<String> {
    git(
        checkout,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{reference}^{{commit}}"),
        ],
    )
}

pub fn scan(
    checkout: &Path,
    reference: &str,
    config: &Audit,
    profile: Profile,
    scopes: &[String],
) -> Result<Report> {
    let scopes: Vec<_> = scopes
        .iter()
        .map(|s| s.trim_end_matches('/').to_owned())
        .collect();
    ensure!(
        scopes.iter().all(|s| relative(s)),
        "scope must be a literal repository-relative path"
    );
    let revision = revision(checkout, reference)?;
    let tree = git(checkout, &["ls-tree", "-r", "-z", &revision])?;
    let mut report = Report {
        revision,
        profile,
        paths_checked: 0,
        dependencies: "no tracked root Cargo.lock",
        database: None,
        packages_checked: None,
        advisory_warnings: Vec::new(),
        findings: Vec::new(),
        scopes: scopes.clone(),
        coverage: Vec::new(),
        artifacts: None,
    };
    let mut matched = vec![false; scopes.len()];
    let mut lock_blob = None;
    let mut root_manifest = false;
    let mut tracked_blobs = BTreeMap::new();
    let mut npm_lockfiles = Vec::new();
    let mut configs_checked = 0;
    let mut config_findings = 0;
    for entry in tree.split_terminator('\0') {
        let (metadata, path) = entry.split_once('\t').context("invalid Git tree entry")?;
        let included = scopes.is_empty()
            || scopes.iter().enumerate().fold(false, |found, (i, scope)| {
                let hit = path == scope
                    || path
                        .strip_prefix(scope)
                        .is_some_and(|tail| tail.starts_with('/'));
                matched[i] |= hit;
                found || hit
            });
        if !included {
            continue;
        }
        report.paths_checked += 1;
        root_manifest |= path == "Cargo.toml";
        let mut fields = metadata.split_ascii_whitespace();
        let mode = fields.next().context("missing Git tree mode")?;
        let kind = fields.next().context("missing Git object type")?;
        let object = fields.next().context("missing Git object ID")?;
        if kind == "blob" && matches!(mode, "100644" | "100755") {
            tracked_blobs.insert(path, object);
        }
        let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
        if config.cloudflare_supply_chain
            && matches!(name.as_str(), "package-lock.json" | "npm-shrinkwrap.json")
        {
            ensure!(
                tracked_blobs.contains_key(path),
                "npm lockfile must be a tracked regular file at {path:?}"
            );
            npm_lockfiles.push((path, object));
        }
        let credential = matches!(name.as_str(), ".env" | "id_rsa" | "id_ed25519")
            || matches!(path, ".cargo/credentials.toml" | ".cargo/credentials")
            || path.ends_with("/.cargo/credentials.toml")
            || path.ends_with("/.cargo/credentials")
            || (name.starts_with(".env.")
                && !matches!(
                    name.as_str(),
                    ".env.example" | ".env.sample" | ".env.template"
                ))
            || name.ends_with(".key")
            || name.ends_with(".p12")
            || name.ends_with(".pfx");
        if credential {
            report.findings.push(Finding {
                rule: "tracked-credential-path",
                location: path.to_owned(),
                package: None,
                version: None,
            });
        }
        // A root lockfile must be a regular Git blob. A symlink or gitlink
        // cannot stand in for the lockfile used by this check.
        if path == "Cargo.lock" {
            ensure!(
                tracked_blobs.contains_key(path),
                "Cargo.lock must be a tracked regular file"
            );
            lock_blob = Some(object);
        }
        if !matches!(profile, Profile::Quick)
            && matches!(path, ".cargo/config" | ".cargo/config.toml")
            && tracked_blobs.contains_key(path)
        {
            let input = git(checkout, &["cat-file", "blob", object])?;
            let settings: toml::Table = toml::from_str(&input)
                .map_err(|_| anyhow::anyhow!("invalid tracked Cargo configuration at {path:?}"))?;
            configs_checked += 1;
            if settings
                .get("http")
                .and_then(|v| v.get("debug"))
                .and_then(toml::Value::as_bool)
                == Some(true)
            {
                config_findings += 1;
                report.findings.push(Finding {
                    rule: "cargo-http-debug-enabled",
                    location: path.to_owned(),
                    package: None,
                    version: None,
                });
            }
        }
    }
    ensure!(
        matched.into_iter().all(|found| found),
        "scope does not match a tracked path"
    );
    // Collect only paths. The command never emits any matching line.
    let mut grep = Command::new("git");
    grep.current_dir(checkout)
        .arg("--literal-pathspecs")
        .args([
            "grep",
            "--no-textconv",
            "-I",
            "-l",
            "-z",
            "-E",
            "-e",
            PRIVATE_KEY_MARKER,
            &report.revision,
            "--",
        ])
        .args(&scopes);
    let matches = run(&mut grep, "", 120)?;
    ensure!(
        matches.code == 0 || (matches.code == 1 && matches.text.is_empty()),
        "Git content check failed"
    );
    let marker = regex::Regex::new(PRIVATE_KEY_MARKER)?;
    let before_markers = report.findings.len();
    for path in matches.text.split_terminator('\0') {
        let (_, path) = path.split_once(':').context("invalid Git content match")?;
        let blob = tracked_blobs
            .get(path)
            .context("private key marker outside the tracked file inventory")?;
        let content = git(checkout, &["cat-file", "blob", blob])?;
        ensure!(
            content.lines().any(|line| marker.is_match(line)),
            "private key marker could not be confirmed in the selected commit"
        );
        report.findings.push(Finding {
            rule: "private-key-marker",
            location: path.to_owned(),
            package: None,
            version: None,
        });
    }
    let before_dependencies = report.findings.len();
    if matches!(profile, Profile::Quick) {
        report.dependencies = "skipped by quick profile";
    } else if let Some(blob) = lock_blob {
        let lock = git(checkout, &["cat-file", "blob", blob])?;
        dependencies(config, &lock, &mut report)?;
    } else if scopes.is_empty() && root_manifest {
        report.dependencies = "missing required Cargo.lock";
        report.findings.push(Finding {
            rule: "missing-lockfile",
            location: "Cargo.lock".into(),
            package: None,
            version: None,
        });
    } else if !scopes.is_empty() {
        report.dependencies = "no root Cargo.lock in selected scope";
    }
    report.coverage = vec![
        Coverage {
            check: "credential paths",
            status: "completed",
            paths_checked: Some(report.paths_checked),
            findings: before_markers - config_findings,
        },
        Coverage {
            check: "private key markers in tracked text",
            status: "completed",
            paths_checked: None,
            findings: before_dependencies - before_markers,
        },
        Coverage {
            check: "Cargo HTTP logging configuration",
            status: if matches!(profile, Profile::Quick) {
                "skipped by quick profile"
            } else {
                "completed"
            },
            paths_checked: Some(configs_checked),
            findings: config_findings,
        },
        Coverage {
            check: "root Cargo dependency advisories",
            status: report.dependencies,
            paths_checked: lock_blob.map(|_| 1),
            findings: report.findings.len() - before_dependencies,
        },
    ];
    if config.cloudflare_supply_chain {
        report
            .coverage
            .push(npm::scan(checkout, &npm_lockfiles, &mut report.findings)?);
    }
    Ok(report)
}
