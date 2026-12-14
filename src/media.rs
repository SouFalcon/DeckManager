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
            "mka" => "audio/x-matroska",
            "ape"|"ac3"|"dts"|"amr"|"alac"|"vob"|"mxf"|"mts"|"asf"|"divx"|"rmvb"|"m4b" => "application/octet-stream",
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
fn encode(exe: &Path, path: &Path, request:&V, out: &Path, progress:Option<&Proxy>) -> R<PathBuf> {
    let (ext,args)=handbrake::options(request)?;
    if tools::digest(exe)? != EXE_SHA {
        return Err("SHA-256 inválido".into());
    }
    if !out.is_absolute() || !out.is_dir() || linked(out) {
        return Err("Destino inválido".into());
    }
    let tmp = stage(out)?;
    let file = tmp.0.join(format!("video.{ext}"));
    let mut child=cmd(exe.to_str().ok_or("HandBrakeCLI")?)
        .arg("-i").arg(path).arg("-o").arg(&file).args(args)
        .stdout(Stdio::piped()).spawn()?;
    let stdout=child.stdout.take().unwrap();
    let proxy=progress.cloned();
    let reader=thread::spawn(move || {
        use std::io::BufRead;
        let mut last=String::new();
        for line in std::io::BufReader::new(stdout).split(b'\r').map_while(Result::ok){
            let text=String::from_utf8_lossy(&line);
            if let Some((before,_))=text.split_once('%'){
                if let Some((task,value))=before.rsplit_once(','){
                    if let (Some(p),Ok(n))=(&proxy,value.trim().parse::<f32>()){
                        let percent=n.clamp(0.,100.) as u32;
                        let part=task.split("task ").last().unwrap_or("").trim();
                        let label=format!("{part}-{percent}");
                        if label!=last{
                            send(p,json!({"hbProgress":{"percent":percent,"part":part}}));
                            last=label;
                        }
                    }
                }
            }
        }
    });
    let result=wait(child);
    let _=reader.join();
    result?;
    guard()?;
    if file.metadata()?.len() == 0 {
        return Err("Vídeo vazio".into());
    }
    let stem = path.file_stem().ok_or("Nome inválido")?.to_string_lossy();
    for n in 0..10000 {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!(" ({n})")
        };
        let target = out.join(format!("{stem} - HandBrake{suffix}.{ext}"));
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
static CACHE: LazyLock<Mutex<HashMap<u64,Stage>>> = LazyLock::new(Default::default);
pub fn clear_cache(){ CACHE.lock().unwrap().clear() }

fn probe(path:&Path)->R<V>{
    let out=cmd(&runtime("ffprobe.exe")).args(["-v","error","-protocol_whitelist","file,pipe","-show_entries","format=format_name,duration,bit_rate:stream=index,codec_type,codec_name,width,height,channels,sample_rate,avg_frame_rate","-of","json","-i"]).arg(path).stdout(Stdio::piped()).output()?;
    if !out.status.success(){return Err("probe".into())}
    Ok(serde_json::from_slice(&out.stdout)?)
}
fn compatible(path:&Path,audio:bool,channel:u64)->R<u64>{
    let tmp=stage(&std::env::temp_dir())?;
    let file=tmp.0.join(if audio{"sound.m4a"}else{"movie.mp4"});
    let mut c=cmd(&runtime("ffmpeg.exe"));
    c.args(["-nostdin","-v","error","-protocol_whitelist","file,pipe","-i"]).arg(path);
    if audio{c.arg("-vn");}else{
        c.args(["-map","0:V:0?","-vf","scale=trunc(iw/2)*2:trunc(ih/2)*2","-c:v","libx264","-preset","veryfast","-crf","20","-pix_fmt","yuv420p"]);
    }
    c.args(["-map",&format!("0:a:{channel}{}",if channel==0&&!audio{"?"}else{""}),"-c:a","aac","-b:a","192k","-ac","2","-movflags","+faststart"]).arg(&file);
    wait(c.spawn()?)?;
    let id=register(&file).ok_or("cache")?;
    CACHE.lock().unwrap().insert(id,tmp);
    Ok(id)
}
fn youtube(key:&str,audio:bool)->R<String>{
    if key.len()!=11||!key.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_'){return Err("id".into())}
    let exe=tools::engines()?.join("yt-dlp.exe");
    let filter=if audio{"ba[protocol=https]/b[protocol=https]"}else{"b[protocol=https][ext=mp4]/b[protocol=https]"};
    let out=cmd(exe.to_str().ok_or("yt-dlp")?).args(["--ignore-config","--no-plugin-dirs","--no-playlist","--no-cache-dir","--js-runtimes",&format!("node:{}",runtime("node.exe")),"--socket-timeout","12","--retries","1","-g","-f",filter,"--",&format!("https://www.youtube.com/watch?v={key}")]).stdout(Stdio::piped()).output()?;
    if !out.status.success(){return Err("stream".into())}
    let url=url::Url::parse(std::str::from_utf8(&out.stdout)?.trim())?;
    if url.scheme()!="https"||!url.host_str().is_some_and(|h|h.ends_with(".googlevideo.com")){return Err("stream".into())}
    Ok(url.to_string())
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
                CACHE.lock().unwrap().remove(&id);
            }
        }
        return Ok(());
    }
    let id = v["id"].as_u64().unwrap_or_default();
    if matches!(op,"probe"|"compat"|"youtube"){
        let work=||->R<V>{
            if op=="youtube"{return Ok(json!(youtube(s(v,"key"),v["audio"]==true)?))}
            let path=lookup(id).ok_or("file")?;
            if op=="probe"{return probe(&path)}
            if BUSY.swap(true,SeqCst){return Err("busy".into())}
            STOP.store(false,SeqCst);
            let result=compatible(&path,v["audio"]==true,v["channel"].as_u64().unwrap_or(0));
            BUSY.store(false,SeqCst);
            Ok(json!(result?))
        };
        let result=work().ok();
        send(p,json!({"mediaEvent":{"op":op,"serial":v["serial"],"data":result}}));
        return Ok(())
    }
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
                    return Ok(encode(&component()?.join(CLI), &file, v, out,Some(p))?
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
    fn player_link_validation(){assert!(youtube("../bad-link",false).is_err());}
    #[test]
    #[ignore]
    fn player_compatibility()->R<()>{
        let file=PathBuf::from(std::env::var("DM_TEST_MEDIA")?);
        assert!(probe(&file)?["streams"].as_array().unwrap().len()>=2);
        for audio in [false,true]{
            let key=compatible(&file,audio,0)?;
            let info=probe(&lookup(key).unwrap())?;
            assert_eq!(info["streams"][0]["codec_name"],if audio{"aac"}else{"h264"});
            CACHE.lock().unwrap().remove(&key);
        }
        Ok(())
    }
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
        let out = encode(&dir.join(CLI), &src, &json!({"preset":"Fast 720p30"}), &tmp.0,None)?;
        assert_eq!(&fs::read(out)?[4..8], b"ftyp");
        let mut req=json!({"preset":"custom","hb":{
            "format":"mp4","video":"x264","speed":"fast","control":"quality","quality":22,
            "height":"720","fps":"24","cfr":true,"crop":"none","angle":"0","noise":"light",
            "web":true,"chapters":true,"audio":"1","codec":"av_aac","mix":"stereo","ab":"160","sub":"none"
        }});
        for (format,video,audio,expected) in [
            ("mp4","x264","av_aac","h264"),("mkv","x265","opus","hevc"),
            ("webm","VP9","opus","vp9"),("webm","svt_av1","opus","av1")
        ]{
            req["hb"]["format"]=json!(format);
            req["hb"]["video"]=json!(video);
            req["hb"]["codec"]=json!(audio);
            let dest=encode(&dir.join(CLI), &src,&req,&tmp.0,None)?;
            assert_eq!(dest.extension().unwrap(),format);
            let probe=cmd("engines/runtime/ffprobe.exe").args(["-v","error","-show_entries","stream=codec_name","-of","csv=p=0"]).arg(&dest).stdout(Stdio::piped()).output()?;
            assert!(String::from_utf8_lossy(&probe.stdout).contains(expected));
        }
        req["hb"]["video"]=json!("x264");
        assert!(handbrake::options(&req).is_err());
        req["hb"]["format"]=json!("mkv");
        req["hb"]["control"]=json!("bitrate");
        req["hb"]["kbps"]=json!(600);
        req["hb"]["twoPass"]=json!(true);
        req["hb"]["audio"]=json!("none");
        req["hb"]["angle"]=json!("90");
        req["hb"]["gray"]=json!(true);
        req["hb"]["decomb"]=json!(true);
        encode(&dir.join(CLI), &src,&req,&tmp.0,None)?;
        req["hb"]["kbps"]=json!(0);
        assert!(handbrake::options(&req).is_err());
        assert!(handbrake::options(&json!({"preset":"--help"})).is_err());
        Ok(())
    }
}
