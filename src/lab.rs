use super::{
    BUSY, Proxy, R, SeqCst, V, cmd, fs, json, linked, pick, runtime, s, send, stage, tools,
};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

fn execute(exe: &Path, args: &[&str]) -> R<String> {
    let mut child = cmd(exe.to_str().ok_or("Caminho inválido")?)
        .args(args)
        .stdout(Stdio::piped())
        .spawn()?;
    let output = child.stdout.take().unwrap();
    let errors = child.stderr.take().unwrap();
    let reader = thread::spawn(move || {
        use std::io::Read;
        let mut data = Vec::new();
        output.take(2_000_000).read_to_end(&mut data).map(|_| data)
    });
    let err = thread::spawn(move || {
        use std::io::Read;
        let mut data = Vec::new();
        errors.take(8192).read_to_end(&mut data).map(|_| data)
    });
    let start = Instant::now();
    let code = loop {
        if let Some(code) = child.try_wait()? {
            break code;
        }
        if start.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Tempo limite excedido.".into());
        }
        thread::sleep(Duration::from_millis(40));
    };
    let data = reader.join().map_err(|_| "Leitura")??;
    let msg = err.join().map_err(|_| "Leitura")??;
    if !code.success() {
        return Err(format!(
            "{} · {}",
            exe.file_stem().unwrap().to_string_lossy(),
            String::from_utf8_lossy(&msg)
                .chars()
                .take(360)
                .collect::<String>()
        )
        .into());
    }
    Ok(String::from_utf8(data)?)
}
fn probe(path: &str) -> R<V> {
    let result = execute(
        Path::new(&runtime("ffprobe.exe")),
        &[
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm,avi,mp3,flac,wav,aac,ogg,mpegts,mpeg,asf,flv,ac3,aiff,opus,mov,mp4,m4a,3gp,3g2,mj2,matroska,webm",
            "-show_entries",
            "format=format_name,duration,size,bit_rate:stream=index,codec_type,codec_name,profile,width,height,avg_frame_rate,pix_fmt,sample_rate,channels,channel_layout,bit_rate,color_space,color_transfer,color_primaries,color_range,display_aspect_ratio,bits_per_raw_sample,sample_fmt:stream_disposition=attached_pic,default,forced:stream_tags=language,title",
            "-of",
            "json",
            "-i",
            path,
        ],
    )?;
    let data: V = serde_json::from_str(&result)?;
    if data["streams"].as_array().is_none_or(|a| a.is_empty()) {
        return Err("Sem faixas.".into());
    }
    Ok(data)
}
fn pdf(inputs: &[&str], v: &V) -> R<V> {
    let exe = tools::engines()?.join("qpdf/qpdf.exe");
    let first = Path::new(inputs[0]);
    let dest = if s(v, "dest").is_empty() {
        first.parent().ok_or("Destino")?
    } else {
        Path::new(s(v, "dest"))
    };
    let op = s(v, "op");
    if inputs.iter().any(|f| !f.to_lowercase().ends_with(".pdf"))
        || (op == "merge" && inputs.len() < 2)
        || (op != "merge" && inputs.len() != 1)
    {
        return Err("Seleção inválida.".into());
    }
    let dir = stage(dest)?;
    let out = dir.0.join("result.pdf");
    let mut args = match op {
        "merge" => {
            let mut a = vec!["--empty", "--pages"];
            for f in inputs {
                a.extend([*f, "1-z"])
            }
            a.push("--");
            a
        }
        "extract" => {
            let range = s(v, "range");
            if range.len() > 256
                || !regex::Regex::new(
                    r"^[1-9]\d{0,6}(-[1-9]\d{0,6})?(,[1-9]\d{0,6}(-[1-9]\d{0,6})?)*$",
                )?
                .is_match(range)
            {
                return Err("Exemplo: 1-3,5".into());
            }
            vec!["--empty", "--pages", inputs[0], range, "--"]
        }
        "rotate" => vec![
            inputs[0],
            match s(v, "angle") {
                "180" => "--rotate=+180",
                "270" => "--rotate=+270",
                _ => "--rotate=+90",
            },
        ],
        "optimize" => vec![
            inputs[0],
            "--object-streams=generate",
            "--recompress-flate",
            "--compression-level=9",
        ],
        _ => return Err("PDF".into()),
    };
    let name = out.to_str().ok_or("Destino")?;
    args.push(name);
    execute(&exe, &args)?;
    let pages = execute(&exe, &["--show-npages", name])?;
    let stem = first.file_stem().unwrap().to_string_lossy();
    for i in 1..10000 {
        let suffix = if i == 1 {
            String::new()
        } else {
            format!(" ({i})")
        };
        let path = dest.join(format!("{stem} - {op}{suffix}.pdf"));
        if path.try_exists()? {
            continue;
        }
        let file = fs::File::create_new(&path)?;
        let mut file = file;
        let copied = std::io::copy(&mut fs::File::open(&out)?, &mut file)
            .and_then(|n| file.sync_all().map(|_| n));
        drop(file);
        if copied.is_err() {
            let _ = fs::remove_file(&path);
        }
        return Ok(json!({"path":path,"pages":pages.trim(),"size":copied?}));
    }
    Err("Destino".into())
}
fn run(v: &V) -> R<V> {
    let files = v["files"].as_array().ok_or("Arquivos")?;
    if files.is_empty() || files.len() > 100 {
        return Err("1–100".into());
    }
    let mut inputs = vec![];
    for file in files {
        let f = file.as_str().ok_or("Arquivo")?;
        let path = Path::new(f);
        if s(v,"tool") == "pdf" && (!path.is_absolute() || linked(path) || !path.is_file()) {
            return Err("Arquivo inválido.".into());
        }
        inputs.push(f);
    }
    if s(v, "tool") == "pdf" {
        pdf(&inputs, v)
    } else {
        let mut rows = vec![];
        for f in inputs {
            let path = Path::new(f);
            if !path.is_absolute() || linked(path) || !path.is_file() {
                rows.push(json!({"path":f,"error":"Arquivo inválido."}));
                continue;
            }
            rows.push(match probe(f) {
                Ok(data) => json!({"path":f,"data":data}),
                Err(e) => json!({"path":f,"error":e.to_string()}),
            })
        }
        Ok(json!(rows))
    }
}
pub fn handle(v: &V, p: &Proxy) {
    let result = if s(v, "action") == "labPick" {
        let dest = v["folder"] == true;
        pick(if dest { "folder" } else { "files" })
            .map(|paths: Vec<PathBuf>| json!({"picked":paths,"folder":dest}))
    } else if BUSY.swap(true, SeqCst) {
        Err("Aguarde a tarefa atual.".into())
    } else {
        let r = run(v).map(|data| json!({"result":data}));
        BUSY.store(false, SeqCst);
        r
    };
    send(
        p,
        json!({"lab":result.unwrap_or_else(|e|json!({"error":e.to_string()}))}),
    )
}
#[test]
fn workflow() -> R<()> {
    let dir = stage(&std::env::temp_dir())?;
    let q = tools::engines()?.join("qpdf/qpdf.exe");
    let original = dir.0.join("ação.pdf");
    let f = original.to_str().unwrap();
    let mut doc = String::from("%PDF-1.4\n");
    let mut offsets = vec![];
    for (n, obj) in [
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Count 1/Kids[3 0 R]>>",
        "<</Type/Page/Parent 2 0 R/Resources<<>>/MediaBox[0 0 100 100]>>",
    ]
    .iter()
    .enumerate()
    {
        offsets.push(doc.len());
        doc += &format!("{} 0 obj\n{}\nendobj\n", n + 1, obj)
    }
    let x = doc.len();
    doc += "xref\n0 4\n0000000000 65535 f \n";
    for pos in offsets {
        doc += &format!("{pos:010} 00000 n \n")
    }
    doc += &format!("trailer\n<</Size 4/Root 1 0 R>>\nstartxref\n{x}\n%%EOF\n");
    fs::write(f, &doc)?;
    let merged = pdf(&[f, f], &json!({"op":"merge"}))?;
    assert_eq!(merged["pages"], "2");
    for op in ["extract", "rotate", "optimize"] {
        let r = pdf(&[s(&merged, "path")], &json!({"op":op,"range":"2"}))?;
        execute(&q, &["--check", s(&r, "path")])?;
        assert_eq!(r["pages"], if op == "extract" { "1" } else { "2" });
    }
    assert!(pdf(&[f], &json!({"op":"extract","range":"9"})).is_err());
    assert_eq!(fs::read_to_string(f)?, doc);
    let video = dir.0.join("test.mp4");
    let name = video.to_str().unwrap();
    execute(
        Path::new(&runtime("ffmpeg.exe")),
        &[
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=size=320x240:duration=1",
            "-f",
            "lavfi",
            "-i",
            "sine=duration=1",
            "-c:v",
            "mpeg4",
            name,
        ],
    )?;
    assert_eq!(probe(name)?["streams"].as_array().unwrap().len(), 2);
    Ok(())
}

