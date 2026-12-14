use super::{Path, PathBuf, R, Stdio, V, Write, cmd, json, linked, runtime, s};
use regex::Regex;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{Read, Seek, SeekFrom},
    sync::LazyLock,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum Kind {
    Numeric,
    Part,
    Zip,
    Rar,
    Single,
}
#[derive(Clone)]
struct Member {
    base: String,
    kind: Kind,
    number: usize,
    width: usize,
}
static SUFFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
 r"(?i)^(.+?)\.(?:part([0-9]{1,6})\.rar|([0-9]{3,6})|z([0-9]{2,6})|r([0-9]{2,6})|(zip|rar))$"
).unwrap()
});

fn parse(name: &str) -> Member {
    if let Some(c) = SUFFIX.captures(name) {
        let base = c[1].to_owned();
        for (i, kind) in [
            (1, Kind::Part),
            (2, Kind::Numeric),
            (3, Kind::Zip),
            (4, Kind::Rar),
        ] {
            if let Some(digits) = c.get(i + 1) {
                let n = digits.as_str().parse::<usize>().unwrap();
                if n == 0 && kind != Kind::Rar {
                    break;
                }
                return Member {
                    base,
                    kind,
                    number: n + usize::from(kind == Kind::Rar),
                    width: digits.len(),
                };
            }
        }
        if let Some(ext) = c.get(6) {
            return Member {
                base,
                kind: if ext.as_str().eq_ignore_ascii_case("zip") {
                    Kind::Zip
                } else {
                    Kind::Rar
                },
                number: 0,
                width: 2,
            };
        }
    }
    Member {
        base: name.to_owned(),
        kind: Kind::Single,
        number: 0,
        width: 0,
    }
}
impl Member {
    fn key(&self) -> (String, Kind) {
        (self.base.to_lowercase(), self.kind)
    }
    fn name(&self, n: usize) -> String {
        let stem = &self.base;
        let width = self.width;
        match self.kind {
            Kind::Numeric => format!("{stem}.{n:0width$}"),
            Kind::Part => format!("{stem}.part{n:0width$}.rar"),
            Kind::Zip if n == 0 => format!("{stem}.zip"),
            Kind::Zip => format!("{stem}.z{n:0width$}"),
            Kind::Rar if n == 0 => format!("{stem}.rar"),
            Kind::Rar => format!("{stem}.r{:0width$}", n - 1),
            Kind::Single => stem.clone(),
        }
    }
}

// The ZIP end record stores the index of the last disk, even when all .zNN files are gone.
fn zip_disks(path: &Path) -> R<usize> {
    let mut file = fs::File::open(path)?;
    let len = file.metadata()?.len().min(65557);
    file.seek(SeekFrom::End(-(len as i64)))?;
    let mut tail = vec![0; len as usize];
    file.read_exact(&mut tail)?;
    for (pos, sig) in tail.windows(4).enumerate().rev() {
        if sig != b"PK\x05\x06" || pos + 22 > tail.len() {
            continue;
        }
        let field = |i: usize| u16::from_le_bytes([tail[pos + i], tail[pos + i + 1]]) as usize;
        if pos + 22 + field(20) == tail.len() {
            let disks = field(4);
            return Ok(if disks == 65535 { 0 } else { disks });
        }
    }
    Ok(0)
}

// List container headers only, without writing extracted content or placing passwords on the command line.
fn headers(path: &Path, pass: &str) -> R<(bool, String)> {
    let mut child = cmd(&runtime("7z.exe"))
        .args(["l", "-slt", "-sccUTF-8", "-xr!*", "--"])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    if let Some(mut pipe) = child.stdin.take() {
        if !pass.is_empty() && !pass.contains(['\n', '\r', '\0']) {
            let _ = writeln!(pipe, "{pass}");
        }
    }
    let out = child.wait_with_output()?;
    Ok((
        out.status.success(),
        format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    ))
}

