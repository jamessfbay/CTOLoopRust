use super::{npm, revision, Finding};
use crate::{
    config::Repo,
    process::{git, origin_url},
};
use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Snapshot<'a> {
    base_branch: &'a str,
    base: &'a str,
    head: &'a str,
}

impl<'a> Snapshot<'a> {
    pub(crate) fn from_pr(info: &'a Value, number: i64) -> Result<Self> {
        ensure!(number > 0 && info["number"] == number, "PR number mismatch");
        let commit = |field: &str| {
            info[field]
                .as_str()
                .filter(|sha| {
                    matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| b.is_ascii_hexdigit())
                })
                .with_context(|| format!("missing or invalid PR {field}"))
        };
        Ok(Self {
            base_branch: info["baseRefName"]
                .as_str()
                .context("missing PR base branch")?,
            base: commit("baseRefOid")?,
            head: commit("headRefOid")?,
        })
    }

    pub(crate) fn inspect(&self, repo: &Repo, number: i64) -> Result<(String, Report)> {
        let url = origin_url(repo.cwd(), repo)?;
        let scratch = tempfile::tempdir()?;
        let path = scratch.path();
        git(path, &["init", "--bare", "--template="])?;
        let branch = format!("refs/heads/{}", self.base_branch);
        git(path, &["check-ref-format", &branch]).context("invalid PR base branch")?;
        let base_ref = "refs/ctoloop/base";
        let head_ref = "refs/ctoloop/head";
        repo.remote(
            path,
            &[
                "fetch",
                "--no-tags",
                "--no-recurse-submodules",
                &url,
                &format!("{branch}:{base_ref}"),
                &format!("refs/pull/{number}/head:{head_ref}"),
            ],
        )?;
        ensure!(
            revision(path, base_ref)? == self.base && revision(path, head_ref)? == self.head,
            "PR base or head changed during fetch; retry the review"
        );
        let merge_base = git(path, &["merge-base", self.base, self.head])
            .context("cannot establish a common ancestor for the PR")?;
        let report = compare(path, &merge_base, self.head)?;
        let diff = git(
            path,
            &[
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--find-renames",
                &merge_base,
                self.head,
                "--",
            ],
        )?;
        Ok((diff, report))
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct Report {
    pub merge_base: String,
    pub head_sha: String,
    pub lockfiles_checked: usize,
    pub findings: Vec<Finding>,
}

fn compare(checkout: &Path, merge_base: &str, head: &str) -> Result<Report> {
    let changes = git(
        checkout,
        &[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--name-status",
            "-z",
            "--find-renames",
            "--diff-filter=AMRT",
            merge_base,
            head,
            "--",
        ],
    )?;
    let mut report = Report {
        merge_base: merge_base.to_owned(),
        head_sha: head.to_owned(),
        lockfiles_checked: 0,
        findings: Vec::new(),
    };
    let mut changes = changes.split_terminator('\0');
    while let Some(status) = changes.next() {
        let first = changes.next().context("missing path in PR diff")?;
        let (old, path) = match status {
            "A" => (None, first),
            "M" | "T" => (Some(first), first),
            rename if rename.starts_with('R') => (
                Some(first),
                changes.next().context("missing renamed path in PR diff")?,
            ),
            _ => bail!("unexpected file status in PR diff"),
        };
        if !npm::is_lockfile(path) {
            continue;
        }
        let blob = regular_blob(checkout, head, path)?
            .with_context(|| format!("npm lockfile must be a tracked regular file at {path:?}"))?;
        let mut previous = None;
        if let Some(old) = old.filter(|old| npm::is_lockfile(old)) {
            previous = regular_blob(checkout, merge_base, old)?.map(|blob| (old, blob));
        }
        report.findings.extend(npm::added_findings(
            checkout,
            path,
            &blob,
            previous.as_ref().map(|(path, blob)| (*path, blob.as_str())),
        )?);
        report.lockfiles_checked += 1;
    }
    Ok(report)
}

fn regular_blob(checkout: &Path, revision: &str, path: &str) -> Result<Option<String>> {
    let tree = git(
        checkout,
        &["--literal-pathspecs", "ls-tree", "-z", revision, "--", path],
    )?;
    if tree.is_empty() {
        return Ok(None);
    }
    let (entry, actual_path) = tree
        .strip_suffix('\0')
        .and_then(|tree| tree.split_once('\t'))
        .context("invalid npm lockfile tree entry")?;
    ensure!(path == actual_path, "npm lockfile path mismatch");
    let fields: Vec<_> = entry.split_ascii_whitespace().collect();
    match fields.as_slice() {
        ["100644" | "100755", "blob", oid] => Ok(Some((*oid).to_owned())),
        _ => Ok(None),
    }
}
