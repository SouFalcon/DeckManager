use super::*;
use std::collections::HashMap;
use std::io::{Seek, SeekFrom};
use std::sync::{LazyLock, Mutex, atomic::AtomicU64};

static IDS: AtomicU64 = AtomicU64::new(1);
static FILES: LazyLock<Mutex<HashMap<u64, PathBuf>>> = LazyLock::new(Default::default);
fn mime(path: &Path) -> Option<&'static str> {
    Some(
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "mp4" | "m4v" => "video/mp4",
            "mov" => "video/quicktime",
            "webm" => "video/webm",
            "mkv" => "video/x-matroska",
            "avi" => "video/x-msvideo",
            "wmv" => "video/x-ms-wmv",
            "mpeg" | "mpg" => "video/mpeg",
            "ts" | "m2ts" => "video/mp2t",
            "flv" => "video/x-flv",
            "ogv" => "video/ogg",
            "3gp" => "video/3gpp",
            "mp3" => "audio/mpeg",
            "m4a" => "audio/mp4",
            "wav" => "audio/wav",
            "flac" => "audio/flac",
            "aac" => "audio/aac",
            "ogg" | "opus" | "oga" => "audio/ogg",
            "wma" => "audio/x-ms-wma",
            "aiff" => "audio/aiff",
            _ => return None,
        },
    )
}
pub fn register(path: &Path) -> Option<u64> {
    mime(path)?;
    if !path.is_absolute() || linked(path) || !path.is_file() {
        return None;
    }
    let id = IDS.fetch_add(1, SeqCst);
    FILES.lock().ok()?.insert(id, path.to_owned());
    Some(id)
}
fn lookup(id: u64) -> Option<PathBuf> {
    let p = FILES.lock().ok()?.get(&id)?.clone();
    (!linked(&p) && p.is_file()).then_some(p)
}
fn read_chunk(id: u64, range: Option<&str>) -> Option<wry::http::Response<Vec<u8>>> {
    let path = lookup(id)?;
    let mut f = fs::File::open(&path).ok()?;
    let size = f.metadata().ok()?.len();
    let (a, b) = range
        .unwrap_or("bytes=0-")
        .strip_prefix("bytes=")?
        .split_once('-')?;
    let start = if a.is_empty() {
        size.saturating_sub(b.parse().ok()?)
    } else {
        a.parse().ok()?
    };
    let mut end = size.checked_sub(1)?.min(start.saturating_add(2097151));
    if !a.is_empty() && !b.is_empty() {
        end = end.min(b.parse().ok()?)
    }
    if start > end {
        return None;
    }
    f.seek(SeekFrom::Start(start)).ok()?;
    let len = end - start + 1;
    let mut data = vec![0; len as usize];
    f.read_exact(&mut data).ok()?;
    let mut res = wry::http::Response::builder()
        .header("Content-Type", mime(&path)?)
        .header("Accept-Ranges", "bytes")
        .header("Content-Length", len)
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff");
    if range.is_some() || len < size {
        res = res
            .status(206)
            .header("Content-Range", format!("bytes {start}-{end}/{size}"))
    }
    res.body(data).ok()
}
pub fn serve(req: wry::http::Request<Vec<u8>>, res: wry::RequestAsyncResponder) {
    thread::spawn(move || {
        let part = req
            .uri()
            .path()
            .strip_prefix('/')
            .and_then(|x| x.parse().ok())
            .and_then(|i| read_chunk(i, req.headers().get("range").and_then(|v| v.to_str().ok())));
        res.respond(part.unwrap_or_else(|| {
            wry::http::Response::builder()
                .status(416)
                .body(vec![])
                .unwrap()
        }));
    });
}

