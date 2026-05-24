use std::path::{Path, PathBuf};

use crate::platform::{detect_platform, Platform};

pub struct Target {
    pub discord_root: PathBuf,
    pub voice_dir: PathBuf,
    pub app_dir: Option<PathBuf>,
    pub exe_name: Option<String>,
}

pub fn looks_like_discord_voice_dir(p: &Path) -> bool {
    p.is_dir() && p.join("discord_voice.node").is_file()
}

fn default_discord_roots() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    match detect_platform() {
        Platform::Windows => {
            let la = std::env::var("LOCALAPPDATA").unwrap_or_default();
            if la.is_empty() {
                return Vec::new();
            }
            let la = PathBuf::from(la);
            [
                "Discord",
                "DiscordCanary",
                "DiscordPTB",
                "DiscordDevelopment",
                "Lightcord",
                "Vencord",
                "Equicord",
                "BetterVencord",
            ]
            .iter()
            .map(|n| la.join(n))
            .collect()
        }
        Platform::MacOS => {
            let app_support = home.join("Library").join("Application Support");
            ["discord", "discordcanary", "discordptb"]
                .iter()
                .map(|n| app_support.join(n))
                .collect()
        }
        _ => {
            let config = home.join(".config");
            let mut roots: Vec<PathBuf> = ["discord", "discordcanary", "discordptb", "discorddevelopment"]
                .iter()
                .map(|n| config.join(n))
                .collect();
            roots.push(
                home.join(".var")
                    .join("app")
                    .join("com.discordapp.Discord")
                    .join("config")
                    .join("discord"),
            );
            roots
        }
    }
}

fn is_app_or_version_dir(name: &str) -> bool {
    if name.to_lowercase().starts_with("app-") {
        return true;
    }
    // Linux native: version dirs like "0.0.130"
    name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_digit() || c == '.')
        && name.contains('.')
}

fn parse_dir_version(name: &str) -> (u32, u32, u32, u32) {
    let lower = name.to_lowercase();
    let ver_str = if let Some(idx) = lower.find("app-") {
        &name[idx + 4..]
    } else {
        name
    };
    let ver: String = ver_str
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let parts: Vec<u32> = ver.split('.').filter_map(|p| p.parse().ok()).collect();
    let g = |i| parts.get(i).copied().unwrap_or(0);
    (g(0), g(1), g(2), g(3))
}

fn find_discord_app_dir(discord_root: &Path) -> Option<PathBuf> {
    let mut apps: Vec<PathBuf> = discord_root
        .read_dir()
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| is_app_or_version_dir(n))
                    .unwrap_or(false)
        })
        .collect();
    apps.sort_by(|a, b| {
        let va = parse_dir_version(a.file_name().and_then(|n| n.to_str()).unwrap_or(""));
        let vb = parse_dir_version(b.file_name().and_then(|n| n.to_str()).unwrap_or(""));
        vb.cmp(&va)
    });
    apps.into_iter().next()
}

pub fn find_voice_dir_from_app_dir(app_dir: &Path) -> Option<PathBuf> {
    let mods = app_dir.join("modules");
    if !mods.is_dir() {
        return None;
    }
    let mut entries: Vec<PathBuf> = mods
        .read_dir()
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("discord_voice"))
                .unwrap_or(false)
        })
        .collect();
    entries.sort();
    for mdir in &entries {
        let cand = mdir.join("discord_voice");
        if looks_like_discord_voice_dir(&cand) {
            return Some(cand);
        }
        if looks_like_discord_voice_dir(mdir) {
            return Some(mdir.clone());
        }
    }
    None
}

pub fn find_app_dir_from_voice_dir(voice_dir: &Path) -> Option<PathBuf> {
    let mut p = voice_dir
        .canonicalize()
        .unwrap_or_else(|_| voice_dir.to_path_buf());
    for _ in 0..12 {
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if is_app_or_version_dir(&name) && p.is_dir() {
            return Some(p);
        }
        let parent = match p.parent() {
            Some(par) => par.to_path_buf(),
            None => break,
        };
        if parent == p {
            break;
        }
        p = parent;
    }
    None
}

