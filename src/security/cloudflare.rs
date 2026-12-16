use super::Profile;
use crate::{
    config::{Audit, Repo},
    db::{now, Db},
    process::{hash, run},
};
use anyhow::{ensure, Context, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
};

const ARTIFACTS: [&str; 7] = [
    "run-metadata.json",
    "architecture.md",
    "coverage-ledger.json",
    "findings.json",
    "REPORT.md",
    "FINDINGS-DETAIL.md",
    "NEEDS-VALIDATION.md",
];
const VALIDATORS: [(&str, &str); 2] = [
    ("validate-coverage-ledger.cjs", "coverage-ledger.json"),
    ("validate-findings.cjs", "findings.json"),
];
const PHASE: &str = "cloudflare-audit-import";

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum RunStatus {
    Complete,
    Incomplete,
}

impl RunStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Incomplete => "incomplete",
        }
    }
}

#[derive(Deserialize)]
struct Metadata {
    source_ref: String,
    target: PathBuf,
    profile: Profile,
    run_status: RunStatus,
    incomplete_reason: Option<String>,
    repository: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Verdict {
    Confirmed,
    NeedsValidation,
    Rejected,
}

#[derive(Deserialize)]
struct Finding {
    verdict: Verdict,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum CoverageStatus {
    Planned,
    NotApplicable,
    OutOfScope,
    InProgress,
    Covered,
    Candidate,
    Blocked,
    Deferred,
}

#[derive(Deserialize)]
struct CoverageUnit {
    status: CoverageStatus,
}

#[derive(Default, Serialize)]
struct VerdictCounts {
    confirmed: usize,
    needs_validation: usize,
    rejected: usize,
}

#[derive(Default, Serialize)]
struct CoverageCounts {
    planned: usize,
    not_applicable: usize,
    out_of_scope: usize,
    in_progress: usize,
    covered: usize,
    candidate: usize,
    blocked: usize,
    deferred: usize,
}

#[derive(Serialize)]
pub struct Summary {
    repository: String,
    source_ref: String,
    profile: Profile,
    run_status: RunStatus,
    artifact_schema_validated: bool,
    bundle_sha256: String,
    findings: VerdictCounts,
    coverage: CoverageCounts,
}

impl Summary {
    pub fn text(&self, run_id: i64) -> String {
        format!(
            "Cloudflare audit import {run_id} for {} at {}\nProfile {:?}. Source run {}. Artifact schema validated.\nReported findings {} confirmed, {} need validation, {} rejected.\nCoverage {} covered, {} candidate, {} blocked, {} deferred, {} out of scope, {} not applicable, {} planned, {} in progress.",
            self.repository, self.source_ref, self.profile, self.run_status.label(),
            self.findings.confirmed, self.findings.needs_validation, self.findings.rejected,
            self.coverage.covered, self.coverage.candidate, self.coverage.blocked,
            self.coverage.deferred, self.coverage.out_of_scope, self.coverage.not_applicable,
            self.coverage.planned, self.coverage.in_progress,
        )
    }

    pub fn record(&self, db: &Db, issue: Option<i64>) -> Result<i64> {
        ensure!(issue.is_none_or(|n| n > 0), "issue number must be positive");
        let issue = issue.unwrap_or_default();
        let mut connection = db.conn()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing = tx.query_row(
            "SELECT runs.id FROM runs JOIN workflow_evidence ON workflow_evidence.run_id=runs.id
             WHERE repository=? AND issue_number=? AND phase=?
               AND json_extract(data, '$.bundle_sha256')=? ORDER BY runs.id LIMIT 1",
            params![self.repository, issue, PHASE, self.bundle_sha256],
            |row| row.get(0),
        ).optional()?;
        if let Some(id) = existing {
            return Ok(id);
        }
        let id = Db::insert_run(&tx, &self.repository, issue, PHASE)?;
        tx.execute(
            "INSERT INTO workflow_evidence(run_id,item,phase,data) VALUES(?,'',?,?)",
            params![id, PHASE, serde_json::to_value(self)?],
        )?;
        let status = match self.run_status {
            RunStatus::Complete => "audit-imported",
            RunStatus::Incomplete => "audit-imported-incomplete",
        };
        tx.execute(
            "UPDATE runs SET status=?, detail=?, updated_at=? WHERE id=?",
            params![status, self.source_ref, now(), id],
        )?;
        tx.commit()?;
        Ok(id)
    }
}

fn read_file(directory: &Path, name: &str, limit: u64) -> Result<Vec<u8>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(directory.join(name))
        .with_context(|| format!("could not open {name} as a regular file"))?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.nlink() == 1,
        "{name} must be a single-link regular file"
    );
    ensure!(metadata.len() <= limit, "{name} exceeds its size limit");
    let mut contents = Vec::new();
    file.take(limit + 1).read_to_end(&mut contents)?;
    ensure!(
        contents.len() as u64 <= limit,
        "{name} exceeds its size limit"
    );
    std::str::from_utf8(&contents).map_err(|_| anyhow::anyhow!("{name} must be UTF-8"))?;
    Ok(contents)
}

