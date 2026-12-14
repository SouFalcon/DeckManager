use super::{R, artcraft, linked, modules, studio};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

// Move owned files aside first. The caller drops the staging folder only after
// committing the new selection or restoring the previous one.
pub fn remove(root: &Path, stage: &Path, key: &str) -> R<()> {
    if linked(root) || linked(&root.join("engines")) {
        return Err("Pasta inválida.".into());
    }
    let mut targets = Vec::<PathBuf>::new();
    let mut records = Vec::new();
    if artcraft::IDS.contains(&key) {
        if studio::editors_open() {
            return Err("Feche os editores antes de desinstalar.".into());
        }
        let base = artcraft::safe_dir(root, key)?;
        if artcraft::installed(root, key).is_none() {
            return Err("Editor indisponível.".into());
        }
        for entry in fs::read_dir(&base)? {
            let entry = entry?;
            if semver::Version::parse(&entry.file_name().to_string_lossy()).is_ok()
                && entry.path().join(format!("{key}.exe")).is_file()
            {
                for e in walkdir::WalkDir::new(entry.path()).follow_links(false) {
                    if linked(e?.path()) {
                        return Err("Pasta vinculada.".into());
                    }
                }
                targets.push(entry.path());
            }
        }
        targets.push(base.join("version.txt"));
    } else {
        let tools = root.join("engines/tools.json");
        let record = root.join("engines/installed.json");
        let mut keys: Vec<String> = serde_json::from_slice(&fs::read(&tools)?)?;
        if !modules::TOOLS.contains(&key)
            || !keys.iter().any(|k| k == key)
            || keys.iter().any(|k| !modules::TOOLS.contains(&k.as_str()))
        {
            return Err("Seleção inválida.".into());
        }
        keys.retain(|k| k != key);
        let inventory: Value = serde_json::from_str(include_str!("component-files.json"))?;
        let mut versions = modules::installed(root);
        for &group in modules::needs(key) {
            if keys.iter().any(|k| modules::needs(k).contains(&group)) {
                continue;
            }
            for item in inventory[group].as_array().ok_or("Componente inválido")? {
                let rel = Path::new(item.as_str().ok_or("Arquivo inválido")?);
                if !rel.starts_with("engines")
                    || !rel
                        .components()
                        .all(|c| matches!(c, std::path::Component::Normal(_)))
                {
                    return Err("Caminho inválido".into());
                }
                targets.push(root.join(rel));
            }
            if group == "av" {
                for file in ["main.cld", "daily.cld", "bytecode.cld", "freshclam.dat"] {
                    targets.push(root.join("engines/clamav/database").join(file));
                }
            }
            versions
                .as_object_mut()
                .ok_or("Registro inválido")?
                .remove(group);
        }
        if key == "handbrake" {
            let dir = root.join("engines/handbrake/1.11.2");
            for file in [
                "HandBrakeCLI.exe",
                "LICENSE",
                "COPYING",
                "AUTHORS.markdown",
                "README.markdown",
            ] {
                targets.push(dir.join(file))
            }
        }
        records.push((record, serde_json::to_vec(&versions)?));
        records.push((tools, serde_json::to_vec(&keys)?));
        targets.extend(records.iter().map(|(p, _)| p.clone()));
    }
    let mut moved = Vec::new();
    let mut written = Vec::new();
    let result = (|| -> R<()> {
        for (i, file) in targets.into_iter().enumerate() {
            if !file.try_exists()? {
                continue;
            }
            if file.ancestors().take_while(|p| *p != root).any(linked)
                || (!file.is_file() && !(artcraft::IDS.contains(&key) && file.is_dir()))
            {
                return Err("Arquivo inválido ou pasta vinculada.".into());
            }
            let backup = stage.join(format!("old-{i}"));
            fs::rename(&file, &backup)?;
            moved.push((file, backup));
        }
        for (i, (dest, data)) in records.into_iter().enumerate() {
            let next = stage.join(format!("new-{i}"));
            fs::write(&next, data)?;
            fs::rename(next, &dest)?;
            written.push(dest);
        }
        Ok(())
    })();
    if result.is_err() {
        for file in written {
            let _ = fs::remove_file(file);
        }
        for (file, backup) in moved.into_iter().rev() {
            fs::rename(backup, file)?;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage;
    #[test]
    #[ignore = "Needs the packaged installer"]
    fn packaged_roundtrip() -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        let root = &dir.0;
        let e = root.join("engines");
        fs::create_dir(&e)?;
        let source = PathBuf::from(format!(
            "public/DeckManager-{}-Setup.exe",
            env!("CARGO_PKG_VERSION")
        ))
        .canonicalize()?;
        fs::write(e.join("source.txt"), source.to_str().unwrap())?;
        fs::write(e.join("tools.json"), "[]")?;
        let add = |k| modules::activate(root, &stage(root)?.0, k, |_, _| {});
        let delete = |k| remove(root, &stage(root)?.0, k);
        add("player")?;
        add("convert")?;
        add("handbrake")?;
        let cli = e.join("handbrake/1.11.2");
        fs::create_dir_all(&cli)?;
        fs::write(cli.join("HandBrakeCLI.exe"), b"test")?;
        delete("handbrake")?;
        assert!(!cli.join("HandBrakeCLI.exe").exists());
        delete("player")?;
        assert!(e.join("runtime/ffmpeg.exe").is_file() && !e.join("yt-dlp.exe").exists());
        delete("convert")?;
        assert!(!e.join("runtime/ffmpeg.exe").exists());
        add("player")?;
        assert_eq!(modules::state(root)["tools"]["player"]["active"], true);
        Ok(())
    }
    #[test]
    fn shared_and_private_files() -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        let root = &dir.0;
        let e = root.join("engines");
        fs::create_dir_all(e.join("runtime"))?;
        fs::write(
            e.join("tools.json"),
            r#"["convert","player","download","password","inspector"]"#,
        )?;
        for name in [
            "runtime/ffmpeg.exe",
            "runtime/ffprobe.exe",
            "yt-dlp.exe",
            "runtime/node.exe",
            "vault.dat",
        ] {
            fs::write(e.join(name), b"test")?;
        }
        let drop_tool = |k| remove(root, &stage(root)?.0, k);
        assert!(drop_tool("../runtime").is_err());
        drop_tool("player")?;
        assert!(e.join("yt-dlp.exe").exists());
        drop_tool("download")?;
        assert!(
            !e.join("yt-dlp.exe").exists()
                && e.join("runtime/ffmpeg.exe").exists()
                && e.join("runtime/ffprobe.exe").exists()
        );
        drop_tool("convert")?;
        drop_tool("password")?;
        assert!(!e.join("runtime/ffmpeg.exe").exists() && e.join("vault.dat").exists());
        assert_eq!(modules::selected(root), vec!["inspector"]);
        Ok(())
    }
    #[test]
    fn rollback_and_editor() -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        let root = &dir.0;
        let e = root.join("engines");
        fs::create_dir_all(e.join("runtime/ffmpeg.exe"))?;
        fs::write(e.join("runtime/ffmpeg-license.txt"), "test")?;
        fs::write(e.join("tools.json"), r#"["convert"]"#)?;
        assert!(remove(root, &stage(root)?.0, "convert").is_err());
        assert!(e.join("runtime/ffmpeg-license.txt").exists());
        let editor = e.join("artcraft/photocraft");
        fs::create_dir_all(editor.join("1.0.0"))?;
        fs::write(editor.join("1.0.0/photocraft.exe"), "test")?;
        fs::write(editor.join("version.txt"), "1.0.0")?;
        fs::write(editor.join("personal.png"), "test")?;
        remove(root, &stage(root)?.0, "photocraft")?;
        assert!(editor.join("personal.png").exists() && !editor.join("1.0.0").exists());
        Ok(())
    }
}
