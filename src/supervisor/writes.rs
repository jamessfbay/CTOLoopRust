//! One lease per checkout. Main acquires leases for direct write grants; native
//! project sessions acquire a lease before starting with a writable sandbox.
use super::Service;
use anyhow::{ensure, Result};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{File, OpenOptions, TryLockError},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

pub(super) struct Writes {
    state: PathBuf,
    held: BTreeMap<PathBuf, File>,
}

impl Writes {
    pub fn has_grants(&self) -> bool {
        !self.held.is_empty()
    }

    pub fn new(s: &Service) -> Self {
        Self {
            state: s.db.path.clone(),
            held: BTreeMap::new(),
        }
    }

    fn try_add(&mut self, requested: &BTreeSet<PathBuf>) -> Result<bool> {
        let mut batch = BTreeMap::new();
        for root in requested {
            if self.held.contains_key(root) {
                continue;
            }
            let key = crate::process::hash(root.as_os_str().as_encoded_bytes());
            let file = OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .truncate(false)
                .open(self.state.with_file_name(format!("checkout-{key}.lock")))?;
            match file.try_lock() {
                Ok(()) => {
                    batch.insert(root.clone(), file);
                }
                Err(TryLockError::WouldBlock) => return Ok(false),
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
        self.held.extend(batch);
        Ok(true)
    }

    pub fn acquire(
        &mut self,
        requested: &BTreeSet<PathBuf>,
        deadline: Instant,
        cancel: &dyn Fn() -> bool,
        mut waiting: impl FnMut(),
    ) -> Result<bool> {
        let mut logged = false;
        while !cancel() && Instant::now() < deadline {
            if self.try_add(requested)? {
                return Ok(true);
            }
            // A second request while holding a turn-scoped grant cannot
            // safely wait on another writer (A->B vs B->A).
            if !self.held.is_empty() {
                return Ok(false);
            }
            if !logged {
                eprintln!("Codex: waiting for checkout write lease: {requested:?}");
                waiting();
                logged = true;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(false)
    }

    // An escalated shell can address arbitrary checkouts. Only lock the
    // remaining roots until this particular command returns, not the turn.
    pub fn command(&self, s: &Service) -> Result<Self> {
        let mut extra = Self::new(s);
        let mut roots = BTreeSet::new();
        for r in &s.cfg.repositories {
            let root = r.cwd().canonicalize()?;
            if !self.held.contains_key(&root) {
                roots.insert(root);
            }
        }
        ensure!(
            extra.try_add(&roots)?,
            "checkout busy during command approval"
        );
        Ok(extra)
    }

    pub fn publication(s: &Service, request: &str) -> Result<Self> {
        let mut locks = Self::new(s);
        let mut roots = BTreeSet::new();
        let mut args = request.split_whitespace();
        let site = matches!(args.next(), Some("/deploy" | "/release"));
        let selector = args.next();
        for r in &s.cfg.repositories {
            if (site && r.repository == s.cfg.supervisor.publish.repository)
                || selector.is_some_and(|n| {
                    n == "all" || n == r.repository || r.repository.rsplit('/').next() == Some(n)
                })
            {
                roots.insert(r.cwd().canonicalize()?);
            }
        }
        ensure!(
            !roots.is_empty() && locks.try_add(&roots)?,
            "仓库正在写入或发布目标不可用，未发布，请稍后重新预览"
        );
        Ok(locks)
    }
}

// Never turn a network, read, glob, special-path or unknown permission
// request into an implicit grant. Only preauthorized checkout writes qualify.
pub(super) fn requested(profile: &Value, roots: &[PathBuf]) -> Option<BTreeSet<PathBuf>> {
    let fs = &profile["fileSystem"];
    if !profile["network"].is_null()
        || !fs.is_object()
        || profile
            .as_object()?
            .keys()
            .any(|k| !matches!(k.as_str(), "network" | "fileSystem"))
        || fs.as_object()?.keys().any(|k| {
            !matches!(
                k.as_str(),
                "read" | "write" | "entries" | "globScanMaxDepth"
            )
        })
        || !(fs["read"].is_null() || fs["read"].as_array()?.is_empty())
    {
        return None;
    }
    let mut result = BTreeSet::new();
    let mut add = |p: &Value| -> Option<()> {
        let path = Path::new(p.as_str()?);
        if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
            return None;
        }
        let root = roots.iter().find(|r| path.starts_with(r))?;
        let mut cursor = root.clone();
        if cursor.canonicalize().ok()? != cursor {
            return None;
        }
        for part in path.strip_prefix(root).ok()?.components() {
            if matches!(part.as_os_str().to_str()?, ".git" | ".codex" | ".agents") {
                return None;
            }
            cursor.push(part);
            match cursor.symlink_metadata() {
                Ok(m) if !m.is_symlink() => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                _ => return None,
            }
        }
        result.insert(root.clone());
        Some(())
    };
    if !fs["write"].is_null() {
        for path in fs["write"].as_array()? {
            add(path)?;
        }
    }
    if !fs["entries"].is_null() {
        for e in fs["entries"].as_array()? {
            if e["access"] != "write" || e["path"]["type"] != "path" {
                return None;
            }
            add(&e["path"]["path"])?;
        }
    }
    (!result.is_empty()).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn batch_conflicts_do_not_hold_partial_locks_or_deadlock() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let locks = || Writes {
            state: tmp.path().join("db"),
            held: BTreeMap::new(),
        };
        let mut first = locks();
        let mut second = locks();
        let a = PathBuf::from("a");
        let b = PathBuf::from("b");
        assert!(first.try_add(&[b.clone()].into())?);
        assert!(!second.try_add(&[a.clone(), b.clone()].into())?);
        assert!(second.held.is_empty());
        assert!(second.try_add(&[a.clone()].into())?);
        let end = Instant::now() + Duration::from_secs(1);
        assert!(!first.acquire(&[a].into(), end, &|| false, || panic!())?);
        drop(first);
        assert!(second.try_add(&[b].into())?);
        Ok(())
    }

    #[test]
    fn only_scoped_write_requests_qualify_for_automatic_leases() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        std::os::unix::fs::symlink("/", root.join("link"))?;
        let get = |p| requested(&p, std::slice::from_ref(&root));
        let p = json!({"fileSystem":{"entries":[{"access":"write","path":{"type":"path","path":root.join("src/file")}}]}});
        assert_eq!(get(p), Some([root.clone()].into()));
        for path in ["../escape", ".git/config", "link/etc", "/"] {
            assert!(get(json!({"fileSystem":{"write":[root.join(path)]}})).is_none());
        }
        assert!(get(json!({"fileSystem":{"write":[root]},"network":{"enabled":true}})).is_none());
        Ok(())
    }
}
