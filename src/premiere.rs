use super::{R, guard, stage};
use flate2::{Compression, bufread::GzDecoder, write::GzEncoder};
use quick_xml::{Reader, events::Event};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    ops::Range,
    path::Path,
};

const INVALID: &str = "Projeto do Premiere inválido ou incompatível.";
const MAX: usize = 512 * 1024 * 1024;
const CLASS: &[u8] = b"62ad66dd-0dcd-42da-a660-6d8fbde94876";

// Borrow the exact attribute span. Do not serialize the XML again: even
// whitespace, private plugin data and unrelated Version fields must survive.
fn version(xml: &[u8]) -> R<Range<usize>> {
    std::str::from_utf8(xml).map_err(|_| INVALID)?;
    let mut reader = Reader::from_reader(xml);
    let mut depth = 0usize;
    let mut root = false;
    let mut found = None;
    loop {
        guard()?;
        let event = reader.read_event().map_err(|_| INVALID)?;
        match &event {
            Event::Start(node) | Event::Empty(node) => {
                if depth == 0 {
                    if root || node.name().as_ref().as_bytes() != b"PremiereData" {
                        return Err(INVALID.into());
                    }
                    root = true;
                } else if depth == 1 && node.name().as_ref().as_bytes() == b"Project" {
                    let mut id = false;
                    let mut class = false;
                    let mut range = None;
                    for attr in node.attributes() {
                        let attr = attr.map_err(|_| INVALID)?;
                        let value = attr.value.as_bytes();
                        match attr.key.as_ref().as_bytes() {
                            b"ObjectID" => id = value == b"1",
                            b"ClassID" => class = value.eq_ignore_ascii_case(CLASS),
                            b"Version" => {
                                if value.is_empty() || !value.iter().all(u8::is_ascii_digit) {
                                    return Err(INVALID.into());
                                }
                                let start = (value.as_ptr() as usize)
                                    .checked_sub(xml.as_ptr() as usize)
                                    .ok_or(INVALID)?;
                                if start >= xml.len()
                                    || xml.get(start..start + value.len()) != Some(value)
                                {
                                    return Err(INVALID.into());
                                }
                                range = Some(start..start + value.len());
                            }
                            _ => {}
                        }
                    }
                    if id {
                        if !class || found.is_some() {
                            return Err(INVALID.into());
                        }
                        found = Some(range.ok_or(INVALID)?);
                    }
                }
                if matches!(event, Event::Start(_)) {
                    depth += 1;
                    if depth > 1024 {
                        return Err(INVALID.into());
                    }
                }
            }
            Event::End(_) => depth = depth.checked_sub(1).ok_or(INVALID)?,
            Event::DocType(_) => return Err(INVALID.into()),
            Event::Text(t)
                if depth == 0 && !t.as_ref().as_bytes().iter().all(u8::is_ascii_whitespace) =>
            {
                return Err(INVALID.into());
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if depth != 0 {
        return Err(INVALID.into());
    }
    found.ok_or_else(|| INVALID.into())
}

pub fn downgrade(src: &Path, dest: &Path) -> R<String> {
    if !src.is_file()
        || !src
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("prproj"))
    {
        return Err("Selecione um projeto .prproj.".into());
    }
    let mut gzip = GzDecoder::new(BufReader::new(File::open(src)?));
    let mut xml = Vec::new();
    let mut block = vec![0; 128 * 1024];
    loop {
        guard()?;
        let n = gzip.read(&mut block).map_err(|_| INVALID)?;
        if n == 0 {
            break;
        }
        if xml.len() + n > MAX {
            return Err("O XML do projeto ultrapassa 512 MiB.".into());
        }
        xml.extend_from_slice(&block[..n]);
    }
    if !gzip.into_inner().fill_buf()?.is_empty() {
        return Err(INVALID.into());
    }
    let span = version(&xml)?;
    let old = std::str::from_utf8(&xml[span.clone()])?.parse::<u32>()?;
    if old <= 1 {
        return Err("O projeto já está na versão mínima.".into());
    }
    let temp = stage(dest)?;
    let output = temp.0.join("project.prproj");
    let mut encoder = GzEncoder::new(File::create_new(&output)?, Compression::fast());
    encoder.write_all(&xml[..span.start])?;
    encoder.write_all(b"1")?;
    for chunk in xml[span.end..].chunks(256 * 1024) {
        guard()?;
        encoder.write_all(chunk)?;
    }
    encoder.finish()?.sync_all()?;
    let stem = src.file_stem().ok_or(INVALID)?.to_string_lossy();
    for index in 1u32.. {
        guard()?;
        let suffix = if index == 1 {
            String::new()
        } else {
            format!(" ({index})")
        };
        let name = format!("{stem} - Downgrade{suffix}.prproj");
        let path = dest.join(&name);
        if path.try_exists()? {
            continue;
        }
        use windows::core::HSTRING;
        unsafe {
            windows::Win32::Storage::FileSystem::MoveFileW(
                &HSTRING::from(output.as_os_str()),
                &HSTRING::from(path.as_os_str()),
            )?
        }
        return Ok(format!("{name} · v{old} → v1"));
    }
    Err(INVALID.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn verify(src: &Path) -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        let original = std::fs::read(src)?;
        let mut xml = Vec::new();
        GzDecoder::new(&original[..]).read_to_end(&mut xml)?;
        let pos = version(&xml)?;
        xml.splice(pos, b"1".iter().copied());
        let file = dir.0.join("edição.PRPROJ");
        std::fs::write(&file, &original)?;
        for suffix in ["", " (2)"] {
            super::super::work(
                file.to_str().unwrap(),
                &super::super::json!({"mode":"premiere"}),
                None,
            )?;
            let result = dir.0.join(format!("edição - Downgrade{suffix}.prproj"));
            let mut out = Vec::new();
            GzDecoder::new(BufReader::new(File::open(&result)?)).read_to_end(&mut out)?;
            assert_eq!(xml, out);
            assert!(downgrade(&result, &dir.0).is_err());
        }
        assert_eq!(std::fs::read(file)?, original);
        Ok(())
    }
    #[test]
    fn project_copy() -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        let file = dir.0.join("demo.prproj");
        let mut gzip = GzEncoder::new(File::create_new(&file)?, Compression::fast());
        let text = r#"<PremiereData Version="3"><Project ObjectRef="1"/><Project Version='45' ClassID="62ad66dd-0dcd-42da-a660-6d8fbde94876" ObjectID="1"><Node Version="45"><![CDATA[Version="45"]]></Node></Project></PremiereData>"#;
        assert_eq!(&text[version(text.as_bytes())?], "45");
        gzip.write_all(text.as_bytes())?;
        drop(gzip.finish()?);
        verify(&file)?;
        let mut bytes = std::fs::read(&file)?;
        bytes.pop();
        std::fs::write(&file, bytes)?;
        assert!(downgrade(&file, &dir.0).is_err());
        for bad in [
            text.replace("Project Version", "Other Version"),
            text.replace("</PremiereData>", ""),
            text.replace("62ad", "bad"),
            text.replace("'45'", "'xyz'"),
        ] {
            assert!(version(bad.as_bytes()).is_err())
        }
        Ok(())
    }
    #[test]
    #[ignore = "Installed Adobe sample projects"]
    fn adobe_templates() -> R<()> {
        let root = std::env::var("DM_TEMPLATES")?;
        let mut count = 0;
        for f in std::fs::read_dir(root)? {
            let path = f?.path();
            if path.extension().is_some_and(|e| e == "prproj") {
                verify(&path)?;
                count += 1;
            }
        }
        assert!(count > 0);
        println!("{count} Adobe templates verified");
        Ok(())
    }
}
