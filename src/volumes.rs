use super::{Proxy, R, V, guard, json, linked, s, send};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};

pub const EXCLUDES: [&str; 7] = [
    ".env",
    ".env.*",
    "*.pem",
    "*.pfx",
    "id_rsa",
    "id_ed25519",
    "credentials.json",
];
pub static PREVIEW: AtomicU64 = AtomicU64::new(0);

fn excluded(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    EXCLUDES.iter().any(
        |pattern| match (pattern.strip_prefix('*'), pattern.strip_suffix('*')) {
            (Some(tail), _) => name.ends_with(tail),
            (_, Some(head)) => name.starts_with(head),
            _ => name == *pattern,
        },
    )
}

// Estimate content separately from container overhead. Read at most 2 MiB per package.
fn estimate(src: &Path, v: &V, token: u64) -> R<u64> {
    if !src.is_absolute() || linked(src) {
        return Err("Origem inválida".into());
    }
    let fmt = s(v, "fmt");
    let compress = matches!(fmt, "zip" | "7z") && s(v, "level") != "0";
    let level = match s(v, "level") {
        "1" => 1,
        "9" => 9,
        _ => 5,
    };
    // Retain only the largest entries so directory order cannot let tiny files
    // dominate the estimate. Weight each sampled ratio by its file size.
    let mut samples = std::collections::BinaryHeap::new();
    let mut buf = vec![0; 65536];
    let (mut original, mut sampled, mut encoded) = (0u64, 0u64, 0u64);
    let mut overhead: u64 = match fmt {
        "tar" => 1024,
        "wim" => 2048,
        "7z" => 96,
        _ => 22,
    };
    let entries = walkdir::WalkDir::new(src)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| v["private"] != true || !excluded(e.path()));
    for e in entries {
        if PREVIEW.load(SeqCst) != token {
            return Err("Cancelado".into());
        }
        let entry = e?;
        if linked(entry.path()) {
            return Err("Link não permitido".into());
        }
        let size = if entry.file_type().is_file() {
            entry.metadata()?.len()
        } else {
            0
        };
        let name = entry
            .path()
            .strip_prefix(src.parent().unwrap_or(src))?
            .as_os_str()
            .len() as u64;
        overhead += match fmt {
            "tar" => 512 + (512 - size % 512) % 512,
            "7z" => 32 + 2 * name,
            "wim" => 128 + 2 * name,
            _ => {
                76 + 2 * name
                    + if v["encrypted"] == true && size > 0 {
                        50
                    } else {
                        0
                    }
            }
        };
        original += size;
        if compress && size > 0 {
            samples.push(std::cmp::Reverse((size, entry.into_path())));
            if samples.len() > 32 {
                samples.pop();
            }
        }
    }
    let count_per_file = (32 / samples.len().max(1)).min(3) as u64;
    for std::cmp::Reverse((size, path)) in samples {
        if PREVIEW.load(SeqCst) != token {
            return Err("Cancelado".into());
        }
        if linked(&path) {
            return Err("Link não permitido".into());
        }
        let mut file = File::open(path)?;
        let count = size.div_ceil(buf.len() as u64).min(count_per_file);
        let mut compressed = 0;
        let len = size.min(buf.len() as u64);
        for i in 0..count {
            let offset = (size - len) * i / (count - 1).max(1);
            file.seek(SeekFrom::Start(offset))?;
            file.read_exact(&mut buf[..len as usize])?;
            let mut deflate = flate2::write::DeflateEncoder::new(
                std::io::sink(),
                flate2::Compression::new(level),
            );
            deflate.write_all(&buf[..len as usize])?;
            deflate.try_finish()?;
            compressed += deflate.total_out().min(len);
        }
        encoded += (size as u128 * compressed as u128 / (count * len) as u128) as u64;
        sampled += size;
    }
    let payload = if sampled == 0 {
        original
    } else {
        (original as u128 * encoded as u128 / sampled as u128) as u64
    };
    Ok(payload + overhead)
}

