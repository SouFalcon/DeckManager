use super::*;
use sha2::{Digest, Sha256};
use std::io::BufRead;

pub fn engines() -> R<PathBuf> {
    let root = std::env::current_exe()?
        .parent()
        .ok_or("Pasta ausente")?
        .join("engines");
    if root.is_dir() {
        return Ok(root);
    }
    #[cfg(test)]
    return Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("engines"));
    #[cfg(not(test))]
    Err("Mantenha a pasta engines ao lado de DeckManager.exe".into())
}
pub fn image_percent(line:&str)->Option<u8>{
    let n=line.trim().strip_suffix('%')?.replace(',',".").parse::<f64>().ok()?;
    (0.0..=100.0).contains(&n).then(||(n.floor() as u8).min(99))
}
#[test]
fn image_progress(){
    assert_eq!(image_percent("85,71%"),Some(85));
    assert_eq!(image_percent("98.6%"),Some(98));
    assert_eq!(image_percent("100%"),Some(99));
    assert_eq!(image_percent("GPU 0"),None);
}
pub fn upscale(src: &Path, target: &Path, v: &V,p:Option<&Proxy>) -> R<()> {
    let model = s(v, "model");
    let scale = s(v, "scale");
    if !matches!(
        model,
        "upscayl-lite-4x"
            | "upscayl-standard-4x"
            | "digital-art-4x"
            | "ultrasharp-4x"
            | "high-fidelity-4x"
            | "remacri-4x"
            | "ultramix-balanced-4x"
    ) || !matches!(scale, "1" | "2" | "3" | "4")
        || !matches!(s(v, "fmt"), "png" | "webp" | "jpg")
    {
        return Err("Configuração de imagem inválida".into());
    }
    let dir = engines()?;
    let mut c = cmd(dir
        .join("bin/upscayl-bin.exe")
        .to_str()
        .ok_or("Motor inválido")?);
    c.arg("-i")
        .arg(src)
        .arg("-o")
        .arg(target)
        .arg("-m")
        .arg(dir.join("models"))
        .args(["-n", model, "-s", scale, "-z", "4", "-f", s(v, "fmt")]);
    wait_output(c.spawn()?,||{},p.cloned())?;
    if !target.is_file() || target.metadata()?.len() == 0 {
        return Err("Upscayl não produziu a imagem. Confira o formato e a GPU.".into());
    }
    Ok(())
}
pub fn digest(path: &Path) -> R<String> {
    let mut hash = Sha256::new();
    let mut file = fs::File::open(path)?;
    let mut buf = vec![0; 262144];
    loop {
        guard()?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
pub fn scan(path: &Path, p: Option<&Proxy>) -> R<String> {
    if !path.is_absolute() || linked(path) {
        return Err("Origem inválida".into());
    }
    let name = path.file_name().ok_or("Nome inválido")?.to_string_lossy();
    if path.is_file() {
        let hash = digest(path)?;
        if let Some(p) = p {
            send(p, json!({"hash":hash,"file":name}));
        }
    }
    if let Some(p)=p.filter(|_| path.is_dir()){
        let mut batch=Vec::new();
        for entry in walkdir::WalkDir::new(path).follow_links(false).into_iter().filter_entry(|e| !linked(e.path())){
            guard()?;
            let Ok(entry)=entry else {continue};
            if !entry.file_type().is_file(){continue}
            let file=entry.path();
            let hash=digest(file).ok();
            batch.push(json!({"file":file.strip_prefix(path).unwrap_or(file),"hash":hash}));
            if batch.len()==64{send(p,json!({"scanFiles":batch}));batch.clear();}
        }
        if !batch.is_empty(){send(p,json!({"scanFiles":batch}));}
    }
    guard()?;
    let dir = engines()?.join("clamav");
    if path.is_file() && path.metadata()?.len() > 2000 * 1024 * 1024 {
        return Err(
            "Análise incompleta. O arquivo excede o limite de 2.000 MiB desta configuração.".into(),
        );
    }
    let mut child = cmd(dir
        .join("clamscan.exe")
        .to_str()
        .ok_or("Caminho inválido")?)
    .current_dir(&dir)
    .arg(format!("--database={}", dir.join("database").display()))
    .arg(format!("--cvdcertsdir={}", dir.join("certs").display()))
    .args([
        "--recursive",
        "--infected",
        "--stdout",
        "--alert-encrypted",
        "--alert-exceeds-max",
        "--max-filesize=2000M",
        "--max-scansize=4000M",
        "--max-scantime=0",
    ])
    .arg(path)
    .stdout(Stdio::piped())
    .spawn()?;
    let pipe = child.stdout.take().unwrap();
    let output = thread::spawn(move || {
        let mut lines = String::new();
        let _ = pipe.take(1_048_576).read_to_string(&mut lines);
        lines
    });
    let result = wait(child);
    let summary = output.join().unwrap_or_default();
    guard()?;
    if let Some(line) = summary.lines().find(|line| {
        line.ends_with(" FOUND")
            && !line.contains("Heuristics.Limits.Exceeded")
            && !line.contains("Heuristics.Encrypted")
    }) {
        return Err(format!("Alerta do ClamAV · {line}").into());
    }
    if summary.contains(" FOUND") {
        return Err(
            "Análise incompleta. Conteúdo criptografado ou limite de análise atingido.".into(),
        );
    }
    if result.is_err()
        || summary.contains(" ERROR")
        || summary.contains("Total errors:")
        || !summary.contains("Infected files: 0")
        || summary.contains("Scanned files: 0")
    {
        return Err(
            "ClamAV não confirmou a análise. Verifique a leitura dos arquivos e atualize as bases."
                .into(),
        );
    }
    Ok(format!("{name} · ClamAV não indicou ameaças"))
}
pub fn update() -> R<String> {
    let dir = engines()?.join("clamav");
    let child = cmd(dir
        .join("freshclam.exe")
        .to_str()
        .ok_or("Caminho inválido")?)
    .current_dir(&dir)
    .arg("--config-file=freshclam.conf")
    .arg(format!("--datadir={}", dir.join("database").display()))
    .arg("--quiet")
    .spawn()?;
    wait(child)?;
    Ok("Bases do ClamAV atualizadas".into())
}
pub fn external(v: &V) -> R<()> {
    let hash = s(v, "hash");
    let url = match s(v, "site") {
        "report" if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => {
            format!("https://www.virustotal.com/gui/file/{hash}")
        }
        "handbrake"=>"https://handbrake.fr/".into(),
        "hbsource"=>"https://github.com/HandBrake/HandBrake/tree/1.11.2".into(),
        "youtube"=>"https://www.youtube.com/".into(),
        "spotify"=>"https://open.spotify.com/".into(),
        "github"=>"https://github.com/SouFalcon/DeckManager".into(),
        "vlc"=>"https://www.videolan.org/vlc/".into(),
        "artcraft"=>"https://getartcraft.com/".into(),
        "vt" => "https://www.virustotal.com/gui/home/upload".into(),
        "jotti" => "https://virusscan.jotti.org/en-US".into(),
        _ => return Err("Serviço inválido".into()),
    };
    cmd(r"C:\Windows\explorer.exe").arg(url).spawn()?;
    Ok(())
}
pub fn download(input: &str, dest: &Path, v: &V) -> R<String> {
    let url = url::Url::parse(input).map_err(|_| "Link inválido")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Use um link HTTP ou HTTPS sem credenciais.".into());
    }
    let format = s(v, "downloadFormat");
    let height = s(v, "height");
    if !matches!(
        height,
        "360" | "480" | "720" | "1080" | "1440" | "2160" | "best"
    ) {
        return Err("Resolução inválida".into());
    }
    let temp = stage(dest)?;
    let exe = engines()?.join("yt-dlp.exe");
    let mut c = cmd(exe.to_str().ok_or("Motor de download inválido")?);
    c.arg("--ffmpeg-location").arg(engines()?.join("runtime"));
    c.current_dir(&temp.0).args([
        "--ignore-config",
        "--no-plugin-dirs",
        "--no-playlist",
        "--no-overwrites",
        "--windows-filenames",
        "--no-cache-dir",
        "--js-runtimes",
        &format!("node:{}", runtime("node.exe")),
        "--socket-timeout",
        "20",
        "--retries",
        "2",
        "--newline",
        "--progress",
        "--progress-template",
        "download:dm:%(progress._percent_str)s",
        "--no-colors",
        "-o",
        "%(title).120B [%(id).40B].%(ext)s",
    ]);
    match format {
        "mp3" | "wav" | "m4a" | "flac" | "opus" => {
            c.args([
                "-f",
                "ba/b",
                "-x",
                "--audio-format",
                format,
                "--audio-quality",
                "0",
            ]);
        }
        "mp4" | "mkv" | "webm" | "auto" => {
            let cap = if height == "best" {
                String::new()
            } else {
                format!("[height<=?{height}]")
            };
            c.args(["-f", &format!("bv{cap}+ba/b{cap}")]);
            if format != "auto" {
                c.args(["--merge-output-format", format, "--recode-video", format]);
            }
            if format == "mp4" {
                c.args(["-S", "vcodec:h264,acodec:aac"]);
            }
            if format == "webm" {
                c.args(["-S", "vcodec:vp9,acodec:opus"]);
            }
        }
        _ => return Err("Formato inválido".into()),
    }
    guard()?;
    let mut child = c
        .arg("--")
        .arg(url.as_str())
        .stdout(Stdio::piped())
        .spawn()?;
    let pipe = child.stdout.take().unwrap();
    let progress = thread::spawn(move || {
        for line in std::io::BufReader::new(pipe).lines().map_while(Result::ok) {
            if let Some(t) = line.strip_prefix("dm:") {
                if let Ok(n) = t.trim().trim_end_matches('%').parse::<f64>() {
                    if let Some(ui) = UI.get() {
                        send(ui, json!({"percent":n.round()}));
                    }
                }
            }
        }
    });
    let res = wait(child);
    let _ = progress.join();
    res?;
    guard()?;
    let mut files = fs::read_dir(&temp.0)?
        .flatten()
        .map(|e| e.path())
        .filter(|f| {
            f.is_file()
                && !linked(f)
                && !matches!(
                    f.extension().and_then(|e| e.to_str()),
                    Some("part" | "ytdl" | "tmp")
                )
        })
        .collect::<Vec<_>>();
    if files.len() != 1 {
        return Err(
            "Este link não retornou uma única mídia. Use o link de um vídeo ou áudio.".into(),
        );
    }
    let file = files.pop().unwrap();
    if file.metadata()?.len() == 0 {
        return Err("Download vazio".into());
    }
    if v["verify"] == true {
        if let Some(p) = UI.get() {
            send(p, json!({"checking":true}));
        }
        scan(&file, UI.get())?;
    }
    guard()?;
    let mut target = dest.join(file.file_name().unwrap());
    let mut i = 2;
    while target.exists() {
        target = dest.join(format!(
            "{} ({}).{}",
            file.file_stem().unwrap().to_string_lossy(),
            i,
            file.extension().unwrap_or_default().to_string_lossy()
        ));
        i += 1;
    }
    fs::rename(&file, &target)?;
    Ok(format!(
        "{}{}",
        target.file_name().unwrap().to_string_lossy(),
        if v["verify"] == true {
            " · ClamAV não indicou ameaças"
        } else {
            ""
        }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integrated() -> R<()> {
        let tmp = stage(&std::env::temp_dir())?;
        let image = fs::canonicalize("logo.png")?;
        let dest = &tmp.0;
        let v =
            json!({"mode":"upscale","dest":dest,"fmt":"png","model":"upscayl-lite-4x","scale":"2"});
        work(image.to_str().unwrap(), &v, None)?;
        let b = fs::read(dest.join("logo-2x.png"))?;
        assert_eq!(u32::from_be_bytes(b[16..20].try_into()?), 192);
        scan(&image, None)?;
        assert_eq!(digest(&image)?.len(), 64);
        let video = dest.join("clip.mp4");
        wait(
            cmd(&runtime("ffmpeg.exe"))
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=red:size=160x90:rate=5",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=400",
                    "-t",
                    "1",
                    "-c:v",
                    "libx264",
                    "-c:a",
                    "aac",
                ])
                .arg(&video)
                .spawn()?,
        )?;
        let body = fs::read(&video)?;
        let server = std::net::TcpListener::bind("127.0.0.1:0")?;
        let link = format!("http://{}/clip.mp4", server.local_addr()?);
        thread::spawn(move || {
            for mut client in server.incoming().flatten() {
                let mut buf = [0; 4096];
                let _ = client.read(&mut buf);
                let _ = write!(
                    client,
                    "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = client.write_all(&body);
            }
        });
        for fmt in ["mp4", "mp3"] {
            let v = json!({"mode":"download","dest":dest,"downloadFormat":fmt,"height":"1080","verify":true});
            let result = work(&link, &v, None)?;
            assert!(result.contains(&format!(".{fmt}")));
        }
        Ok(())
    }
}
