//! Only GitHub-hosted files referenced by the verified owner assignment.
//! No ambient credentials on curl, no automatic redirects or archive extraction.
use super::*;
use crate::process::{hash, run_cancellable};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::Path,
};
use url::Url;

const LIMIT: u64 = 20 * 1024 * 1024;

pub(in crate::supervisor) fn links(goal: &str) -> Result<Vec<&str>> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"https://github\.com/user-attachments/files/[0-9]+/[A-Za-z0-9_.-]+").unwrap()
    });
    let mut links = Vec::new();
    for hit in LINK.find_iter(goal) {
        ensure!(
            goal[hit.end()..]
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace() || ")>]".contains(c)),
            "invalid GitHub attachment suffix"
        );
        let link = hit.as_str();
        extension(link)?;
        if !links.contains(&link) {
            links.push(link);
        }
    }
    ensure!(links.len() <= 5, "too many attachments (maximum 5)");
    Ok(links)
}

fn extension(link: &str) -> Result<String> {
    let ext = link
        .rsplit_once('.')
        .context("attachment missing extension")?
        .1
        .to_ascii_lowercase();
    ensure!(
        matches!(
            ext.as_str(),
            "xlsx"
                | "docx"
                | "pdf"
                | "csv"
                | "tsv"
                | "json"
                | "txt"
                | "md"
                | "png"
                | "jpg"
                | "jpeg"
                | "zip"
        ),
        "unsupported attachment type"
    );
    Ok(ext)
}

fn credential(cfg: &Config) -> Result<String> {
    let value = if let Ok(token) = env::var(TOKEN) {
        token
    } else {
        let mut cmd = Command::new(&cfg.repositories[0].github.gh_executable);
        cmd.args(["auth", "token", "--hostname", "github.com"])
            .env_remove("GH_DEBUG")
            .env_remove(crate::telegram::TOKEN_ENV);
        let output = run(&mut cmd, "", 10)?;
        ensure!(
            output.code == 0,
            "GitHub attachment authentication unavailable"
        );
        output.text.trim().to_owned()
    };
    ensure!(
        !value.is_empty()
            && value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c)),
        "invalid attachment credential"
    );
    Ok(value)
}

fn storage_url(raw: &str) -> Result<()> {
    let url = Url::parse(raw).context("invalid attachment redirect")?;
    ensure!(
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && matches!(
                url.host_str(),
                Some(
                    "objects.githubusercontent.com"
                        | "github-production-user-asset-6210df.s3.amazonaws.com"
                        | "user-attachments.githubusercontent.com"
                )
            )
            && !raw.contains(['"', '\\'])
            && !raw.chars().any(char::is_control),
        "untrusted attachment redirect"
    );
    Ok(())
}

fn validate(contents: &[u8], ext: &str, path: &Path) -> Result<()> {
    let valid = match ext {
        "xlsx" | "docx" => {
            ensure!(contents.starts_with(b"PK\x03\x04"), "invalid Office file");
            let listing = run(
                Command::new("/usr/bin/unzip")
                    .env_clear()
                    .arg("-Z1")
                    .arg(path),
                "",
                10,
            )?;
            let entry = if ext == "xlsx" {
                "xl/workbook.xml"
            } else {
                "word/document.xml"
            };
            listing.code == 0
                && listing.text.lines().any(|v| v == entry)
                && !listing.text.to_ascii_lowercase().contains("vbaproject.bin")
        }
        "zip" => contents.starts_with(b"PK\x03\x04"),
        "pdf" => contents.starts_with(b"%PDF-"),
        "png" => contents.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => contents.starts_with(b"\xff\xd8\xff"),
        "json" => serde_json::from_slice::<Value>(contents).is_ok(),
        _ => !contents.contains(&0),
    };
    ensure!(valid, "attachment format validation failed");
    Ok(())
}