fn read_json<T: DeserializeOwned>(directory: &Path, name: &str) -> Result<T> {
    serde_json::from_reader(fs::File::open(directory.join(name))?)
        .map_err(|_| anyhow::anyhow!("invalid {name}"))
}

pub fn inspect(
    repo: &Repo,
    config: &Audit,
    directory: &Path,
    reference: &str,
    profile: Option<Profile>,
) -> Result<Summary> {
    ensure!(
        fs::symlink_metadata(directory)?.is_dir(),
        "expected a Cloudflare audit directory"
    );
    let revision = super::revision(repo.cwd(), reference)?;
    let scratch = tempfile::tempdir()?;
    let mut file_hashes = BTreeMap::new();
    for name in ARTIFACTS {
        let limit = if name.ends_with(".json") {
            5 * 1024 * 1024
        } else {
            1_000_000
        };
        let bytes = read_file(directory, name, limit)?;
        file_hashes.insert(name, hash(&bytes));
        fs::write(scratch.path().join(name), bytes)?;
    }
    let metadata: Metadata = read_json(scratch.path(), "run-metadata.json")?;
    ensure!(
        metadata.source_ref == revision,
        "Cloudflare source_ref differs from the selected commit"
    );
    ensure!(
        metadata.target.is_absolute(),
        "Cloudflare metadata requires an absolute snapshot target"
    );
    ensure!(
        profile.is_none_or(|p| p == metadata.profile),
        "Cloudflare audit profile differs from the selected profile"
    );
    ensure!(
        metadata
            .repository
            .as_ref()
            .is_none_or(|r| r.eq_ignore_ascii_case(&repo.repository)),
        "Cloudflare audit repository differs from the configured repository"
    );
    if matches!(metadata.run_status, RunStatus::Incomplete) {
        ensure!(
            metadata
                .incomplete_reason
                .as_ref()
                .is_some_and(|r| !r.trim().is_empty()),
            "incomplete Cloudflare audit has no reason"
        );
    }

    let skill_root = match &config.skill_root {
        Some(path) => PathBuf::from(path),
        None => std::env::home_dir()
            .context("configure security_audit.skill_root")?
            .join(".codex/skills/security-audit"),
    };
    let validators = tempfile::tempdir()?;
    for name in ["report-schema.json", VALIDATORS[0].0, VALIDATORS[1].0] {
        let bytes = read_file(&skill_root, name, 5 * 1024 * 1024).with_context(|| {
            format!(
                "missing Cloudflare validator files in {}",
                skill_root.display()
            )
        })?;
        fs::write(validators.path().join(name), bytes)?;
    }
    for (validator, artifact) in VALIDATORS {
        let mut command = Command::new("node");
        command
            .env_clear()
            .current_dir(scratch.path())
            .arg(validators.path().join(validator))
            .arg(scratch.path().join(artifact));
        if let Some(path) = std::env::var_os("PATH") {
            command.env("PATH", path);
        }
        let result = run(&mut command, "", 60)
            .context("could not run the Cloudflare validator with Node.js")?;
        ensure!(
            result.code == 0,
            "Cloudflare validation failed for {artifact} (exit {})",
            result.code
        );
    }

    let mut findings = VerdictCounts::default();
    for finding in read_json::<Vec<Finding>>(scratch.path(), "findings.json")? {
        match finding.verdict {
            Verdict::Confirmed => findings.confirmed += 1,
            Verdict::NeedsValidation => findings.needs_validation += 1,
            Verdict::Rejected => findings.rejected += 1,
        }
    }
    let mut coverage = CoverageCounts::default();
    for unit in read_json::<Vec<CoverageUnit>>(scratch.path(), "coverage-ledger.json")? {
        match unit.status {
            CoverageStatus::Planned => coverage.planned += 1,
            CoverageStatus::NotApplicable => coverage.not_applicable += 1,
            CoverageStatus::OutOfScope => coverage.out_of_scope += 1,
            CoverageStatus::InProgress => coverage.in_progress += 1,
            CoverageStatus::Covered => coverage.covered += 1,
            CoverageStatus::Candidate => coverage.candidate += 1,
            CoverageStatus::Blocked => coverage.blocked += 1,
            CoverageStatus::Deferred => coverage.deferred += 1,
        }
    }
    Ok(Summary {
        repository: repo.repository.clone(),
        source_ref: revision,
        profile: metadata.profile,
        run_status: metadata.run_status,
        artifact_schema_validated: true,
        bundle_sha256: hash(serde_json::to_vec(&file_hashes)?),
        findings,
        coverage,
    })
}