struct Group {
    pattern: Member,
    files: BTreeMap<usize, PathBuf>,
}
impl Group {
    fn inspect(&self, parent: &Path, pass: &str) -> R<V> {
        let mut pattern = self.pattern.clone();
        let kind = pattern.kind;
        let first = usize::from(matches!(kind, Kind::Numeric | Kind::Part));
        let files = &self.files;
        if let Some((_, sample)) = files.range(1..).next() {
            pattern = parse(&sample.file_name().unwrap().to_string_lossy());
        }
        let path = files
            .get(&first)
            .cloned()
            .unwrap_or_else(|| parent.join(pattern.name(first)));
        let name = path.file_name().ok_or("Nome inválido")?.to_string_lossy();
        let mut last = files.keys().next_back().copied().unwrap_or(first);
        let mut size = 0;
        let mut invalid = false;
        for file in files.values() {
            if linked(file) || !file.is_file() {
                invalid = true;
                continue;
            }
            let len = file.metadata()?.len();
            if len == 0 {
                invalid = true
            }
            size += len;
        }
        if kind == Kind::Zip && files.contains_key(&0) && !invalid {
            last = last.max(zip_disks(&path)?)
        }
        // Cap the report without walking every index of a sparse sequence.
        let mut missing = Vec::new();
        let mut next = first;
        for n in files.keys().copied().chain(std::iter::once(last + 1)) {
            missing.extend((next..n).take(128 - missing.len()).map(|i| pattern.name(i)));
            next = n + 1;
            if missing.len() == 128 {
                break;
            }
        }
        let omitted = (last + 1 - first).saturating_sub(files.len() + missing.len());
        let mut multipart = first == 1 || last > 0;
        let mut possible = None;
        let mut locked = false;
        if missing.is_empty() && !invalid && (multipart || kind == Kind::Rar) {
            let (ok, text) = headers(&path, pass)?;
            if let Some(next) = text
                .lines()
                .find_map(|line| line.strip_prefix("ERROR = Missing volume : "))
            {
                multipart = true;
                missing.push(next.trim().to_owned());
            } else if !ok {
                if text.contains("Wrong password")
                    || text.contains("password is incorrect")
                    || text.contains("Enter password") && pass.is_empty()
                {
                    locked = true;
                } else if text.contains("Unexpected end of archive") && kind != Kind::Zip {
                    multipart = true;
                    possible = Some(pattern.name(last + 1));
                } else {
                    invalid = true
                }
            }
        }
        Ok(
            json!({"path":path,"parent":parent,"name":name,"size":size,"parts":files.len(),
            "multipart":multipart,"missing":missing,"omitted":omitted,"possible":possible,"invalid":invalid,"locked":locked}),
        )
    }
}

pub fn inspect(inputs: &V, pass: &str) -> R<Vec<V>> {
    let mut groups = Vec::new();
    let mut index = HashMap::new();
    let mut folders = HashSet::new();
    for input in inputs.as_array().ok_or("Origem inválida")? {
        let path = Path::new(input.as_str().ok_or("Origem inválida")?);
        if !path.is_absolute() {
            return Err("Origem inválida".into());
        }
        let parent = path.parent().ok_or("Origem inválida")?.to_path_buf();
        let pattern = parse(&path.file_name().ok_or("Origem inválida")?.to_string_lossy());
        let key = (parent.clone(), pattern.key());
        if !index.contains_key(&key) {
            index.insert(key, groups.len());
            folders.insert(parent.clone());
            groups.push((
                parent,
                Group {
                    pattern,
                    files: BTreeMap::new(),
                },
            ));
        }
    }
    for parent in folders {
        for file in fs::read_dir(&parent)? {
            let file = file?;
            let member = parse(&file.file_name().to_string_lossy());
            if let Some(&i) = index.get(&(parent.clone(), member.key())) {
                if !file.file_type()?.is_dir() {
                    groups[i].1.files.insert(member.number, file.path());
                }
            }
        }
    }
    groups
        .into_iter()
        .map(|(parent, group)| group.inspect(&parent, pass))
        .collect()
}