pub(in crate::supervisor) fn fetch(
    s: &crate::service::Service,
    issue: i64,
    link: &str,
    timeout: u64,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<String> {
    ensure!(links(link)? == [link], "invalid attachment URL");
    let ext = extension(link)?;
    let root = s
        .config_path
        .parent()
        .context("missing runtime root")?
        .join("issue-uploads");
    match fs::DirBuilder::new().mode(0o700).create(&root) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    let meta = fs::symlink_metadata(&root)?;
    ensure!(
        meta.is_dir() && meta.permissions().mode() & 0o077 == 0,
        "unsafe issue upload directory"
    );
    let temp = tempfile::NamedTempFile::new_in(&root)?;
    // Use curl's HTTP authentication option only for the first request.
    // Both the credential and any signed redirect stay off the command line.
    let mut config = format!(
        "url = \"{link}\"\noauth2-bearer=\"{}\"\n",
        credential(&s.cfg)?
    );
    let start = std::time::Instant::now();
    for hop in 0..=1 {
        let mut cmd = Command::new("curl");
        cmd.env_clear()
            .env("PATH", env::var_os("PATH").unwrap_or_default())
            .args([
                "-q",
                "--silent",
                "--proto",
                "=https",
                "--connect-timeout",
                "5",
                "--max-filesize",
            ])
            .arg(LIMIT.to_string())
            .args([
                "--config",
                "-",
                "--write-out",
                "%{http_code} %{redirect_url}",
                "--output",
            ])
            .arg(temp.path());
        let out = run_cancellable(
            &mut cmd,
            &config,
            timeout.min(60).saturating_sub(start.elapsed().as_secs()),
            cancelled,
        )?;
        ensure!(
            out.code == 0,
            "attachment transfer failed (curl {})",
            out.code
        );
        let (status, redirect) = out
            .text
            .split_once(' ')
            .context("missing transfer status")?;
        if status == "200" {
            break;
        }
        ensure!(
            hop == 0 && matches!(status, "302" | "303" | "307" | "308"),
            "GitHub attachment unavailable"
        );
        storage_url(redirect)?;
        config = format!("url = \"{redirect}\"\n");
    }
    let size = temp.as_file().metadata()?.len();
    ensure!((1..=LIMIT).contains(&size), "empty or oversized attachment");
    let bytes = fs::read(temp.path())?;
    validate(&bytes, &ext, temp.path())?;
    let digest = hash(&bytes);
    let path = root.join(format!("{issue}-{digest}.{ext}"));
    temp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o400))?;
    match temp.persist_noclobber(&path) {
        Ok(_) => (),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
            let meta = fs::symlink_metadata(&path)?;
            ensure!(
                meta.is_file() && meta.len() == size && hash(fs::read(&path)?) == digest,
                "stored attachment changed"
            );
        }
        Err(e) => return Err(e.error.into()),
    }
    Ok(
        json!({"name":link.rsplit('/').next(),"path":path,"bytes":size,"sha256":digest})
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_authorized_hosts_and_data_extensions() -> Result<()> {
        let url = "https://github.com/user-attachments/files/123/foo.xlsx";
        let text = format!("[sheet]({url}) {url}");
        assert_eq!(links(&text)?, [url]);
        assert!(links("https://example.org/file.csv")?.is_empty());
        assert!(links(&format!("{url}/extra")).is_err());
        assert!(links(&format!("{url}.exe")).is_err());
        let mut storage = Url::parse("https://objects.githubusercontent.com/file?x=1")?;
        assert!(storage_url(storage.as_str()).is_ok());
        storage.set_username("user").unwrap();
        assert!(storage_url(storage.as_str()).is_err());
        storage.set_password(Some("fixture")).unwrap();
        assert!(storage_url(storage.as_str()).is_err());
        storage.set_username("").unwrap();
        assert!(storage_url(storage.as_str()).is_err());
        for bad in [
            "http://objects.githubusercontent.com/file",
            "https://objects.githubusercontent.com.example.org/file",
            "https://localhost/file",
        ] {
            assert!(storage_url(bad).is_err());
        }
        assert!(validate(b"<html>login</html>", "xlsx", Path::new("unused")).is_err());
        Ok(())
    }
}
