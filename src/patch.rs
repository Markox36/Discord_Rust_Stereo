use std::path::{Path, PathBuf};

use crate::backup::{permanent_backup_dir, record_last_patch};
use crate::discord::{looks_like_discord_voice_dir, Target};
use crate::download::{
    download_bytes, download_github_folder_to_dir, extract_zip_to_dir, validate_payload,
};
use crate::fs_util::{clear_dir_contents, copy_dir_all, find_discord_voice_node_parent};
use crate::logger::Logger;
use crate::platform::{detect_platform, hub_data_dir, Platform};
use crate::process::{relaunch_discord, stop_discord_processes};

const AUTO_DOWNLOAD: bool = true;

const PATCHED_WINDOWS_API: &str =
    "https://api.github.com/repos/Markox36/Discord_Rust_Stereo/contents/payload/windows";

const PATCHED_LINUX_API: &str =
    "https://api.github.com/repos/Markox36/Discord_Rust_Stereo/contents/payload/linux";

const PATCHED_MACOS_URL: &str =
    "https://example.invalid/Updates/Nodes/Patched/macOS/latest.zip";

fn find_local_payload(pf: crate::platform::Platform, staging: &Path, log: &Logger) -> Option<PathBuf> {
    let subfolder = if pf == crate::platform::Platform::Windows {
        "discord_voice_patched_windows"
    } else {
        "discord_voice_patched_linux"
    };

    let mut candidates: Vec<PathBuf> = Vec::new();

    // staging dir (manual placement)
    candidates.push(staging.to_path_buf());

    // XDG download dir + common English/Spanish names (system may be localized)
    let home = dirs::home_dir().unwrap_or_default();
    let mut dl_dirs: Vec<PathBuf> = Vec::new();
    if let Some(dl) = dirs::download_dir() {
        dl_dirs.push(dl);
    }
    for name in &["Downloads", "Descargas", "Téléchargements", "Pobieranie"] {
        let p = home.join(name);
        if p.is_dir() && !dl_dirs.contains(&p) {
            dl_dirs.push(p);
        }
    }
    for dl in &dl_dirs {
        candidates.push(dl.join(subfolder));
        candidates.push(dl.clone());
    }

    // next to the running executable
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(subfolder));
            candidates.push(dir.to_path_buf());
        }
    }

    for cand in &candidates {
        if let Some(vd) = find_voice_dir_in_payload(cand) {
            log.info(&format!("Found local patched payload at: {}", cand.display()));
            return Some(vd);
        }
    }
    None
}

fn find_voice_dir_in_payload(payload_root: &Path) -> Option<PathBuf> {
    if looks_like_discord_voice_dir(payload_root) {
        return Some(payload_root.to_path_buf());
    }
    let sub = payload_root.join("discord_voice");
    if looks_like_discord_voice_dir(&sub) {
        return Some(sub);
    }
    find_discord_voice_node_parent(payload_root, 6)
}

pub fn ensure_unpatched_backup(target: &Target, log: &Logger) -> Result<PathBuf, String> {
    let bd = permanent_backup_dir(target);
    if bd.is_dir() && looks_like_discord_voice_dir(&bd) {
        log.info(&format!(
            "Permanent UNPATCHED backup already exists: {}",
            bd.display()
        ));
        return Ok(bd);
    }
    log.info("Creating permanent UNPATCHED backup (first time)...");
    if bd.exists() {
        std::fs::remove_dir_all(&bd).map_err(|e| e.to_string())?;
    }
    if let Some(parent) = bd.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    copy_dir_all(&target.voice_dir, &bd)?;
    log.ok(&format!("Saved permanent UNPATCHED backup: {}", bd.display()));
    Ok(bd)
}

pub fn patch(target: &Target, log: &Logger) -> Result<(), String> {
    ensure_unpatched_backup(target, log)?;
    stop_discord_processes(log, Some(target));

    let pf = detect_platform();
    let staging = hub_data_dir().join("staging").join("patched_payload");

    let payload_voice: Option<PathBuf> = match pf {
        Platform::Windows | Platform::Linux => {
            if !AUTO_DOWNLOAD {
                let found = find_local_payload(pf, &staging, log);
                if found.is_none() {
                    let downloads = dirs::download_dir()
                        .map(|d| d.display().to_string())
                        .unwrap_or_else(|| "~/Downloads".to_string());
                    return Err(format!(
                        "Auto-download is disabled. No local payload found.\n\
                         Place the patched discord_voice module in one of:\n  \
                         {}/discord_voice_patched_linux/\n  \
                         {}\n\
                         then run Patch again.",
                        downloads,
                        staging.display()
                    ));
                }
                found
            } else {
                let api = match pf {
                    Platform::Windows => PATCHED_WINDOWS_API,
                    _ => PATCHED_LINUX_API,
                };
                let label = if pf == Platform::Windows { "Windows" } else { "Linux" };
                log.info(&format!("Fetching latest patched module ({})...", label));
                download_github_folder_to_dir(api, &staging, log)?;
                find_voice_dir_in_payload(&staging)
            }
        }
        Platform::MacOS => {
            if !AUTO_DOWNLOAD || PATCHED_MACOS_URL.contains("example.invalid") {
                return Err(
                    "Auto-download is disabled or URL is a placeholder for macOS.\n\
                     Configure PATCHED_MACOS_URL and set AUTO_DOWNLOAD = true in src/patch.rs."
                        .to_string(),
                );
            }
            log.info(&format!(
                "Downloading patched voice module: {}",
                PATCHED_MACOS_URL
            ));
            let zip_bytes = download_bytes(PATCHED_MACOS_URL, 120)?;
            validate_payload("patched payload", &zip_bytes)?;
            log.ok(&format!("Downloaded {} bytes", zip_bytes.len()));
            extract_zip_to_dir(&zip_bytes, &staging)?;
            find_voice_dir_in_payload(&staging)
        }
        _ => return Err("Unsupported platform for patch.".to_string()),
    };

    let payload_voice = payload_voice.ok_or_else(|| {
        "Downloaded payload does not contain a valid discord_voice module \
         (discord_voice.node missing)."
            .to_string()
    })?;
    if !looks_like_discord_voice_dir(&payload_voice) {
        return Err("Payload voice dir does not contain discord_voice.node.".to_string());
    }

    log.info(&format!(
        "Installing patched module to: {}",
        target.voice_dir.display()
    ));
    clear_dir_contents(&target.voice_dir)?;
    copy_dir_all(&payload_voice, &target.voice_dir)?;
    log.ok("Patch applied.");

    let _ = record_last_patch(&target.discord_root);
    relaunch_discord(target, log);
    Ok(())
}

pub fn revert(target: &Target, log: &Logger) -> Result<(), String> {
    let bd = permanent_backup_dir(target);
    if !looks_like_discord_voice_dir(&bd) {
        return Err(format!(
            "No permanent UNPATCHED backup found at: {}\n\
             Run Patch once first to create the baseline.",
            bd.display()
        ));
    }
    stop_discord_processes(log, Some(target));
    log.info(&format!(
        "Restoring UNPATCHED backup to: {}",
        target.voice_dir.display()
    ));
    clear_dir_contents(&target.voice_dir)?;
    copy_dir_all(&bd, &target.voice_dir)?;
    log.ok("Revert complete.");
    relaunch_discord(target, log);
    Ok(())
}
