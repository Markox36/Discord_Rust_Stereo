use std::path::Path;

pub fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst)
        .map_err(|e| format!("create_dir {}: {}", dst.display(), e))?;
    for entry in std::fs::read_dir(src)
        .map_err(|e| format!("read_dir {}: {}", src.display(), e))?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &dst_path)?;
        } else {
            std::fs::copy(entry.path(), &dst_path)
                .map_err(|e| format!("copy {}: {}", entry.path().display(), e))?;
        }
    }
    Ok(())
}

pub fn clear_dir_contents(p: &Path) -> Result<(), String> {
    if !p.exists() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        return Ok(());
    }
    for entry in std::fs::read_dir(p).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            std::fs::remove_dir_all(&path)
                .map_err(|e| format!("remove_dir {}: {}", path.display(), e))?;
        } else {
            std::fs::remove_file(&path)
                .map_err(|e| format!("remove_file {}: {}", path.display(), e))?;
        }
    }
    Ok(())
}

pub fn find_discord_voice_node_parent(dir: &Path, max_depth: u32) -> Option<std::path::PathBuf> {
    if max_depth == 0 {
        return None;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return None;
    };
    for entry in rd.filter_map(|e| e.ok()) {
        let path = entry.path();
        let name = entry.file_name();
        if name == "discord_voice.node" && path.is_file() {
            return Some(dir.to_path_buf());
        }
        if path.is_dir() {
            if let Some(found) = find_discord_voice_node_parent(&path, max_depth - 1) {
                return Some(found);
            }
        }
    }
    None
}
