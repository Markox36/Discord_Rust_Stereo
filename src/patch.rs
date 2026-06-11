use serde::Deserialize;
use std::path::Path;

const APP_NAME: &str = "DiscordStereoHub";
const APP_VERSION: &str = "1.2";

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

/// Rewrites raw.githubusercontent.com URLs to media.githubusercontent.com/media
/// so Git LFS-tracked files resolve to the real binary instead of the
/// small LFS pointer text file. raw.githubusercontent.com does NOT serve LFS
/// content and returns the pointer instead.
fn rewrite_lfs_url(url: &str) -> String {
    if let Some(rest) = url.strip_prefix("https://raw.githubusercontent.com/") {
        format!("https://media.githubusercontent.com/media/{}", rest)
    } else {
        url.to_string()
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

/// Detects if the downloaded bytes are actually a Git LFS pointer file
/// rather than the real binary. LFS pointers start with the literal
/// "version https://git-lfs.github.com/spec/v1" line.
fn is_lfs_pointer(data: &[u8]) -> bool {
    let head = &data[..data.len().min(256)];
    head.starts_with(b"version https://git-lfs.github.com/spec/")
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
    if is_lfs_pointer(data) {
        return Err(format!(
            "{}: got a Git LFS pointer instead of the real file. \
             The URL must go through media.githubusercontent.com/media/... \
             (raw.githubusercontent.com does NOT serve LFS content).",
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
    let listing = download_github_listing(api_url)?;
    if dest.exists() {
        std::fs::remove_dir_all(dest).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;

    let mut ok: u32 = 0;
    let mut fail: u32 = 0;

    for entry in &listing {
        if entry.kind != "file" {
            continue;
        }
        let name = entry.name.trim();
        if name.is_empty() {
            continue;
        }
        let Some(dl_url) = &entry.download_url else {
            continue;
        };
        let dl_url = dl_url.trim();
        if dl_url.is_empty() {
            continue;
        }

        // Rewrite raw.githubusercontent.com -> media.githubusercontent.com/media
        // so LFS-tracked files (.node, .so, .tflite per .gitattributes) come
        // back as real binaries instead of LFS pointer text files.
        let effective_url = rewrite_lfs_url(dl_url);

        log.info(&format!("Downloading: {}", name));
        match download_bytes(&effective_url, 120).and_then(|data| {
            validate_payload(name, &data)?;
            std::fs::write(dest.join(name), &data).map_err(|e| e.to_string())?;
            Ok(())
        }) {
            Ok(()) => ok += 1,
            Err(e) => {
                fail += 1;
                log.warn(&format!("Failed: {} ({})", name, e));
            }
        }
    }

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
