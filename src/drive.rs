use super::*;
use dom_query::Document;
use url::Url;
const ACCESS: &str = "Drive indisponível. Confira a rede, a cota e o acesso público.";
const INVALID: &str = "Use um link público de arquivo ou pasta do Google Drive.";

#[derive(Debug)]
struct Source {
    url: Url,
    id: String,
    folder: bool,
    ext: Option<&'static str>,
}

fn parse(input: &str) -> R<Source> {
    let u = Url::parse(input.trim()).map_err(|_| INVALID)?;
    if u.scheme() != "https"
        || !matches!(
            u.host_str(),
            Some("drive.google.com" | "docs.google.com" | "drive.usercontent.google.com")
        )
    {
        return Err(INVALID.into());
    }
    let parts: Vec<_> = u.path_segments().ok_or(INVALID)?.collect();
    let folder = parts.contains(&"folders")
        || parts.contains(&"folderview")
        || parts.contains(&"embeddedfolderview");
    let id = parts
        .windows(2)
        .find(|a| matches!(a[0], "d" | "folders"))
        .map(|a| a[1].to_owned())
        .or_else(|| {
            u.query_pairs()
                .find(|(k, _)| k == "id")
                .map(|(_, x)| x.into_owned())
        })
        .ok_or(INVALID)?;
    if !(8..=256).contains(&id.len())
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Err(INVALID.into());
    }
    let ext = match parts.first().copied() {
        Some("document") => Some("docx"),
        Some("spreadsheets") => Some("xlsx"),
        Some("presentation") => Some("pptx"),
        Some("drawings") => Some("pdf"),
        _ if u.host_str() == Some("docs.google.com") => return Err(INVALID.into()),
        _ => None,
    };
    let mut url = if folder {
        Url::parse(&format!(
            "https://drive.google.com/embeddedfolderview?id={id}"
        ))?
    } else if let Some(fmt) = ext {
        let suffix = if matches!(fmt, "docx" | "xlsx") {
            format!("export?format={fmt}")
        } else {
            format!("export/{fmt}")
        };
        Url::parse(&format!(
            "https://docs.google.com/{}/d/{id}/{suffix}",
            parts[0]
        ))?
    } else {
        Url::parse(&format!(
            "https://drive.usercontent.google.com/download?export=download&confirm=t&id={id}"
        ))?
    };
    if let Some((_, key)) = u
        .query_pairs()
        .find(|(k, _)| k.eq_ignore_ascii_case("resourcekey"))
    {
        url.query_pairs_mut().append_pair("resourcekey", &key);
    }
    Ok(Source {
        url,
        id,
        folder,
        ext,
    })
}

