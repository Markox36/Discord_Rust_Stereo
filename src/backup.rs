use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};

use crate::discord::Target;
use crate::platform::hub_data_dir;

fn backup_key(discord_root: &Path) -> String {
    discord_root
        .to_string_lossy()
        .replace('\\', "_")
        .replace('/', "_")
        .replace(':', "")
}

pub fn permanent_backup_dir(target: &Target) -> PathBuf {
    // Keyed by voice_dir (includes app-<version>) so a Discord update never reuses a stale backup.
    let key = backup_key(&target.voice_dir);
    hub_data_dir().join("backups").join(key).join("UNPATCHED")
}

fn meta_path(discord_root: &Path) -> PathBuf {
    let key = backup_key(discord_root);
    hub_data_dir()
        .join("backups")
        .join(key)
        .join("quick_hub_meta.json")
}

#[derive(Serialize, Deserialize)]
struct Meta {
    last_patch_utc: String,
}

pub fn record_last_patch(discord_root: &Path) -> Result<(), String> {
    let path = meta_path(discord_root);
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let meta = Meta {
        last_patch_utc: Utc::now().to_rfc3339(),
    };
    let json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn last_patch_caption(root_s: &str) -> String {
    let root_s = root_s.trim();
    if root_s.is_empty() {
        return "Last patch with this hub: set a Discord install folder to see history.".to_string();
    }
    let root = PathBuf::from(root_s);
    if !root.is_dir() {
        return "Last patch with this hub: that folder was not found.".to_string();
    }
    let meta_p = meta_path(&root);
    if !meta_p.is_file() {
        return "Last patch with this hub: never".to_string();
    }
    let Ok(text) = std::fs::read_to_string(&meta_p) else {
        return "Last patch with this hub: (could not read saved data)".to_string();
    };
    let Ok(meta) = serde_json::from_str::<Meta>(&text) else {
        return "Last patch with this hub: (could not parse data)".to_string();
    };
    let iso = meta.last_patch_utc.trim().to_string();
    if iso.is_empty() {
        return "Last patch with this hub: never".to_string();
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(&iso) {
        let local: DateTime<Local> = dt.with_timezone(&Local);
        return format!(
            "Last patch with this hub: {}",
            local.format("%Y-%m-%d %H:%M %Z")
        );
    }
    format!("Last patch with this hub: {}", iso)
}

