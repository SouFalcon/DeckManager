use super::*;
fn folder() -> R<PathBuf> {
    Ok(tools::engines()?.join("clamav"))
}
fn local_version(dir: &Path, exe: &str) -> R<String> {
    let data = cmd(dir.join(exe).to_str().ok_or("ClamAV")?)
        .arg("--version")
        .stdout(Stdio::piped())
        .output()?;
    let version = String::from_utf8_lossy(&data.stdout)
        .split_whitespace()
        .nth(1)
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("")
        .to_string();
    parse(&version)?;
    Ok(version)
}
fn parse(s: &str) -> R<[u32; 3]> {
    let v = s
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(v.try_into().map_err(|_| "Versão inválida")?)
}
fn db_version(dir: &Path, name: &str) -> u32 {
    ["cld", "cvd"]
        .iter()
        .filter_map(|ext| {
            let mut f = fs::File::open(dir.join(format!("database/{name}.{ext}"))).ok()?;
            let mut header = [0; 160];
            f.read_exact(&mut header).ok()?;
            String::from_utf8_lossy(&header)
                .split(':')
                .nth(2)?
                .parse()
                .ok()
        })
        .max()
        .unwrap_or(0)
}
fn remote_db() -> R<[u32; 3]> {
    let result=cmd(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe").args(["-NoProfile","-NonInteractive","-Command","(Resolve-DnsName current.cvd.clamav.net -Type TXT -QuickTimeout -ErrorAction Stop).Strings"]).stdout(Stdio::piped()).output()?;
    let txt = String::from_utf8(result.stdout)?;
    let fields: Vec<_> = txt.trim().split(':').collect();
    if fields.len() < 8 {
        return Err("DNS".into());
    }
    Ok([fields[1].parse()?, fields[2].parse()?, fields[7].parse()?])
}
pub fn curl() -> Command {
    let mut c = cmd(r"C:\Windows\System32\curl.exe");
    c.args([
        "-q",
        "--proto",
        "=https",
        "-fsSL",
        "--connect-timeout",
        "10",
        "--max-redirs",
        "4",
        "-A",
        "DeckManager-Windows",
    ]);
    c
}
fn release() -> R<(String, String, String)> {
    let data = curl()
        .args([
            "--max-time",
            "20",
            "https://api.github.com/repos/Cisco-Talos/clamav/releases/latest",
        ])
        .stdout(Stdio::piped())
        .output()?;
    let info: V = serde_json::from_slice(&data.stdout)?;
    let tag = s(&info, "tag_name");
    let version = tag.strip_prefix("clamav-").ok_or("ClamAV")?;
    parse(version)?;
    let filename = format!("{tag}.win.x64.zip");
    let url = format!("https://github.com/Cisco-Talos/clamav/releases/download/{tag}/{filename}");
    let asset = info["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|f| s(f, "browser_download_url") == url))
        .ok_or("Windows x64")?;
    let hash = s(asset, "digest")
        .strip_prefix("sha256:")
        .ok_or("SHA-256")?;
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("SHA-256".into());
    }
    Ok((version.to_owned(), url, hash.to_owned()))
}
pub fn check(online: bool) -> R<V> {
    let dir = folder()?;
    let db = ["main", "daily", "bytecode"].map(|n| db_version(&dir, n));
    let local = local_version(&dir, "clamscan.exe").ok();
    let fresh = local_version(&dir, "freshclam.exe").ok();
    let mut report = json!({"local":local,"fresh":fresh,"db":db,"online":online});
    if online && local.is_some() {
        let worker = thread::spawn(|| remote_db().ok());
        let remote = release().ok().map(|r| r.0);
        let definitions = worker.join().ok().flatten();
        report["latest"] = json!(remote);
        report["definitions"] = json!(definitions);
        report["upgrade"] = json!(remote.iter().any(|r| {
            [&local, &fresh]
                .iter()
                .any(|x| x.as_ref().and_then(|v| parse(v).ok()) < parse(r).ok())
        }));
        report["refresh"] = json!(definitions.is_some_and(|v| (0..3).any(|i| v[i] > db[i])));
    }
    Ok(report)
}
pub fn upgrade(expected: &str) -> R<String> {
    let (version, url, hash) = release()?;
    let dir = folder()?;
    if expected != version
        || [
            local_version(&dir, "clamscan.exe")?,
            local_version(&dir, "freshclam.exe")?,
        ]
        .iter()
        .all(|v| parse(v).ok() >= parse(&version).ok())
    {
        return Err("Verifique as atualizações novamente.".into());
    }
    let parent = dir.parent().unwrap();
    let tmp = stage(parent)?;
    let archive = tmp.0.join("package.zip");
    wait(
        curl()
            .args(["--max-time", "600", "-o"])
            .arg(&archive)
            .arg(url)
            .spawn()?,
    )?;
    if tools::digest(&archive)? != hash {
        return Err("SHA-256 inválido".into());
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
    let next = tmp.0.join("next");
    fs::create_dir(&next)?;
    for i in 0..zip.len() {
        guard()?;
        let mut f = zip.by_index(i)?;
        let relative = f.enclosed_name().ok_or("ZIP inválido")?;
        let name = relative.strip_prefix(format!("clamav-{version}.win.x64"))?;
        if f.is_dir()
            || f.is_symlink()
            || name.starts_with("database")
            || name == Path::new("freshclam.conf")
            || matches!(
                name.extension().and_then(|a| a.to_str()),
                Some("lib" | "pdb")
            )
        {
            continue;
        }
        let path = next.join(name);
        fs::create_dir_all(path.parent().ok_or("ZIP")?)?;
        std::io::copy(&mut f, &mut fs::File::create(path)?)?;
    }
    check_tree(&next)?;
    fs::copy(dir.join("freshclam.conf"), next.join("freshclam.conf"))?;
    for exe in ["clamscan.exe", "freshclam.exe"] {
        if local_version(&next, exe)? != version {
            return Err("Versão inválida".into());
        }
    }
    guard()?;
    swap(&dir, &next)?;
    Ok(format!("ClamAV + FreshClam {version}"))
}
fn swap(dir: &Path, next: &Path) -> R<()> {
    let old = dir.with_file_name(format!(
        "clamav-backup-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    fs::rename(dir, &old)?;
    if let Err(e) = fs::rename(next, dir) {
        fs::rename(&old, dir)?;
        return Err(e.into());
    }
    if let Err(e) = fs::rename(old.join("database"), dir.join("database")) {
        fs::rename(dir, next)?;
        fs::rename(&old, dir)?;
        return Err(e.into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_and_swap() -> R<()> {
        assert!(parse("1.10.2")? > parse("1.9.9")?);
        assert!(parse("1.1/bad").is_err());
        let tmp = stage(&std::env::temp_dir())?;
        let old = tmp.0.join("old");
        let next = tmp.0.join("next");
        fs::create_dir_all(old.join("database"))?;
        fs::write(old.join("database/test"), "saved")?;
        fs::create_dir_all(&next)?;
        fs::write(next.join("new"), "ok")?;
        swap(&old, &next)?;
        assert!(old.join("new").exists());
        assert!(old.join("database/test").exists());
        Ok(())
    }
}
