use crate::{
    config::{Automation, Repo},
    github::{list, string},
    process::{clean, run},
};
use anyhow::{ensure, Context, Result};
use regex::Regex;
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use url::Url;

pub fn allowed(u: &Url, redirect: bool) -> bool {
    if u.scheme() != "https"
        || u.port().is_some()
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return false;
    }
    match u.host_str().unwrap_or_default() {
        "github.com" => u.path().starts_with("/user-attachments/assets/"),
        "user-images.githubusercontent.com"
        | "private-user-images.githubusercontent.com"
        | "objects.githubusercontent.com" => true,
        host => {
            redirect
                && host
                    .strip_prefix("github-production-user-asset-")
                    .and_then(|x| x.strip_suffix(".s3.amazonaws.com"))
                    .is_some_and(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_hexdigit()))
        }
    }
}
pub fn urls(issue: &Value) -> Result<Vec<Url>> {
    let pattern = Regex::new(
        r#"(?i)(?:!\[[^\]]*\]\(\s*<?|<img\b[^>]*?\bsrc\s*=\s*['"]?)(https://[^\s'"<>)]+)"#,
    )?;
    let mut out = vec![];
    for part in std::iter::once(issue).chain(list(&issue["comments"])) {
        for m in pattern.captures_iter(string(&part["body"])) {
            if let Ok(u) = Url::parse(&m[1].replace("&amp;", "&")) {
                if allowed(&u, false) && !out.contains(&u) {
                    out.push(u)
                }
            }
        }
    }
    Ok(out)
}
pub fn extension(d: &[u8]) -> Option<&'static str> {
    if d.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if d.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a") {
        Some("gif")
    } else if d.starts_with(b"RIFF") && d.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else {
        None
    }
}
pub fn download(r: &Repo, a: &Automation, issue: &Value, dir: &Path) -> Result<Vec<PathBuf>> {
    let urls = urls(issue)?;
    ensure!(
        urls.len() as u64 <= a.max_issue_images,
        "too many issue images"
    );
    let mut out = vec![];
    for (i, mut u) in urls.into_iter().enumerate() {
        let dest = dir.join(format!("attachment-{i}"));
        for hop in 0..=5 {
            ensure!(allowed(&u, hop != 0), "disallowed attachment destination");
            let mut c = clean("curl", dir, r);
            c.args([
                "-q",
                "--silent",
                "--proto",
                "=https",
                "--max-time",
                "60",
                "--max-filesize",
                &a.max_issue_image_bytes.to_string(),
                "--output",
            ])
            .arg(&dest)
            .args([
                "--write-out",
                "%{http_code}\n%{redirect_url}",
                "--url",
                u.as_str(),
            ]);
            let mut input = String::new();
            if hop == 0 && u.host_str() == Some("github.com") {
                c.args(["--header", "@-"]);
                input = format!("Authorization: Bearer {}\n", r.token()?);
            }
            let res = run(&mut c, &input, 65)?;
            ensure!(res.code == 0, "attachment transfer failed");
            let (code, location) = res
                .text
                .split_once('\n')
                .context("invalid attachment response")?;
            if code == "200" {
                break;
            }
            ensure!(code.starts_with('3') && hop < 5, "attachment unavailable");
            u = Url::parse(location)?;
        }
        ensure!(
            dest.metadata()?.len() <= a.max_issue_image_bytes,
            "oversized attachment"
        );
        let data = fs::read(&dest)?;
        let ext = extension(&data).context("unsupported image")?;
        let file = dest.with_extension(ext);
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o600))?;
        fs::rename(dest, &file)?;
        out.push(file);
    }
    Ok(out)
}
