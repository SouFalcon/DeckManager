//! Optional native editors. Only official Windows x64 portable releases.
//! Never repack or redistribute the editors in our installer.
use super::R;
use semver::Version;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
pub const IDS: [&str; 10] = [
    "photocraft",
    "vectorcraft",
    "filmcraft",
    "pdfcraft",
    "effectcraft",
    "anicraft",
    "soundcraft",
    "wordcraft",
    "deckcraft",
    "gridcraft",
];
// Official editor icons from https://getartcraft.com/images/apps/{id}/icon.webp.
pub fn icons() -> Value {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut icons=json!({});
    macro_rules! icon {
        ($name:literal) => {
            icons[$name]=json!(format!("data:image/webp;base64,{}",STANDARD.encode(include_bytes!(concat!(env!("OUT_DIR"),"/",$name,".webp")))));
        }
    }
    icon!("anicraft");
    icon!("deckcraft");
    icon!("effectcraft");
    icon!("filmcraft");
    icon!("gridcraft");
    icon!("pdfcraft");
    icon!("photocraft");
    icon!("soundcraft");
    icon!("vectorcraft");
    icon!("wordcraft");
    icons
}
const LIMIT: u64 = 1400 * 1024 * 1024;
fn checked(id: &str) -> R<()> {
    if !IDS.contains(&id) {
        return Err("Aplicativo inválido.".into());
    }
    Ok(())
}
fn curl() -> Command {
    let mut c = Command::new(r"C:\Windows\System32\curl.exe");
    c.creation_flags(0x08000000)
        .args([
            "-q",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "-fsSL",
            "--connect-timeout",
            "12",
            "--max-redirs",
            "5",
            "-A",
            "DeckManager-Windows",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    c
}
pub struct Release {
    pub version: Version,
    url: String,
    digest: String,
    pub bytes: u64,
    pub fixes: bool,
}
fn parse(id: &str, data: &Value) -> R<Release> {
    checked(id)?;
    let tag = data["tag_name"].as_str().ok_or("Tag ausente")?;
    let v = Version::parse(tag.strip_prefix('v').ok_or("Versão inválida.")?)?;
    if data["draft"] != false
        || data["prerelease"] != false
        || !v.pre.is_empty()
        || !v.build.is_empty()
    {
        return Err("Release não publicada.".into());
    }
    let file = format!("{id}-{v}-windows-x64-portable.zip");
    let url = format!("https://github.com/storytold/{id}/releases/download/v{v}/{file}");
    let a = data["assets"]
        .as_array()
        .and_then(|list| {
            list.iter()
                .find(|a| a["name"] == file && a["browser_download_url"] == url)
        })
        .ok_or("Não há pacote portátil Windows x64 compatível.")?;
    let bytes = a["size"]
        .as_u64()
        .filter(|n| *n > 0 && *n <= LIMIT)
        .ok_or("Tamanho inválido.")?;
    let digest = a["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or("SHA-256 indisponível.")?
        .to_owned();
    let notes = data["body"].as_str().unwrap_or("").to_ascii_lowercase();
    Ok(Release {
        version: v,
        url,
        digest,
        bytes,
        fixes: notes.contains("fix") || notes.contains("bugfix"),
    })
}
pub fn latest(id: &str) -> R<Release> {
    checked(id)?;
    let out = curl()
        .args([
            "--max-time",
            "25",
            "--max-filesize",
            "4194304",
            &format!("https://api.github.com/repos/storytold/{id}/releases/latest"),
        ])
        .output()?;
    if !out.status.success() {
        return Err("Não foi possível consultar a release oficial. Tente mais tarde.".into());
    }
    parse(id, &serde_json::from_slice(&out.stdout)?)
}
fn relative(id: &str) -> PathBuf {
    Path::new("engines/artcraft").join(id)
}
pub fn installed(root: &Path, id: &str) -> Option<Version> {
    checked(id).ok()?;
    let dir = root.join(relative(id));
    let version = Version::parse(fs::read_to_string(dir.join("version.txt")).ok()?.trim()).ok()?;
    dir.join(version.to_string())
        .join(format!("{id}.exe"))
        .is_file()
        .then_some(version)
}
pub fn inventory(root: &Path) -> Value {
    let mut data = json!({});
    for id in IDS {
        if let Some(v) = installed(root, id) {
            data[id] = json!(v.to_string())
        }
    }
    data
}
fn unpack(
    next: &Path,
    id: &str,
    r: &Release,
    file: &Path,
    cancel: &impl Fn() -> bool,
) -> R<Vec<PathBuf>> {
    let mut f = File::open(file)?;
    let mut hash = Sha256::new();
    if std::io::copy(&mut f, &mut hash)? != r.bytes || format!("{:x}", hash.finalize()) != r.digest
    {
        return Err("Falha na verificação SHA-256.".into());
    }
    use std::io::Seek;
    f.rewind()?;
    let mut z = zip::ZipArchive::new(f)?;
    if z.len() > 30000 {
        return Err("Pacote muito grande.".into());
    }
    let prefix = format!("{id}-{}-windows-x64-portable/", r.version);
    let base = relative(id).join(r.version.to_string());
    let mut files = vec![];
    let mut left = 5u64 * 1024 * 1024 * 1024;
    let mut buf = vec![0u8; 256 * 1024];
    for i in 0..z.len() {
        let mut item = z.by_index(i)?;
        if item.is_symlink() || item.enclosed_name().is_none() {
            return Err("Entrada inválida.".into());
        }
        if item.is_dir() {
            continue;
        }
        let raw = item.name()?.to_string();
        let sub = raw.strip_prefix(&prefix).unwrap_or(&raw);
        if sub.contains([':', '\\', '\0'])
            || sub.split('/').any(|p| {
                p.is_empty()
                    || p.ends_with(['.', ' '])
                    || matches!(
                        p.split('.').next().unwrap().to_uppercase().as_str(),
                        "NUL" | "PRN" | "CON" | "AUX"
                    )
                    || p.to_ascii_uppercase().starts_with("COM")
                        && p.as_bytes().get(3).is_some_and(u8::is_ascii_digit)
                    || p.to_ascii_uppercase().starts_with("LPT")
                        && p.as_bytes().get(3).is_some_and(u8::is_ascii_digit)
            })
        {
            return Err("Nome inválido.".into());
        }
        let rel = base.join(sub);
        let path = next.join(&rel);
        fs::create_dir_all(path.parent().unwrap())?;
        let mut dest = File::create_new(path)?;
        loop {
            if cancel() {
                return Err("Cancelado".into());
            }
            let n = item.read(&mut buf)?;
            if n == 0 {
                break;
            }
            left = left.checked_sub(n as u64).ok_or("Limite excedido.")?;
            dest.write_all(&buf[..n])?;
        }
        files.push(rel)
    }
    if !next.join(&base).join(format!("{id}.exe")).is_file() {
        return Err("Executável portátil não encontrado.".into());
    }
    let marker = relative(id).join("version.txt");
    fs::write(next.join(&marker), r.version.to_string())?;
    files.push(marker);
    Ok(files)
}
pub fn prepare(
    next: &Path,
    id: &str,
    r: &Release,
    cancel: impl Fn() -> bool,
    mut progress: impl FnMut(u64, u64),
) -> R<Vec<PathBuf>> {
    checked(id)?;
    fs::create_dir_all(next)?;
    let file = next.with_extension("craftzip");
    let mut child = curl()
        .args([
            "--max-time",
            "1800",
            "--retry",
            "2",
            "--max-filesize",
            &r.bytes.to_string(),
            "-o",
        ])
        .arg(&file)
        .arg(&r.url)
        .spawn()?;
    loop {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                return Err("Falha no download oficial.".into());
            }
            break;
        }
        if cancel() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cancelado".into());
        }
        progress(file.metadata().map_or(0, |m| m.len()), r.bytes);
        std::thread::sleep(Duration::from_millis(350))
    }
    progress(r.bytes, r.bytes);
    let files = unpack(next, id, r, &file, &cancel)?;
    fs::remove_file(file)?;
    Ok(files)
}
pub fn safe_dir(root: &Path, id: &str) -> R<PathBuf> {
    checked(id)?;
    let path = root.join(relative(id));
    for p in path.ancestors().take_while(|p| *p != root) {
        if fs::symlink_metadata(p).is_ok_and(|m| m.file_attributes() & 1024 != 0) {
            return Err("Pasta vinculada.".into());
        }
    }
    Ok(path)
}
pub fn commit(root: &Path, next: &Path, id: &str, r: &Release) -> R<()> {
    let path = safe_dir(root, id)?;
    fs::create_dir_all(&path)?;
    let from = next.join(relative(id));
    let version = r.version.to_string();
    let dest = path.join(&version);
    if dest.exists() {
        return Err("Versão já presente.".into());
    }
    fs::rename(from.join(version), &dest)?;
    if let Err(e) = fs::rename(from.join("version.txt"), path.join("version.txt")) {
        let _ = fs::rename(dest, from.join(r.version.to_string()));
        return Err(e.into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Uses downloaded official fixtures"]
    fn portable() -> R<()> {
        for id in IDS {
            let mut data: Value =
                serde_json::from_slice(&fs::read(format!("target/{id}-release.json"))?)?;
            let r = parse(id, &data)?;
            data["tag_name"] = json!("v0.0.0");
            assert!(parse(id, &data).is_err());
            if id == "soundcraft" {
                let tmp = std::env::temp_dir().join(format!("dm-portable-{}", std::process::id()));
                fs::create_dir(&tmp)?;
                let dest = tmp.join("next");
                unpack(
                    &dest,
                    id,
                    &r,
                    Path::new("target/soundcraft146.zip"),
                    &|| false,
                )?;
                commit(&tmp, &dest, id, &r)?;
                assert_eq!(installed(&tmp, id), Some(r.version));
                assert!(tmp.join(relative(id)).join("0.21.0/NOTICE").exists());
                fs::remove_dir_all(tmp)?;
            }
        }
        Ok(())
    }
}