fn clean(name: &str) -> String {
    let mut name: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) || ('\u{202a}'..='\u{202e}').contains(&c)
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    name.truncate(name.trim_end_matches([' ', '.']).len());
    if name.is_empty() {
        return "Download".into();
    }
    let stem = name.split('.').next().unwrap().trim_end().to_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "NUL" | "AUX" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix)
            .is_some_and(|x| x.chars().count() == 1 && x.chars().all(char::is_numeric))
    }) {
        name.insert(0, '_')
    }
    name
}
fn free(parent: &Path, name: &str, folder: bool) -> R<PathBuf> {
    let name = clean(name);
    let dot = if folder {
        None
    } else {
        name.rfind('.').filter(|i| *i > 0)
    };
    let (base, ext) = name.split_at(dot.unwrap_or(name.len()));
    for i in 1..=10001 {
        let candidate = parent.join(if i == 1 {
            name.clone()
        } else {
            format!("{base} ({i}){ext}")
        });
        match fs::symlink_metadata(&candidate) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(candidate),
            Err(e) => return Err(e.into()),
            _ => (),
        }
    }
    Err("Nome de arquivo indisponível".into())
}
fn listing(html: &str) -> R<(String, Vec<(String, Source)>)> {
    let doc = Document::from(html);
    let title = doc.select("title").text().to_string();
    if title.is_empty() || doc.select(".flip-entries").length() == 0 {
        return Err(ACCESS.into());
    }
    let mut rows = Vec::new();
    for row in doc.select(".flip-entry").iter() {
        let a = row.select("a[href]");
        let href = a.attr("href").ok_or(ACCESS)?;
        let name = a.select(".flip-entry-title").text().to_string();
        if name.is_empty() {
            return Err(ACCESS.into());
        }
        let source =
            parse(&href).map_err(|_| format!("Item do Drive não suportado: {}", clean(&name)))?;
        rows.push((name, source))
    }
    Ok((title, rows))
}
fn header<'a>(headers: &'a str, key: &str) -> Option<&'a str> {
    headers
        .lines()
        .rev()
        .take_while(|line| !line.starts_with("HTTP/"))
        .filter_map(|line| line.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.trim())
}
fn filename(headers: &str) -> Option<String> {
    let value = header(headers, "content-disposition")?;
    let encoded = regex::Regex::new(r"(?i)filename\*\s*=\s*utf-8'[^']*'([^;]+)").ok()?;
    if let Some(m) = encoded.captures(value) {
        return Some(
            percent_encoding::percent_decode_str(m[1].trim())
                .decode_utf8_lossy()
                .into_owned(),
        );
    }
    let plain = regex::Regex::new(r#"(?i)filename\s*=\s*("[^"]*"|[^;]+)"#).ok()?;
    Some(
        plain.captures(value)?[1]
            .trim()
            .trim_matches('"')
            .to_owned(),
    )
}
fn request<T>(url: &Url, headers: &Path, read: impl FnOnce(&mut dyn Read, &str) -> R<T>) -> R<T> {
    guard()?;
    let mut child = cmd(r"C:\Windows\System32\curl.exe")
        .args([
            "-q",
            "--proto",
            "=https",
            "-fsSL",
            "--max-redirs",
            "8",
            "--connect-timeout",
            "15",
            "--speed-limit",
            "1",
            "--speed-time",
            "30",
            "-b",
            "",
            "-D",
        ])
        .arg(headers)
        .arg(url.as_str())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let result = (|| {
        use std::io::BufRead;
        let mut reader = std::io::BufReader::with_capacity(131072, child.stdout.take().unwrap());
        reader.fill_buf()?;
        if fs::metadata(headers)?.len() == 0 {
            return Err(ACCESS.into());
        }
        guard()?;
        let data = fs::read(headers)?;
        let hdr = String::from_utf8_lossy(&data);
        read(&mut reader, &hdr)
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let ok = child.wait()?.success();
    if !ok && result.is_ok() {
        return Err(if STOP.load(SeqCst) {
            "Cancelado"
        } else {
            ACCESS
        }
        .into());
    }
    result
}
fn text_data(r: &mut dyn Read, max: u64) -> R<String> {
    let mut b = Vec::new();
    r.take(max + 1).read_to_end(&mut b)?;
    if b.len() as u64 > max {
        return Err(ACCESS.into());
    }
    Ok(String::from_utf8(b)?)
}
struct Job<'a> {
    p: Option<&'a Proxy>,
    headers: PathBuf,
    remaining: usize,
    done: usize,
}
impl Job<'_> {
    fn status(&self, name: &str) {
        if let Some(p) = self.p {
            send(p, json!({"driveItem":name,"completed":self.done}))
        }
    }
    fn save(
        &mut self,
        mut src: Source,
        parent: &Path,
        label: &str,
        unzip: bool,
        ancestors: &mut Vec<String>,
    ) -> R<PathBuf> {
        guard()?;
        if ancestors.len() > 48 || self.remaining == 0 || ancestors.contains(&src.id) {
            return Err("Pasta muito grande ou referência circular no Drive.".into());
        }
        self.remaining -= 1;
        self.status(label);
        if src.folder {
            let (title, rows) = request(&src.url, &self.headers, |r, _| {
                listing(&text_data(r, 32 * 1024 * 1024)?)
            })?;
            let dir = free(parent, if label.is_empty() { &title } else { label }, true)?;
            fs::create_dir(&dir)?;
            ancestors.push(src.id);
            for (name, child) in rows {
                self.save(child, &dir, &name, false, ancestors)?;
            }
            ancestors.pop();
            return Ok(dir);
        }
        for attempt in 0..2 {
            let mut next = None;
            let file = request(&src.url, &self.headers, |mut reader, h| {
                let attachment = header(h, "content-disposition").unwrap_or("");
                let typ = header(h, "content-type").unwrap_or("").to_ascii_lowercase();
                if !attachment.to_ascii_lowercase().starts_with("attachment")
                    && (typ.contains("html") || typ.is_empty() || typ.contains("application/json"))
                {
                    let html = text_data(reader, 1024 * 1024)?;
                    let doc = Document::from(html);
                    if attempt != 0
                        || src.ext.is_some()
                        || doc.select("form#download-form").length() == 0
                    {
                        return Err(ACCESS.into());
                    }
                    let mut link = src.url.clone();
                    link.set_query(None);
                    for (k, v) in src.url.query_pairs() {
                        if k != "confirm" {
                            link.query_pairs_mut().append_pair(&k, &v);
                        }
                    }
                    for i in doc.select("form#download-form input").iter() {
                        if let (Some(k), Some(v)) = (i.attr("name"), i.attr("value")) {
                            if matches!(k.as_ref(), "confirm" | "uuid" | "at") {
                                link.query_pairs_mut().append_pair(&k, &v);
                            }
                        }
                    }
                    next = Some(link);
                    return Ok(None);
                }
                let mut name = if label.is_empty() {
                    filename(h).unwrap_or_else(|| src.id.clone())
                } else {
                    label.to_string()
                };
                if let Some(ext) = src.ext {
                    if !name.to_ascii_lowercase().ends_with(&format!(".{ext}")) {
                        name.push('.');
                        name.push_str(ext)
                    }
                }
                let name = clean(&name);
                self.status(&name);
                let path = if unzip && name.to_ascii_lowercase().ends_with(".zip") {
                    let mut magic = [0; 4];
                    reader.read_exact(&mut magic)?;
                    if &magic != b"PK\x03\x04" {
                        return Err("ZIP inválido ou incompatível.".into());
                    }
                    let path = free(parent, &name[..name.len() - 4], true)?;
                    stream(&mut reader, &path, self.p)?;
                    std::io::copy(reader, &mut std::io::sink())?;
                    path
                } else {
                    let path = free(parent, &name, false)?;
                    let mut file = fs::File::create_new(&path)?;
                    let mut meter = Meter {
                        input: reader,
                        p: self.p,
                        total: 0,
                        last: std::time::Instant::now(),
                    };
                    std::io::copy(&mut meter, &mut file)?;
                    file.flush()?;
                    path
                };
                Ok(Some(path))
            })?;
            if let Some(file) = file {
                self.done += 1;
                return Ok(file);
            }
            src.url = next.ok_or(ACCESS)?;
        }
        Err(ACCESS.into())
    }
}
pub fn download(input: &str, dest: &Path, v: &V, p: Option<&Proxy>) -> R<String> {
    let source = parse(input)?;
    let temp = stage(dest)?;
    let root = temp.0.join("data");
    fs::create_dir(&root)?;
    let mut job = Job {
        p,
        headers: temp.0.join("headers"),
        remaining: 10001,
        done: 0,
    };
    let label = if source.folder {
        s(v, "name").trim()
    } else {
        ""
    };
    let saved = job.save(source, &root, label, v["unzipDrive"] == true, &mut vec![])?;
    guard()?;
    let original = saved.file_name().unwrap().to_string_lossy();
    let override_name = s(v, "name").trim();
    let name = if saved.is_dir() && !override_name.is_empty() {
        override_name
    } else {
        &original
    };
    let dest = free(dest, name, saved.is_dir())?;
    fs::rename(saved, &dest)?;
    Ok(dest.file_name().unwrap().to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_and_names() -> R<()> {
        assert!(parse("https://bad.example/file/d/123456789/view").is_err());
        assert!(
            parse("https://drive.google.com/file/d/123456789/view")?
                .url
                .as_str()
                .contains("id=123456789")
        );
        assert!(
            parse("https://drive.google.com/drive/u/0/folders/123456789?resourcekey=test")?
                .url
                .as_str()
                .contains("resourcekey=test")
        );
        assert_eq!(clean("../a\\b:1"), ".._a_b_1");
        assert_eq!(clean("con.txt"), "_con.txt");
        assert_eq!(clean(".."), "Download");
        assert_eq!(filename("Content-Disposition: attachment; filename=\"abc\"; filename*=UTF-8''a%C3%A7%C3%A3o.mp4").unwrap(),"ação.mp4");
        assert!(listing("<html><title>Login</title></html>").is_err());
        let (_, children) = listing(
            r#"<title>A</title><div class="flip-entries"><div class="flip-entry"><a href="https://drive.google.com/drive/folders/123456789"><div class="flip-entry-title">B &amp; C</div></a></div></div>"#,
        )?;
        assert_eq!(children[0].0, "B & C");
        assert!(children[0].1.folder);
        Ok(())
    }
    #[test]
    #[ignore]
    fn nested_example() -> R<()> {
        let d = stage(Path::new("target"))?;
        let root = download(
            &std::env::var("DM_EXAMPLE_FOLDER")?,
            &d.0,
            &json!({}),
            None,
        )?;
        let dir = d.0.join(root);
        assert!(dir.join("folder_1").is_dir() && dir.join("folder_2").is_dir());
        let original = fs::read(dir.join("file.txt"))?;
        let name = download(
            &std::env::var("DM_EXAMPLE_FILE")?,
            &dir,
            &json!({}),
            None,
        )?;
        assert_eq!(name, "file (2).txt");
        assert_eq!(original, fs::read(dir.join(name))?);
        Ok(())
    }
    #[test]
    #[ignore]
    fn public_example() -> R<()> {
        let d = stage(Path::new("target"))?;
        let name = download(
            &std::env::var("DM_EXAMPLE_PPTX")?,
            &d.0,
            &json!({}),
            None,
        )?;
        let file = d.0.join(name).join("gdown.pptx");
        assert!(fs::read(file)?.starts_with(b"PK"));
        Ok(())
    }
}
