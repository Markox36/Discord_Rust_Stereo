use serde::Deserialize;
use std::path::Path;

const APP_NAME: &str = "DiscordStereoHub";
const APP_VERSION: &str = "1.2";

fn parse_lfs_pointer(data: &[u8]) -> Option<(String, u64)> {
    let text = std::str::from_utf8(data).ok()?;
    if !text.trim_start().starts_with("version https://git-lfs.github.com/spec/v1") {
        return None;
    }
    let mut oid: Option<String> = None;
    let mut size: Option<u64> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("oid sha256:") {
            oid = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("size ") {
            size = rest.trim().parse::<u64>().ok();
        }
    }
    Some((oid?, size?))
}

#[derive(Deserialize)]
struct LfsBatchResponse {
    objects: Vec<LfsBatchObject>,
}

#[derive(Deserialize)]
struct LfsBatchObject {
    actions: Option<LfsBatchActions>,
    error: Option<LfsBatchError>,
}

#[derive(Deserialize)]
struct LfsBatchActions {
    download: Option<LfsBatchDownload>,
}

#[derive(Deserialize)]
struct LfsBatchDownload {
    href: String,
    #[serde(default)]
    header: std::collections::HashMap<String, String>,
}

#[derive(Deserialize)]
struct LfsBatchError {
    code: u32,
    message: String,
}

