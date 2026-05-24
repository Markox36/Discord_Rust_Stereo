use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum Platform {
    Windows,
    MacOS,
    Linux,
    Unknown,
}

pub fn detect_platform() -> Platform {
    if cfg!(target_os = "windows") {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::MacOS
    } else if cfg!(target_os = "linux") {
        Platform::Linux
    } else {
        Platform::Unknown
    }
}

pub fn platform_label() -> &'static str {
    match detect_platform() {
        Platform::Windows => "Windows",
        Platform::MacOS => "macOS",
        Platform::Linux => "Linux",
        Platform::Unknown => "Unknown",
    }
}

pub fn hub_data_dir() -> PathBuf {
    match detect_platform() {
        Platform::Windows => {
            let root = std::env::var("LOCALAPPDATA")
                .or_else(|_| std::env::var("APPDATA"))
                .unwrap_or_else(|_| {
                    dirs::home_dir()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
            PathBuf::from(root).join("DiscordStereoHubSimple")
        }
        Platform::MacOS => dirs::home_dir()
            .unwrap_or_default()
            .join("Library")
            .join("Application Support")
            .join("DiscordStereoHubSimple"),
        _ => {
            if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
                let xdg = xdg.trim().to_string();
                if !xdg.is_empty() {
                    return PathBuf::from(xdg).join("DiscordStereoHubSimple");
                }
            }
            dirs::home_dir()
                .unwrap_or_default()
                .join(".local")
                .join("share")
                .join("DiscordStereoHubSimple")
        }
    }
}

pub fn log_path() -> PathBuf {
    hub_data_dir().join("discord_stereo_hub.log")
}

pub fn readable_os() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}
