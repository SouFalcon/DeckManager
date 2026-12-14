use super::R;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
};

#[allow(dead_code)]
pub const CORE: u64 = 8388608;
pub(crate) const TOOLS: [&str; 13] = [
    "pack",
    "extract",
    "crypto",
    "drive",
    "premiere",
    "convert",
    "download",
    "upscale",
    "scan",
    "password",
    "pdf",
    "inspector",
    "handbrake",
];
pub const DEFAULTS: [&str; 4] = ["password", "scan", "upscale", "convert"];
pub fn premiere_binary(root: &Path) -> PathBuf {
    root.join("engines/premiere")
        .join("current")
        .join("premiere-engine.exe")
}
const GROUPS: [&str; 12] = [
    "media", "video", "ai", "av", "pdf", "probe", "premiere", "pack", "extract", "crypto", "drive", "handbrake",
];
pub(crate) fn needs(k: &str) -> &'static [&'static str] {
    match k {
        "handbrake" => &["handbrake"],
        "convert" => &["media"],
        "inspector" => &["probe"],
        "premiere" => &["premiere"],
        "pack" => &["pack"],
        "extract" => &["extract"],
        "crypto" => &["crypto"],
        "drive" => &["drive"],
        "pdf" => &["pdf"],
        "download" => &["media", "probe", "video"],
        "upscale" => &["ai"],
        "scan" => &["av"],
        _ => &[],
    }
}
fn present(path: &Path, group: &str) -> bool {
    let files: &[&str] = match group {
        "pdf" => &[
            "qpdf/qpdf.exe",
            "qpdf/qpdf30.dll",
            "qpdf/libgcc_s_seh-1.dll",
            "qpdf/libwinpthread-1.dll",
            "qpdf/libstdc++-6.dll",
        ],
        "handbrake" => &["handbrake/1.11.2/HandBrakeCLI.exe","handbrake/1.11.2/COPYING","handbrake/1.11.2/HandBrake-1.11.2-source.tar.bz2"],
        "media" => &["runtime/ffmpeg.exe"],
        "probe" => &["runtime/ffprobe.exe"],
        "premiere" => return premiere_binary(path).is_file(),
        "pack" | "extract" | "crypto" | "drive" => {
            return path.join(format!("engines/tools/{group}.webp")).is_file()
                && profile(path, group).is_some();
        }
        "video" => &["yt-dlp.exe", "runtime/node.exe"],
        "ai" => &[
            "bin/upscayl-bin.exe",
            "models/upscayl-standard-4x.bin",
            "models/upscayl-lite-4x.bin",
        ],
        "av" => &[
            "clamav/clamscan.exe",
            "clamav/freshclam.exe",
            "clamav/libclamav.dll",
        ],
        _ => return false,
    };
    files.iter().all(|f| path.join("engines").join(f).is_file())
}
fn profile(path: &Path, k: &str) -> Option<Value> {
    if !matches!(k, "pack" | "extract" | "crypto" | "drive") {
        return None;
    }
    let data: Value =
        serde_json::from_slice(&fs::read(path.join(format!("engines/tools/{k}.json"))).ok()?)
            .ok()?;
    (data["tool"] == k && data["controls"].is_array()).then(|| data["controls"].clone())
}
pub(crate) fn installed(path: &Path) -> Value {
    fs::read(path.join("engines/installed.json")).ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(Value::is_object).unwrap_or_else(||json!({}))
}
pub fn state(path: &Path) -> Value {
    let mut groups: Value = serde_json::from_str(include_str!("modules.json")).unwrap();
    let portable_source = !path.join("engines/tools.json").exists() && path.join("engines/runtime/7z.exe").is_file();
    let versions = installed(path);
    for g in GROUPS {
        let current = portable_source || versions[g] == groups[g]["content"];
        groups[g]["ready"] = json!(present(path, g) && current)
    }
    let old = path.join("DeckManager.exe").is_file();
    let portable = old
        && !path.join("engines/tools.json").is_file()
        && path.join("engines/runtime/7z.exe").is_file();
    let saved: Option<Vec<String>> = fs::read(path.join("engines/tools.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let mut tools = json!({});
    for k in TOOLS {
        let ready = needs(k).iter().all(|g| groups[*g]["ready"] == true);
        let selected = saved.as_ref().map_or(
            if old {
                ready || portable && matches!(k, "pack" | "drive" | "crypto" | "extract")
            } else {
                DEFAULTS.contains(&k)
            },
            |a| a.iter().any(|s| s == k),
        );
        tools[k] = json!({"groups":needs(k),"active":ready&&selected,"controls":profile(path,k),"selected":selected,"ready":ready});
    }
    json!({"tools":tools,"groups":groups})
}
pub fn selected(path: &Path) -> Vec<String> {
    let data = state(path);
    TOOLS
        .iter()
        .filter(|k| data["tools"][**k]["selected"] == true)
        .map(|k| k.to_string())
        .collect()
}
#[allow(dead_code)]
pub fn cost(path: &Path, keys: &[String]) -> u64 {
    let data = state(path);
    GROUPS
        .iter()
        .filter(|g| {
            data["groups"][**g]["ready"] != true && keys.iter().any(|k| needs(k).contains(g))
        })
        .map(|g| data["groups"][*g]["size"].as_u64().unwrap())
        .sum()
}
fn fetch(target: &Path, g: &Value, local: Option<&Path>, cancel: &impl Fn() -> bool) -> R<File> {
    let offset = g["offset"].as_u64().unwrap();
    let len = g["length"].as_u64().unwrap();
    if let Some(file) = local {
        let mut source = File::open(file)?;
        source.seek(SeekFrom::Start(offset))?;
        std::io::copy(&mut source.take(len), &mut File::create_new(target)?)?;
    } else {
        let version = env!("CARGO_PKG_VERSION");
        let github = format!("https://github.com/SouFalcon/DeckManager/releases/download/v{version}/DeckManager-{version}-Setup.exe");
        let mirror = format!("https://deckmanager.erupsy.com/updates/DeckManager-{version}-Setup.exe");
        'sources: for url in [&github, &mirror] {
        let mut child = Command::new(r"C:\Windows\System32\curl.exe")
            .creation_flags(0x08000000)
            .args([
                "-q",
                "--proto",
                "=https",
                "--location",
                "--fail",
                "--silent",
                "--retry",
                "2",
                "--max-time",
                "1800",
                "--max-filesize",
                &len.to_string(),
                "--range",
                &format!("{offset}-{}", offset + len - 1),
                "-o",
            ])
            .arg(target)
            .arg(url)
            .spawn()?;
        loop {
            if let Some(status) = child.try_wait()? {
                if !status.success() {
                    if url == &github {break;}
                    return Err(
                        "Download indisponível. Confira a conexão e a versão publicada.".into(),
                    );
                }
                break 'sources;
            }
            if cancel() {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Cancelado".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(120))
        }
        }
    }
    let mut f = File::open(target)?;
    let mut hash = Sha256::new();
    if std::io::copy(&mut f, &mut hash)? != len
        || format!("{:x}", hash.finalize()) != g["sha"].as_str().unwrap()
    {
        return Err("Componente inválido. Instalação interrompida.".into());
    }
    f.rewind()?;
    Ok(f)
}
pub fn prepare(
    path: &Path,
    next: &Path,
    keys: &[String],
    local: Option<&Path>,
    cancel: impl Fn() -> bool,
    mut progress: impl FnMut(&str, u64),
) -> R<Vec<PathBuf>> {
    if keys.iter().any(|k| !TOOLS.contains(&k.as_str())) {
        return Err("Selecione uma ferramenta.".into());
    }
    let data = state(path);
    let mut versions = installed(path);
    let mut entries = vec![];
    fs::create_dir_all(next.join("engines"))?;
    for group in GROUPS {
        if data["groups"][group]["ready"] == true || !keys.iter().any(|k| needs(k).contains(&group)) {
            continue;
        }
        if cancel() {
            return Err("Cancelado".into());
        }
        progress(group, 0);
        let cache = next.with_extension("dmzip");
        let file = fetch(&cache, &data["groups"][group], local, &cancel)?;
        let mut zip = zip::ZipArchive::new(file)?;
        let mut count = 0;
        for i in 0..zip.len() {
            if cancel() {
                return Err("Cancelado".into());
            }
            let mut entry = zip.by_index(i)?;
            let rel = entry.enclosed_name().ok_or("Arquivo inválido")?.to_owned();
            if !rel.starts_with("engines") || entry.is_symlink() || entry.is_dir() {
                return Err("Entrada inválida".into());
            }
            // FreshClam manages existing definitions separately from the scanner.
            if rel.starts_with("engines/clamav/database") && ["daily","main","bytecode"].iter().any(|base| {
                let db = path.join("engines/clamav/database");
                rel.file_stem().is_some_and(|s|s==*base) &&
                ["cld","cvd"].iter().any(|ext|db.join(format!("{base}.{ext}")).is_file())
            }) {
                count += entry.size();
                continue;
            }
            let dest = next.join(&rel);
            fs::create_dir_all(dest.parent().unwrap())?;
            count += std::io::copy(&mut entry, &mut File::create_new(dest)?)?;
            entries.push(rel);
            progress(group, count);
        }
        drop(zip);
        fs::remove_file(cache)?;
        if count != data["groups"][group]["size"].as_u64().unwrap() {
            return Err("Pacote incompleto".into());
        }
        versions[group] = data["groups"][group]["content"].clone();
    }
    let record = PathBuf::from("engines/installed.json");
    fs::write(next.join(&record), serde_json::to_vec(&versions)?)?;
    entries.push(record);
    let rel = PathBuf::from("engines/tools.json");
    fs::write(next.join(&rel), serde_json::to_vec(keys)?)?;
    entries.push(rel);
    Ok(entries)
}
pub fn activate(path: &Path, stage: &Path, key: &str, progress: impl FnMut(&str, u64)) -> R<()> {
    let mut keys = selected(path);
    if !keys.iter().any(|k| k == key) {
        keys.push(key.into())
    }
    let next = stage.join("new");
    let local = fs::read_to_string(path.join("engines/source.txt"))
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file());
    let files = prepare(path, &next, &keys, local.as_deref(), || false, progress)?;
    let mut moved = Vec::new();
    let result = (|| -> R<()> {
        for rel in files {
            let dest = path.join(&rel);
            for folder in dest.ancestors().take_while(|p| *p != path) {
                if fs::symlink_metadata(folder).is_ok_and(|m| m.file_attributes() & 1024 != 0) {
                    return Err("Pasta vinculada.".into());
                }
            }
            fs::create_dir_all(dest.parent().unwrap())?;
            let backup = stage.join("old").join(&rel);
            if dest.exists() {
                if !dest.is_file() {
                    return Err("Destino ocupado.".into());
                }
                fs::create_dir_all(backup.parent().unwrap())?;
                fs::rename(&dest, &backup)?;
            }
            moved.push((dest.clone(), backup));
            fs::rename(next.join(rel), dest)?;
        }
        Ok(())
    })();
    if result.is_err() {
        for (dest, backup) in moved.into_iter().rev() {
            let _ = fs::remove_file(&dest);
            if backup.exists() {
                fs::rename(backup, dest)?
            }
        }
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incremental_selection() -> R<()> {
        let root = super::super::stage(&std::env::temp_dir())?;
        let path = &root.0;
        fs::create_dir_all(path.join("engines/runtime"))?;
        fs::write(path.join("engines/runtime/ffmpeg.exe"),b"existing")?;
        fs::write(path.join("engines/tools.json"),br#"["convert"]"#)?;
        let record=path.join("engines/installed.json");
        let groups=state(path)["groups"].clone();
        let keys=vec!["convert".to_owned()];
        fs::write(&record,json!({"media":groups["media"]["content"],"ai":"older"}).to_string())?;
        assert_eq!(cost(path,&keys),0);
        let next=path.join("next");
        let files=prepare(path,&next,&keys,None,||false,|_,_|panic!("unexpected download"))?;
        assert_eq!(files.len(),2);
        assert_eq!(fs::read(next.join("engines/tools.json"))?,br#"["convert"]"#);
        fs::write(&record,br#"{"media":"older"}"#)?;
        assert_eq!(cost(path,&keys),groups["media"]["size"].as_u64().unwrap());
        assert_eq!(cost(path,&["password".into()]),0);
        assert_eq!(cost(path,&["download".into(),"convert".into()]),cost(path,&["download".into()]));
        assert!(prepare(path,&next,&keys,None,||true,|_,_|panic!()).is_err());
        assert_eq!(fs::read(path.join("engines/runtime/ffmpeg.exe"))?,b"existing");
        Ok(())
    }
    #[test]
    fn clean_selection() -> R<()> {
        let root = super::super::stage(&std::env::temp_dir())?;
        let data = state(&root.0);
        assert!(activate(&root.0,&root.0,"player",|_,_|panic!()).is_err());
        for k in TOOLS {
            assert_eq!(
                data["tools"][k]["selected"],
                matches!(k, "password" | "scan" | "upscale" | "convert"),
                "{k}"
            );
        }
        Ok(())
    }
    #[test]
    #[ignore = "Requires packaged full installer"]
    fn add_after_setup() -> R<()> {
        let root = super::super::stage(&std::env::temp_dir())?;
        let path = &root.0;
        fs::create_dir(path.join("engines"))?;
        let source = path.join("engines/source.txt");
        let setup = PathBuf::from(format!(
            "public/DeckManager-{}-Setup.exe",
            env!("CARGO_PKG_VERSION")
        ))
        .canonicalize()?;
        fs::write(&source, setup.to_str().unwrap())?;
        fs::write(path.join("engines/tools.json"), r#"["premiere"]"#)?;
        let add = |key: &str| -> R<()> {
            let tmp = super::super::stage(path)?;
            activate(path, &tmp.0, key, |_, _| {})
        };
        add("premiere")?;
        add("pack")?;
        assert!(selected(path).contains(&"pack".into()));
        let mut bad = File::create(path.join("corrupt.exe"))?;
        bad.set_len(CORE + 4)?;
        bad.seek(SeekFrom::Start(CORE))?;
        fs::write(&source, path.join("corrupt.exe").to_str().unwrap())?;
        assert!(add("convert").is_err());
        assert!(!present(path, "media"));
        fs::write(&source, setup.to_str().unwrap())?;
        add("convert")?;
        assert!(present(path, "media"));
        assert!(!present(path, "video"));
        assert!(selected(path).contains(&"convert".into()));
        assert!(cost(path, &["download".into()]) > 115215164);
        add("download")?;
        assert!(selected(path).contains(&"download".into()));
        assert!(selected(path).contains(&"premiere".into()));
        Ok(())
    }
}