const ZIP_SHA: &str = "80bfe8d5f5d11cc3ef76b834add3ed4e82dee6523ffeb435c283f88b1a21f09d";
const EXE_SHA: &str = "9664c09dd5c5b5a52fd6e2849366b3c86c221b4f63bd8eacec73a3c95bb647ec";
const CLI: &str = "HandBrakeCLI.exe";
fn component() -> R<PathBuf> {
    Ok(studio::root()?.join("engines/handbrake/1.11.2"))
}
fn unpack(archive: &Path, dest: &Path) -> R<()> {
    if tools::digest(archive)? != ZIP_SHA {
        return Err("SHA-256 inválido".into());
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
    fs::create_dir(dest)?;
    for item in [
        CLI,
        "doc/LICENSE",
        "doc/COPYING",
        "doc/AUTHORS.markdown",
        "doc/README.markdown",
    ] {
        let mut f = zip.by_name(item)?;
        std::io::copy(
            &mut f,
            &mut fs::File::create_new(dest.join(Path::new(item).file_name().unwrap()))?,
        )?;
    }
    if tools::digest(&dest.join(CLI))? != EXE_SHA {
        return Err("SHA-256 inválido".into());
    }
    Ok(())
}
fn install() -> R<()> {
    let dest = component()?;
    let parent = dest.parent().unwrap();
    fs::create_dir_all(parent)?;
    if linked(parent) || dest.exists() {
        return Err("Confira a pasta do HandBrakeCLI.".into());
    }
    let tmp = stage(parent)?;
    let archive = tmp.0.join("cli.zip");
    wait(updates::curl().args(["--max-time","300","--max-filesize","30000000","-o"]).arg(&archive)
        .arg("https://github.com/HandBrake/HandBrake/releases/download/1.11.2/HandBrakeCLI-1.11.2-win-x86_64.zip").spawn()?)?;
    let next = tmp.0.join("component");
    unpack(&archive, &next)?;
    fs::rename(next, dest)?;
    Ok(())
}
fn encode(exe: &Path, path: &Path, preset: &str, out: &Path) -> R<PathBuf> {
    if !matches!(
        preset,
        "Fast 1080p30" | "Fast 720p30" | "HQ 1080p30 Surround"
    ) {
        return Err("Preset".into());
    }
    if tools::digest(exe)? != EXE_SHA {
        return Err("SHA-256 inválido".into());
    }
    if !out.is_absolute() || !out.is_dir() || linked(out) {
        return Err("Destino inválido".into());
    }
    let tmp = stage(out)?;
    let file = tmp.0.join("video.mp4");
    wait(
        cmd(exe.to_str().ok_or("HandBrakeCLI")?)
            .arg("-i")
            .arg(path)
            .arg("-o")
            .arg(&file)
            .arg("-Z")
            .arg(preset)
            .spawn()?,
    )?;
    guard()?;
    if file.metadata()?.len() == 0 {
        return Err("MP4 vazio".into());
    }
    let stem = path.file_stem().ok_or("Nome inválido")?.to_string_lossy();
    for n in 0..10000 {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!(" ({n})")
        };
        let target = out.join(format!("{stem} - HandBrake{suffix}.mp4"));
        // Exclusive destination creation also protects files created during encoding.
        match fs::hard_link(&file, &target) {
            Ok(()) => return Ok(target),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                let mut src = fs::File::open(&file)?;
                let mut dst = match fs::File::create_new(&target) {
                    Ok(d) => d,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.into()),
                };
                if let Err(e) = std::io::copy(&mut src, &mut dst) {
                    drop(dst);
                    let _ = fs::remove_file(&target);
                    return Err(e.into());
                }
                return Ok(target);
            }
        }
    }
    Err("Destino ocupado".into())
}
fn launch(app: &str, path: &Path) -> R<()> {
    let exe = match app {
        "vlc" => r"C:\Program Files\VideoLAN\VLC\vlc.exe",
        "gui" => r"C:\Program Files\HandBrake\HandBrake.exe",
        _ => return Err("Player".into()),
    };
    Command::new(exe).arg(path).spawn()?;
    Ok(())
}
pub fn handle(v: &V, p: &Proxy) -> R<()> {
    let op = s(v, "op");
    if op == "forget" {
        if let Ok(mut map) = FILES.lock() {
            for id in v["ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(V::as_u64)
            {
                map.remove(&id);
            }
        }
        return Ok(());
    }
    let id = v["id"].as_u64().unwrap_or_default();
    let task = || -> R<String> {
        match op {
            "install" => install()?,
            "state" => {}
            _ => {
                let file = lookup(id).ok_or("Selecione um arquivo.")?;
                if op == "encode" {
                    let out = if s(v, "dest").is_empty() {
                        file.parent().unwrap()
                    } else {
                        Path::new(s(v, "dest"))
                    };
                    return Ok(encode(&component()?.join(CLI), &file, s(v, "preset"), out)?
                        .display()
                        .to_string());
                }
                launch(op, &file)?;
            }
        }
        Ok(String::new())
    };
    let owns = matches!(op, "install" | "encode");
    if owns {
        if BUSY.swap(true, SeqCst) {
            send(p, json!({"mediaEvent":{"error":"Ocupado"}}));
            return Ok(());
        }
        STOP.store(false, SeqCst)
    }
    let result = task();
    if owns {
        BUSY.store(false, SeqCst)
    }
    send(
        p,
        json!({"mediaEvent":{"op":op,"cli":component()?.join(CLI).is_file(),
        "gui":Path::new(r"C:\Program Files\HandBrake\HandBrake.exe").is_file(),
        "vlc":Path::new(r"C:\Program Files\VideoLAN\VLC\vlc.exe").is_file(),
        "output":result.as_ref().ok().cloned(),"error":result.err().map(|e|e.to_string())}}),
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() -> R<()> {
        let tmp = stage(&std::env::temp_dir())?;
        let path = tmp.0.join("clip.mp4");
        fs::write(&path, b"0123456789")?;
        let i = register(&path).unwrap();
        assert_eq!(read_chunk(i, Some("bytes=2-5")).unwrap().body(), b"2345");
        assert_eq!(read_chunk(i, Some("bytes=-3")).unwrap().body(), b"789");
        assert!(read_chunk(i, Some("bytes=10-")).is_none());
        Ok(())
    }
    #[test]
    #[ignore = "Uses a local copy of the official CLI archive"]
    fn handbrake() -> R<()> {
        let tmp = stage(&std::env::temp_dir())?;
        let dir = tmp.0.join("hb");
        unpack(Path::new("target/handbrake-test.zip"), &dir)?;
        let src = Path::new(&std::env::var("DM_TEST_MEDIA")?).canonicalize()?;
        let out = encode(&dir.join(CLI), &src, "Fast 720p30", &tmp.0)?;
        assert_eq!(&fs::read(out)?[4..8], b"ftyp");
        Ok(())
    }
}
