use super::{Proxy, R, V, guard, json, pack, s, send, stage, unpack};
use age::{Decryptor, Encryptor, secrecy::SecretString};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

fn pump(mut input: impl Read, mut output: impl Write, size: u64, ui: Option<&Proxy>) -> R<()> {
    let mut buffer = vec![0; 256 * 1024];
    let (mut done, mut last) = (0u64, 0);
    loop {
        guard()?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        output.write_all(&buffer[..n])?;
        done += n as u64;
        let progress = (done.saturating_mul(100) / size.max(1)).min(99);
        if progress != last {
            if let Some(p) = ui {
                send(p, json!({"percent":progress}));
            }
            last = progress;
        }
    }
    output.flush()?;
    Ok(())
}

fn age_file(src: &Path, target: &Path, password: &str, decode: bool, ui: Option<&Proxy>) -> R<()> {
    let secret = SecretString::from(password.to_owned());
    let input = File::open(src)?;
    let size = input.metadata()?.len();
    let mut out = File::create_new(target)?;
    if decode {
        let decryptor = Decryptor::new(input).map_err(|_| "Arquivo age inválido.")?;
        let mut key = age::scrypt::Identity::new(secret);
        key.set_max_work_factor(19);
        let reader = decryptor
            .decrypt(std::iter::once(&key as &dyn age::Identity))
            .map_err(|_| "Verifique a senha e o formato age.")?;
        pump(reader, &mut out, size, ui)?;
    } else {
        let mut recipient = age::scrypt::Recipient::new(secret);
        recipient.set_work_factor(17);
        let cipher =
            Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))?;
        let mut writer = cipher.wrap_output(&mut out)?;
        pump(input, &mut writer, size, ui)?;
        writer.finish()?;
    }
    out.sync_all()?;
    Ok(())
}

pub(super) fn recommendation(src: &Path) -> &'static str {
    match src
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "pdf" | "doc" | "docx" | "odt" | "txt" | "rtf" | "xls" | "xlsx" | "csv" | "ods" | "ppt"
        | "pptx" | "pem" | "key" | "json" | "sql" => "7z",
        _ => "age",
    }
}