pub fn blocked(rows: &[V]) -> bool {
    rows.iter().any(|r| {
        r["invalid"] == true
            || r["locked"] == true
            || !s(r, "possible").is_empty()
            || r["missing"].as_array().is_some_and(|x| !x.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{stage, unpack, work};
    #[test]
    fn multipart_mixed_batch() -> R<()> {
        use tao::{event_loop::EventLoopBuilder, platform::windows::EventLoopBuilderExtWindows};
        let events = EventLoopBuilder::<V>::with_user_event()
            .with_any_thread(true)
            .build();
        let dir = stage(&std::env::temp_dir())?;
        let mut selected = vec![];
        for name in ["Fotos", "Docs"] {
            let input = dir.0.join(name);
            fs::write(&input, vec![42u8; 360000])?;
            work(
                input.to_str().unwrap(),
                &json!({"mode":"pack","fmt":"zip","level":"0","volumeCount":4}),
                None,
            )?;
            selected.push(dir.0.join(format!("{name}.zip.003")));
            selected.push(dir.0.join(format!("{name}.zip.004")));
        }
        let out = stage(&std::env::temp_dir())?;
        let rows = inspect(&json!(selected), "")?;
        assert_eq!(rows.len(), 2);
        assert!(!blocked(&rows));
        let input = dir.0.join("Docs.zip.002");
        let stash = dir.0.join("stash");
        fs::rename(&input, &stash)?;
        let run = || {
            crate::handle(
                json!({"mode":"extract","action":"run","dest":out.0,"inputs":selected}),
                events.create_proxy(),
            )
        };
        run()?;
        assert_eq!(fs::read_dir(&out.0)?.count(), 0);
        fs::rename(stash, input)?;
        run()?;
        assert_eq!(fs::read_dir(&out.0)?.count(), 2);
        for name in ["Fotos", "Docs"] {
            assert_eq!(
                fs::read(out.0.join(format!("{name}.zip")).join(name))?,
                fs::read(dir.0.join(name))?
            );
        }
        Ok(())
    }

    #[test]
    fn multipart_legacy_zip() -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        let input = dir.0.join("data");
        fs::write(&input, vec![42u8; 130000])?;
        work(
            input.to_str().unwrap(),
            &json!({"mode":"pack","fmt":"zip","level":"0"}),
            None,
        )?;
        let archive = dir.0.join("data.zip");
        let first = dir.0.join("data.z01");
        let mut content = fs::read(&archive)?;
        let end = content.len() - 22;
        assert_eq!(&content[end..end + 4], b"PK\x05\x06");
        let offset = u32::from_le_bytes(content[end + 16..end + 20].try_into()?) as usize;
        content[end + 4] = 1;
        content[end + 6] = 1;
        content[end + 16..end + 20].fill(0);
        fs::write(&archive, &content[offset..])?;
        let incomplete = inspect(&json!([archive]), "")?;
        assert_eq!(incomplete[0]["missing"], json!(["data.z01"]));
        fs::write(&first, &content[..offset])?;
        let complete = inspect(&json!([first, archive]), "")?;
        assert_eq!(complete.len(), 1);
        assert!(!blocked(&complete), "{complete:?}");
        unpack(&archive, &dir.0.join("out"), "")?;
        assert_eq!(fs::read(dir.0.join("out/data"))?, fs::read(input)?);
        Ok(())
    }

    #[test]
    fn multipart_detection() -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        let source = dir.0.join("Vídeo.bin");
        fs::write(&source, vec![31u8; 360_000])?;
        for fmt in ["zip", "tar", "wim", "7z"] {
            let pwd = if fmt == "7z" { "password-test" } else { "" };
            let v = json!({"mode":"pack","fmt":fmt,"volumeCount":4,"level":"0","password":pwd});
            work(source.to_str().unwrap(), &v, None)?;
            let part = |n: usize| dir.0.join(format!("Vídeo.bin.{fmt}.{n:03}"));
            let select = json!([part(3), part(4)]);
            let check = || inspect(&select, pwd);
            let rows = check()?;
            assert!(rows.len() == 1 && !blocked(&rows), "{rows:?}");
            assert_eq!(rows[0]["path"], json!(part(1)));
            assert_eq!(rows[0]["parts"], 4);
            if !pwd.is_empty() {
                assert!(inspect(&select, "")?[0]["locked"] == true);
            }
            for i in [1, 2, 4] {
                let stash = dir.0.join("saved");
                fs::rename(part(i), &stash)?;
                let rows = check()?;
                assert!(blocked(&rows), "{rows:?}");
                let name = part(i).file_name().unwrap().to_string_lossy().to_string();
                if i == 4 {
                    assert_eq!(rows[0]["possible"], name, "{rows:?}")
                } else {
                    assert_eq!(rows[0]["missing"], json!([name]))
                }
                fs::rename(stash, part(i))?;
            }
            assert!(!blocked(&check()?));
        }
        Ok(())
    }
    #[test]
    fn multipart_naming() -> R<()> {
        let dir = stage(&std::env::temp_dir())?;
        for (sample, expected) in [
            ("B.part003.rar", vec!["B.part001.rar", "B.part002.rar"]),
            ("C.z02", vec!["C.zip", "C.z01"]),
            ("D.r01", vec!["D.rar", "D.r00"]),
            ("E.7Z.002", vec!["E.7Z.001"]),
        ] {
            let file = dir.0.join(sample);
            fs::write(&file, b"x")?;
            let rows = inspect(&json!([file]), "")?;
            assert!(blocked(&rows));
            assert_eq!(rows[0]["missing"], json!(expected));
        }
        Ok(())
    }
    #[test]
    fn multipart_rar_fixture() -> R<()> {
        let Some(folder) = std::env::var_os("DECK_PARTLAB") else {
            return Ok(());
        };
        let dir = PathBuf::from(folder);
        let select = json!([dir.join("demo.part3.rar")]);
        let rows = inspect(&select, "")?;
        assert!(!blocked(&rows) && rows[0]["parts"] == 4, "{rows:?}");
        let out = stage(&std::env::temp_dir())?;
        unpack(Path::new(s(&rows[0], "path")), &out.0, "")?;
        assert_eq!(
            fs::read(out.0.join("probe.png"))?,
            fs::read(dir.join("probe.png"))?
        );
        let missing = inspect(&json!([dir.join("incomplete/demo.part2.rar")]), "")?;
        assert_eq!(
            missing[0]["missing"],
            json!(["demo.part3.rar"]),
            "{missing:?}"
        );
        Ok(())
    }
}
