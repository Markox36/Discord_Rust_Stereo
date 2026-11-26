use std::path::Path;
use std::process::{Command, Stdio};

use crate::discord::Target;
use crate::logger::Logger;
use crate::platform::{detect_platform, Platform};

pub fn stop_discord_processes(log: &Logger, target: Option<&Target>) {
    let pf = detect_platform();
    let names = [
        "Discord",
        "DiscordCanary",
        "DiscordPTB",
        "DiscordDevelopment",
        "Lightcord",
        "Vencord",
        "Equicord",
        "BetterVencord",
    ];

    match pf {
        Platform::Windows => {
            for name in &names {
                let _ = Command::new("taskkill")
                    .args(["/F", "/IM", &format!("{}.exe", name)])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let _ = Command::new("taskkill")
                .args(["/F", "/IM", "Discord*.exe"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if let Some(t) = target {
                windows_kill_update_under_root(&t.discord_root);
            }
            std::thread::sleep(std::time::Duration::from_millis(600));
        }
        _ => {
            for name in names.iter().chain(std::iter::once(&"Update")) {
                let _ = Command::new("pkill")
                    .args(["-f", name])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            std::thread::sleep(std::time::Duration::from_millis(600));
        }
    }
    log.ok("Closed Discord processes (best-effort).");
}

fn windows_kill_update_under_root(discord_root: &Path) {
    let root = discord_root.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "$ErrorActionPreference='SilentlyContinue';\
        $root='{}';\
        $procs=Get-CimInstance Win32_Process -Filter \"Name='Update.exe'\";\
        foreach($p in $procs){{\
          $ep=$p.ExecutablePath;\
          if($ep -and $ep -like ($root + '*')){{ \
            try{{ Stop-Process -Id $p.ProcessId -Force }}catch{{}}\
          }}\
        }}",
        root
    );
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn relaunch_discord(target: &Target, log: &Logger) {
    let pf = detect_platform();
    let root = &target.discord_root;

    match pf {
        Platform::Windows => {
            let upd = root.join("Update.exe");
            let exe = target
                .exe_name
                .clone()
                .unwrap_or_else(|| "Discord.exe".to_string());

            if upd.is_file() {
                if Command::new(&upd)
                    .args(["--processStart", &exe])
                    .current_dir(root)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok()
                {
                    log.ok(&format!("Relaunched Discord via Update.exe ({})", exe));
                    return;
                }
                log.warn("Relaunch via Update.exe failed, trying direct launch.");
            }

            if let Some(app) = &target.app_dir {
                let exe_path = app.join(&exe);
                if exe_path.is_file()
                    && Command::new(&exe_path)
                        .current_dir(app)
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .is_ok()
                {
                    log.ok(&format!("Relaunched Discord directly ({})", exe));
                    return;
                }
            }
            log.warn("Could not relaunch Discord automatically. Please start it manually.");
        }

        Platform::MacOS => {
            if Command::new("open").args(["-a", "Discord"]).spawn().is_ok() {
                log.ok("Relaunched Discord (open -a Discord)");
                return;
            }
            if Command::new("open")
                .arg("/Applications/Discord.app")
                .spawn()
                .is_ok()
            {
                log.ok("Relaunched Discord (/Applications/Discord.app)");
                return;
            }
            log.warn("Could not relaunch Discord on macOS.");
        }

        Platform::Linux => {
            let cmds: &[&[&str]] = &[
                &["discord"],
                &["Discord"],
                &["flatpak", "run", "com.discordapp.Discord"],
            ];
            for cmd in cmds {
                if Command::new(cmd[0])
                    .args(&cmd[1..])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok()
                {
                    log.ok(&format!("Relaunched Discord ({})", cmd.join(" ")));
                    return;
                }
            }
            log.warn(
                "Could not relaunch Discord automatically on Linux. Please start it manually.",
            );
        }

        _ => {
            log.warn("Auto-relaunch is not supported on this OS.");
        }
    }
}