pub fn find_voice_dir_with_diagnostics(
    discord_root: &Path,
) -> Result<(PathBuf, Option<PathBuf>), String> {
    if !discord_root.is_dir() {
        return Err("Discord root folder not found.".to_string());
    }
    let app_dir = find_discord_app_dir(discord_root)
        .ok_or_else(|| "No version/app directory found. Discord may not be fully installed.".to_string())?;
    let mods = app_dir.join("modules");
    if !mods.is_dir() {
        return Err(format!(
            "No 'modules' folder found in: {} (Discord may be corrupted).",
            app_dir.display()
        ));
    }
    let has_voice = mods
        .read_dir()
        .ok()
        .map(|rd| {
            rd.filter_map(|e| e.ok()).any(|e| {
                e.file_name()
                    .to_str()
                    .map(|n| n.starts_with("discord_voice"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    if !has_voice {
        return Err(
            "No discord_voice module folder found. Join a voice channel once so Discord downloads modules."
                .to_string(),
        );
    }
    let vd = find_voice_dir_from_app_dir(&app_dir).ok_or_else(|| {
        "discord_voice module found, but discord_voice.node was not found inside it.".to_string()
    })?;
    Ok((vd, Some(app_dir)))
}

fn windows_client_exe_for_root(root: &Path) -> String {
    let low = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    if low == "lightcord" {
        return "Lightcord.exe".to_string();
    }
    if low.contains("discordcanary") {
        return "DiscordCanary.exe".to_string();
    }
    if low.contains("discordptb") {
        return "DiscordPTB.exe".to_string();
    }
    if low.contains("discorddevelopment") {
        return "DiscordDevelopment.exe".to_string();
    }
    "Discord.exe".to_string()
}

pub fn resolve_target(preferred_root: Option<&Path>) -> Result<Target, String> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(r) = preferred_root {
        roots.push(r.to_path_buf());
    }
    for r in default_discord_roots() {
        if !roots.contains(&r) {
            roots.push(r);
        }
    }

    // Skip default roots that don't exist as directories — keeps error output clean
    let roots: Vec<PathBuf> = roots.into_iter().filter(|r| r.is_dir()).collect();

    let mut last_err = String::new();
    for root in &roots {
        match find_voice_dir_with_diagnostics(root) {
            Ok((vd, app_dir)) => {
                let exe_name = if detect_platform() == Platform::Windows {
                    Some(windows_client_exe_for_root(root))
                } else {
                    None
                };
                return Ok(Target {
                    discord_root: root.clone(),
                    voice_dir: vd,
                    app_dir,
                    exe_name,
                });
            }
            Err(e) => {
                last_err = format!("{}: {}", root.display(), e);
            }
        }
    }
    // Recursive fallback: scan for discord_voice.node anywhere under each root
    for root in &roots {
        if let Some(vd) = crate::fs_util::find_discord_voice_node_parent(root, 8) {
            let app_dir = find_app_dir_from_voice_dir(&vd);
            let exe_name = if detect_platform() == Platform::Windows {
                Some(windows_client_exe_for_root(root))
            } else {
                None
            };
            return Ok(Target {
                discord_root: root.clone(),
                voice_dir: vd,
                app_dir,
                exe_name,
            });
        }
    }

    Err(format!(
        "Could not find `discord_voice.node`. Open Discord once (join a voice channel), then try again, or use Browse.\n\nDetails:\n{}",
        last_err
    ))
}

pub fn discord_client_build_label(
    discord_root: &Path,
    app_dir: Option<&Path>,
    voice_dir: Option<&Path>,
) -> String {
    let app = app_dir
        .map(|p| p.to_path_buf())
        .or_else(|| voice_dir.and_then(find_app_dir_from_voice_dir))
        .or_else(|| find_discord_app_dir(discord_root));

    let app = match app {
        Some(a) => a,
        None => return String::new(),
    };

    let name = app
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if name.to_lowercase().starts_with("app-") {
        let ver = &name[4..];
        let parts: Vec<&str> = ver
            .split('.')
            .filter(|p| p.chars().all(|c| c.is_ascii_digit()))
            .collect();
        return parts
            .last()
            .map(|s| s.to_string())
            .unwrap_or_else(|| ver.to_string());
    }

    // Linux native version dir like "0.0.130"
    if is_app_or_version_dir(&name) {
        return name;
    }

    String::new()
}

pub fn quick_hub_badge_text(root_s: &str) -> String {
    let root_s = root_s.trim();
    if root_s.is_empty() {
        return "--".to_string();
    }
    let root = PathBuf::from(root_s);
    if !root.is_dir() {
        return "--".to_string();
    }
    let leaf = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    let prefix = match leaf.as_str() {
        "discord" | "vencord" | "equicord" | "bettervencord" => "Stable".to_string(),
        "discordcanary" => "Canary".to_string(),
        "discordptb" => "PTB".to_string(),
        "discorddevelopment" => "Development".to_string(),
        "lightcord" | "lightchord" => "Lightcord".to_string(),
        _ => root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string(),
    };
    let build = discord_client_build_label(&root, None, None);
    match (prefix.is_empty(), build.is_empty()) {
        (false, false) => format!("{} {}", prefix, build),
        (false, true) => prefix,
        (true, false) => build,
        (true, true) => "--".to_string(),
    }
}