fn download_lfs_object(
    github_repo_base: &str,
    oid: &str,
    size: u64,
    log: &crate::logger::Logger,
) -> Result<Vec<u8>, String> {
    let lfs_url = format!("{}.git/info/lfs/objects/batch", github_repo_base);
    let body = serde_json::json!({
        "operation": "download",
        "transfers": ["basic"],
        "objects": [{"oid": oid, "size": size}]
    })
    .to_string();

    let client = build_client(30)?;
    let req = add_auth(
        client
            .post(&lfs_url)
            .header("Content-Type", "application/vnd.git-lfs+json")
            .header("Accept", "application/vnd.git-lfs+json")
            .body(body),
    );
    let resp = req
        .send()
        .map_err(|e| format!("LFS batch request: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("LFS batch HTTP {}", resp.status().as_u16()));
    }
    let batch: LfsBatchResponse = resp
        .json()
        .map_err(|e| format!("LFS batch JSON: {}", e))?;

    let obj = batch
        .objects
        .into_iter()
        .next()
        .ok_or_else(|| "LFS batch: empty objects list".to_string())?;

    if let Some(err) = obj.error {
        return Err(format!(
            "LFS object error {}: {}",
            err.code, err.message
        ));
    }

    let dl = obj
        .actions
        .and_then(|a| a.download)
        .ok_or_else(|| "LFS batch: no download action".to_string())?;

    log.info(&format!("LFS object download ({} bytes)...", size));
    let client2 = build_client(600)?;
    let mut req2 = client2.get(&dl.href);
    for (k, v) in &dl.header {
        req2 = req2.header(k.as_str(), v.as_str());
    }
    let resp2 = req2
        .send()
        .map_err(|e| format!("LFS download error: {}", e))?;
    if !resp2.status().is_success() {
        return Err(format!("LFS download HTTP {}", resp2.status().as_u16()));
    }
    resp2
        .bytes()
        .map(|b| b.to_vec())
        .map_err(|e| e.to_string())
}

fn extract_github_repo_base(api_url: &str) -> Option<String> {
    let path = api_url.strip_prefix("https://api.github.com/repos/")?;
    let mut parts = path.splitn(3, '/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    Some(format!("https://github.com/{}/{}", owner, repo))
}

fn auth_token() -> String {
    std::env::var("DISCORD_STEREO_GITHUB_TOKEN")
        .or_else(|_| std::env::var("GITHUB_TOKEN"))
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn build_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .user_agent(format!("{}/{}", APP_NAME, APP_VERSION))
        .build()
        .map_err(|e| e.to_string())
}

fn add_auth(
    req: reqwest::blocking::RequestBuilder,
) -> reqwest::blocking::RequestBuilder {
    let tok = auth_token();
    if tok.is_empty() {
        return req;
    }
    if tok.starts_with("github_pat_") {
        req.header("Authorization", format!("Bearer {}", tok))
    } else {
        req.header("Authorization", format!("token {}", tok))
    }
}

pub fn download_bytes(url: &str, timeout_secs: u64) -> Result<Vec<u8>, String> {
    let client = build_client(timeout_secs)?;
    let req = add_auth(
        client
            .get(url)
            .header("Cache-Control", "no-cache")
            .header("Pragma", "no-cache"),
    );
    let resp = req.send().map_err(|e| format!("HTTP error: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    resp.bytes()
        .map(|b| b.to_vec())
        .map_err(|e| e.to_string())
}

pub fn validate_payload(name: &str, data: &[u8]) -> Result<(), String> {
    if data.is_empty() {
        return Err(format!("{}: empty download", name));
    }
    let head = data
        .iter()
        .position(|&b| !b.is_ascii_whitespace())
        .map(|i| &data[i..])
        .unwrap_or(data);
    let head_low = head[..head.len().min(256)].to_ascii_lowercase();
    if head.starts_with(b"<!DOCTYPE")
        || head.starts_with(b"<html")
        || head_low.windows(7).any(|w| w == b"<title>")
    {
        return Err(format!(
            "{}: download looks like HTML (rate limit / error page)",
            name
        ));
    }
    let low_name = name.to_lowercase();
    let binary_exts = [".node", ".dll", ".exe", ".tflite", ".so", ".dylib"];
    if binary_exts.iter().any(|ext| low_name.ends_with(ext)) && data.len() < 1024 {
        return Err(format!(
            "{}: binary download too small ({} bytes)",
            name,
            data.len()
        ));
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct GithubEntry {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub download_url: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

pub fn download_github_listing(api_url: &str) -> Result<Vec<GithubEntry>, String> {
    let client = build_client(60)?;
    let req = add_auth(
        client
            .get(api_url)
            .header("Accept", "application/vnd.github.v3+json")
            .header("Cache-Control", "no-cache"),
    );
    let resp = req.send().map_err(|e| format!("HTTP error: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub API HTTP {}", resp.status().as_u16()));
    }
    resp.json::<Vec<GithubEntry>>()
        .map_err(|e| format!("JSON parse error: {}", e))
}

pub fn download_github_folder_to_dir(
    api_url: &str,
    dest: &Path,
    log: &crate::logger::Logger,
) -> Result<(), String> {
    if dest.exists() {
        std::fs::remove_dir_all(dest).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;

    let repo_base = extract_github_repo_base(api_url);
    let mut ok: u32 = 0;
    let mut fail: u32 = 0;

    walk_github_folder(api_url, dest, repo_base.as_deref(), log, &mut ok, &mut fail)?;

    if ok == 0 {
        return Err(
            "No files downloaded from GitHub folder (empty listing or rate-limited).".to_string(),
        );
    }
    if fail > 0 {
        log.warn(&format!("Downloaded {} file(s), {} failed.", ok, fail));
    } else {
        log.ok(&format!("Downloaded {} file(s).", ok));
    }
    Ok(())
}

fn walk_github_folder(
    api_url: &str,
    dest: &Path,
    repo_base: Option<&str>,
    log: &crate::logger::Logger,
    ok: &mut u32,
    fail: &mut u32,
) -> Result<(), String> {
    let listing = download_github_listing(api_url)?;
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;

    for entry in &listing {
        let name = entry.name.trim();
        if name.is_empty() || name.contains('/') || name.contains('\\') || name == "." || name == ".." {
            continue;
        }

        match entry.kind.as_str() {
            "dir" => {
                let Some(sub_url) = entry.url.as_deref().map(str::trim).filter(|s| !s.is_empty())
                else {
                    log.warn(&format!("Skipping dir without API url: {}", name));
                    continue;
                };
                let sub_dest = dest.join(name);
                log.info(&format!("Entering directory: {}", name));
                if let Err(e) = walk_github_folder(sub_url, &sub_dest, repo_base, log, ok, fail) {
                    *fail += 1;
                    log.warn(&format!("Failed dir {}: {}", name, e));
                }
            }
            "file" => {
                let Some(dl_url) = entry.download_url.as_deref().map(str::trim).filter(|s| !s.is_empty())
                else {
                    continue;
                };

                log.info(&format!("Downloading: {}", name));
                let result = (|| -> Result<(), String> {
                    let raw = download_bytes(dl_url, 120)?;
                    let data = if let Some((oid, size)) = parse_lfs_pointer(&raw) {
                        log.info(&format!("  LFS pointer — fetching {} bytes via batch API...", size));
                        match repo_base {
                            Some(base) => download_lfs_object(base, &oid, size, log)?,
                            None => return Err(format!("{}: LFS pointer but repo URL unknown", name)),
                        }
                    } else {
                        raw
                    };
                    validate_payload(name, &data)?;
                    let path = dest.join(name);
                    std::fs::write(&path, &data).map_err(|e| e.to_string())?;
                    // GitHub API gives no file mode; gpu_encoder_helper must be executable.
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                            .map_err(|e| e.to_string())?;
                    }
                    Ok(())
                })();

                match result {
                    Ok(()) => *ok += 1,
                    Err(e) => {
                        *fail += 1;
                        log.warn(&format!("Failed: {} ({})", name, e));
                    }
                }
            }
            other => {
                log.warn(&format!("Skipping {} entry: {}", other, name));
            }
        }
    }
    Ok(())
}

pub fn extract_zip_to_dir(zip_bytes: &[u8], dest: &Path) -> Result<(), String> {
    if dest.exists() {
        std::fs::remove_dir_all(dest).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let cursor = std::io::Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(cursor).map_err(|e| e.to_string())?;
    archive.extract(dest).map_err(|e| e.to_string())?;
    Ok(())
}