pub(super) fn process(src: &Path, dest: &Path, v: &V, ui: Option<&Proxy>) -> R<String> {
    let pass = s(v, "password");
    if pass.is_empty() || pass.contains(['\n', '\r', '\0']) {
        return Err("Senha inválida".into());
    }
    if !src.is_file() {
        return Err("Selecione um arquivo.".into());
    }
    let decode = v["decrypt"] == true;
    let ext = src
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let method = if decode {
        ext.as_str()
    } else if s(v, "cipher") == "auto" {
        recommendation(src)
    } else {
        s(v, "cipher")
    };
    let temp = stage(dest)?;
    let filename = src
        .file_name()
        .and_then(|x| x.to_str())
        .ok_or("Origem inválida")?;
    let name = if decode {
        src.file_stem()
            .and_then(|x| x.to_str())
            .ok_or("Origem inválida")?
            .to_owned()
    } else {
        format!("{filename}.{method}")
    };
    if name.ends_with(['.', ' ']) || name.contains([':', '/', '\\']) {
        return Err("Nome inválido".into());
    }
    let folder = decode && matches!(method, "zip" | "7z" | "rar");
    let target = temp.0.join("result");
    match (decode, method) {
        (_, "dmaes" | "dmx") => super::sealed::transform(src, &target, pass, decode, method, ui)?,
        (_, "age") => age_file(src, &target, pass, decode, ui)?,
        (true, "zip" | "7z" | "rar") => {
            fs::create_dir(&target)?;
            unpack(src, &target, pass)?;
        }
        (false, "zip" | "7z") => {
            let archive = temp.0.join(format!("result.{method}"));
            pack(
                src,
                &archive,
                &json!({"fmt":method,"password":pass,"level":"0"}),
                false,
            )?;
            fs::rename(archive, &target)?;
        }
        _ => return Err("Formato inválido".into()),
    }
    guard()?;
    // Only expose completed results. Never overwrite an existing file.
    let (stem, suffix) = if folder {
        (name.as_str(), String::new())
    } else {
        Path::new(&name)
            .extension()
            .and_then(|x| x.to_str())
            .map_or((name.as_str(), String::new()), |ext| {
                (&name[..name.len() - ext.len() - 1], format!(".{ext}"))
            })
    };
    for index in 1u32.. {
        let candidate = if index == 1 {
            name.clone()
        } else {
            format!("{stem} ({index}){suffix}")
        };
        let path = dest.join(&candidate);
        if path.try_exists()? {
            continue;
        }
        {
            use windows::core::HSTRING;
            unsafe {
                windows::Win32::Storage::FileSystem::MoveFileW(
                    &HSTRING::from(target.as_os_str()),
                    &HSTRING::from(path.as_os_str()),
                )?
            }
        }
        return Ok(candidate);
    }
    Err("Nome inválido".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encrypted_rar() -> R<()> {
        let Some(file) = std::env::var_os("DECK_TEST_RAR") else {
            return Ok(());
        };
        let dir = stage(&std::env::temp_dir())?;
        let source = Path::new(&file);
        let restore = |pass: &str| {
            process(
                source,
                &dir.0,
                &json!({"decrypt":true,"password":pass}),
                None,
            )
        };
        assert!(restore("wrong").is_err());
        let target = dir.0.join(restore("SampleTest")?);
        assert_eq!(
            fs::read_to_string(target.join("test140.txt"))?.trim(),
            "DeckManager"
        );
        Ok(())
    }
    #[test]
    fn automatic_selection() -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        let options = json!({"cipher":"auto","password":"testing 140","mode":"crypto"});
        for (name, method) in [
            ("image.JPG", "age"),
            ("notes.Pdf", "7z"),
            ("archive.ZIP", "age"),
        ] {
            let path = dir.0.join(name);
            fs::write(&path, "content")?;
            let result = super::super::work(path.to_str().unwrap(), &options, None)?;
            assert_eq!(result, format!("{name}.{method}"));
            let restored = super::super::work(
                dir.0.join(result).to_str().unwrap(),
                &json!({"mode":"crypto","decrypt":true,"password":"testing 140"}),
                None,
            )?;
            let mut output = dir.0.join(restored);
            if method == "7z" {
                output.push(name)
            }
            assert_eq!(fs::read_to_string(output)?, "content");
        }
        Ok(())
    }
    #[test]
    fn protected_roundtrip() -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        let src = dir.0.join("férias.rar");
        let bytes = vec![71u8; 2_097_152];
        fs::write(&src, &bytes)?;
        for cipher in ["age", "7z", "zip", "dmaes", "dmx"] {
            let dir = stage(&dir.0)?;
            let pass = if cipher == "zip" {
                "Correct horse! 845"
            } else {
                "Proteção longa 892!"
            };
            let file = process(
                &src,
                &dir.0,
                &json!({"password":pass,"cipher":cipher}),
                None,
            )?;
            let encrypted = dir.0.join(file);
            let restore = |pwd: &str| {
                process(
                    &encrypted,
                    &dir.0,
                    &json!({"password":pwd,"decrypt":true}),
                    None,
                )
            };
            assert!(restore("wrong").is_err());
            let mut output = dir.0.join(restore(pass)?);
            if matches!(cipher, "zip" | "7z") {
                output.push("férias.rar")
            }
            assert_eq!(fs::read(output)?, bytes);
            assert_eq!(fs::read(&src)?, bytes);
            if matches!(cipher, "age" | "dmaes" | "dmx") {
                let mut data = fs::read(&encrypted)?;
                *data.last_mut().unwrap() ^= 1;
                fs::write(&encrypted, &data)?;
                assert!(restore(pass).is_err());
                if cipher != "age" {
                    fs::write(&encrypted, &data[..data.len()-16])?;
                }
                assert!(restore(pass).is_err());
                assert_eq!(fs::read_dir(&dir.0)?.count(), 2);
            }
        }
        Ok(())
    }
}