pub fn preview(v: &V, p: &Proxy, token: u64) {
    for input in v["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(V::as_str)
    {
        if token != PREVIEW.load(SeqCst) {
            break;
        }
        let size = estimate(Path::new(input), v, token).ok();
        if token == PREVIEW.load(SeqCst) {
            send(
                p,
                json!({"volumePreview":v["request"],"path":input,"size":size}),
            );
        }
    }
}

pub fn count(v: &V) -> R<u64> {
    match v.get("volumeCount").map(V::as_u64) {
        None | Some(Some(0)) => Ok(0),
        Some(Some(n @ 2..=999))
            if s(v, "mode") == "pack" && v["volumeBytes"].as_u64().unwrap_or(0) == 0 =>
        {
            Ok(n)
        }
        _ => Err("Quantidade de partes inválida.".into()),
    }
}

// Work backwards inside the private staging folder. After each part, reclaim its
// space in the original archive. Never truncate a user input.
pub fn divide(archive: &Path, count: u64, p: Option<&Proxy>) -> R<()> {
    let mut file = File::options().read(true).write(true).open(archive)?;
    let total = file.metadata()?.len();
    if !(2..=999).contains(&count) || total < count {
        return Err("O pacote é pequeno demais para essa quantidade de partes.".into());
    }
    let (block, extra) = (total / count, total % count);
    let part = |n: u64| {
        let mut name = archive.as_os_str().to_owned();
        name.push(format!(".{n:03}"));
        std::path::PathBuf::from(name)
    };
    let mut buf = vec![0; 1024 * 1024];
    let mut end = total;
    let mut percent = 0;
    for i in (1..count).rev() {
        let start = block * i + i.min(extra);
        file.seek(SeekFrom::Start(start))?;
        let mut output = File::create_new(part(i + 1))?;
        let mut remaining = end - start;
        while remaining > 0 {
            guard()?;
            let len = remaining.min(buf.len() as u64) as usize;
            file.read_exact(&mut buf[..len])?;
            output.write_all(&buf[..len])?;
            remaining -= len as u64;
            let progress = (total - start - remaining) * 100 / (total - block - extra.min(1));
            if progress > percent {
                percent = progress;
                if let Some(ui) = p {
                    send(ui, json!({"dividing":progress}));
                }
            }
        }
        output.flush()?;
        file.set_len(start)?;
        end = start;
    }
    drop(file);
    fs::rename(archive, part(1))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{stage, unpack, work};
    #[test]
    fn exact_parts() -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        let src = dir.0.join("Férias.mp4");
        let bytes = vec![53u8; 3_500_001];
        fs::write(&src, &bytes)?;
        for fmt in ["zip", "7z", "tar", "wim"] {
            let out = dir.0.join(fmt);
            fs::create_dir(&out)?;
            let settings = json!({"mode":"pack","fmt":fmt,"dest":out,"volumeCount":7,"level":"0","password":if fmt=="7z"{"secret"}else{""}});
            work(src.to_str().unwrap(), &settings, None)?;
            let sizes = fs::read_dir(&out)?
                .map(|e| e.unwrap().metadata().unwrap().len())
                .collect::<Vec<_>>();
            assert_eq!(sizes.len(), 7);
            assert!(sizes.iter().max().unwrap() - sizes.iter().min().unwrap() <= 1);
            let restored = out.join("restored");
            unpack(
                &out.join(format!("Férias.mp4.{fmt}.001")),
                &restored,
                s(&settings, "password"),
            )?;
            assert_eq!(fs::read(restored.join("Férias.mp4"))?, bytes);
        }
        assert!(count(&json!({"volumeCount":1,"mode":"pack"})).is_err());
        assert!(count(&json!({"volumeCount":1000,"mode":"pack"})).is_err());
        assert!(count(&json!({"volumeCount":3,"volumeBytes":70000,"mode":"pack"})).is_err());
        Ok(())
    }
    #[test]
    fn folder_estimate() -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        let sub = dir.0.join("docs");
        fs::create_dir(&sub)?;
        fs::write(sub.join("foto"), vec![1u8; 200_000])?;
        fs::write(sub.join(".env.local"), vec![1u8; 300_000])?;
        let mut options = json!({"fmt":"zip","level":"0","private":true});
        let token = PREVIEW.load(SeqCst);
        assert!((200_000..201_000).contains(&estimate(&dir.0, &options, token)?));
        options["private"] = json!(false);
        assert!(estimate(&dir.0, &options, token)? > 500_000);
        options["level"] = json!("5");
        assert!(estimate(&dir.0, &options, token)? < 10000);
        for n in 0..40 {
            fs::write(sub.join(format!("small-{n}")), b"tiny")?;
        }
        assert!(estimate(&dir.0, &options, token)? < 20000);
        Ok(())
    }
}
