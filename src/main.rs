#![windows_subsystem = "windows"]
mod drive;
mod media;
mod handbrake;
mod startup;
mod distribution;
mod artcraft;
mod studio;
mod lab;
mod modules;
mod uninstall;
#[cfg(test)]
mod premiere;
mod vault;
mod crypto;
mod sealed;
mod volumes;
mod multipart;
mod preview;
mod tools;
mod tray;
mod updates;
use serde_json::{Value as V, json};
use std::{
    fs,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    thread,
    time::Duration,
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::WindowBuilder,
};
use windows::Win32::{System::Com::*, UI::Shell::*};
type R<T> = Result<T, Box<dyn std::error::Error>>;
type Proxy = EventLoopProxy<V>;
static STOP: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
fn runtime(name: &str) -> String {
    tools::engines()
        .unwrap_or_default()
        .join("runtime")
        .join(name)
        .to_string_lossy()
        .to_string()
}
fn cmd(exe: &str) -> Command {
    let mut c = Command::new(exe);
    c.creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    c
}
fn send(p: &Proxy, v: V) {
    let _ = p.send_event(v);
}
fn pick(kind: &str) -> R<Vec<PathBuf>> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut flags = dlg.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
        if kind != "files" {
            flags |= FOS_PICKFOLDERS;
        }
        if kind == "files" || kind == "folders" {
            flags |= FOS_ALLOWMULTISELECT;
        }
        dlg.SetOptions(flags)?;
        if dlg.Show(None).is_err() {
            return Ok(vec![]);
        }
        let items = dlg.GetResults()?;
        let mut result = vec![];
        for i in 0..items.GetCount()? {
            let name = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string();
            CoTaskMemFree(Some(name.0.cast()));
            result.push(PathBuf::from(path?));
        }
        Ok(result)
    }
}
fn linked(p: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    fs::symlink_metadata(p)
        .map(|m| m.file_attributes() & 1024 != 0)
        .unwrap_or(true)
}
fn add(proxy: &Proxy, paths: Vec<PathBuf>, mode: &str) {
    let mut items = vec![];
    for path in paths {
        if linked(&path) || path.file_name().is_none() {
            continue;
        }
        let image = if matches!(mode,"upscale"|"drop") && path.is_file(){ preview::register(&path) } else { None };
        let media_id=if matches!(mode,"player"|"handbrake"|"drop"){media::register(&path)}else{None};
        items.push(json!({"mediaId":media_id,"recommended":crypto::recommendation(&path),"path":path,"parent":path.parent(),"image":image,"name":path.file_name().unwrap().to_string_lossy(),"dir":path.is_dir(),"size":if path.is_file(){path.metadata().ok().map(|m|m.len())}else{None}}));
    }
    send(proxy, json!({"items":items,"mode":mode}));
}
fn guard() -> R<()> {
    if STOP.load(SeqCst) {
        Err("Cancelado".into())
    } else {
        Ok(())
    }
}
fn wait(child: Child) -> R<()> { wait_reporting(child, || {}) }
fn wait_reporting(child: Child,tick: impl FnMut()) -> R<()> {
    wait_output(child,tick,None)
}
fn wait_output(mut child:Child,mut tick:impl FnMut(),progress:Option<Proxy>)->R<()> {
    let mut err = child.stderr.take().unwrap();
    let reader = thread::spawn(move || {
        let mut b = vec![];
        if let Some(p)=progress {
            use std::io::BufRead;
            let mut last=0;
            for line in std::io::BufReader::new(err).split(b'\n').map_while(Result::ok){
                for part in line.split(|c|*c==b'\r'){
                    if let Some(n)=tools::image_percent(&String::from_utf8_lossy(part)){
                        if n>last{last=n;send(&p,json!({"percent":n}));}
                    }
                }
                if b.len()<8192{b.extend_from_slice(&line);b.push(b'\n')}
            }
        }else{let _ = err.read_to_end(&mut b);}
        b
    });
    loop {
        if STOP.load(SeqCst) {
            let _ = cmd(r"C:\Windows\System32\taskkill.exe")
                .args(["/PID", &child.id().to_string(), "/T", "/F"])
                .status();
            let _ = child.kill();
            let _ = child.wait();
            let _=reader.join();
            return Err("Cancelado".into());
        }
        tick();
        if let Some(code) = child.try_wait()? {
            let b = reader.join().unwrap_or_default();
            if code.success() {return Ok(());}
            let msg = String::from_utf8_lossy(&b);
            return Err(if msg.trim().is_empty() {
                format!("Falha no processo ({code})")
            } else {
                msg.trim().chars().take(360).collect()
            }
            .into());
        }
        thread::sleep(Duration::from_millis(80));
    }
}
static UI: std::sync::OnceLock<Proxy> = std::sync::OnceLock::new();
fn seven(c: &mut Command, pass: &str) -> R<()> {
    guard()?;
    if pass.contains(['\n', '\r', '\0']) {
        return Err("Senha inválida".into());
    }
    c.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = c.spawn()?;
    let output = child.stdout.take().unwrap();
    let progress = thread::spawn(move || {
        let mut percent = 0u32;
        for b in std::io::BufReader::new(output)
            .bytes()
            .map_while(Result::ok)
        {
            if b == 37 && percent <= 100 {
                if let Some(ui) = UI.get() {
                    send(ui, json!({"percent":percent}));
                }
            }
            percent = if b.is_ascii_digit() {
                (percent * 10 + (b - 48) as u32).min(1000)
            } else {
                0
            };
        }
    });
    if let Some(mut input) = child.stdin.take() {
        if !pass.is_empty() {
            let _ = writeln!(input, "{pass}\n{pass}");
        }
    }
    let result = wait(child);
    let _ = progress.join();
    result
}
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn stage(dest: &Path) -> R<Stage> {
    let path = dest.join(format!(
        ".deckmanager-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    fs::create_dir(&path)?;
    Ok(Stage(path))
}
fn check_tree(path: &Path) -> R<()> {
    for e in walkdir::WalkDir::new(path).follow_links(false) {
        guard()?;
        let e = e?;
        if linked(e.path()) {
            return Err(format!("Link não permitido: {}", e.path().display()).into());
        }
    }
    Ok(())
}
fn s<'a>(v: &'a V, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn pack(src: &Path, out: &Path, v: &V, contents: bool) -> R<()> {
    let format = s(v, "fmt");
    let pass = s(v, "password");
    if !matches!(format, "zip" | "7z" | "tar" | "wim") {
        return Err("Formato inválido".into());
    }
    if src.is_dir() {
        check_tree(src)?
    }
    let mut c = cmd(&runtime("7z.exe"));
    c.arg("a")
        .args(["-bsp1", "-sccUTF-8"])
        .arg(format!("-t{format}"))
        .arg("-y")
        .arg("-spd");
    if matches!(format, "zip" | "7z") {
        if format == "zip" {
            if !pass.is_ascii() {
                return Err("Use uma senha sem acentos no ZIP ou escolha 7Z.".into());
            }
            c.arg("-mcu=on");
        }
        let level = match s(v, "level") {
            "0" => 0,
            "1" => 1,
            "9" => 9,
            _ => 5,
        };
        c.arg(format!("-mx={level}"));
        if !pass.is_empty() {
            c.arg("-p").arg(if format == "zip" {
                "-mem=AES256"
            } else {
                "-mhe=on"
            });
        }
    } else if !pass.is_empty() {
        return Err("Senha exige ZIP ou 7Z".into());
    }
    if let Some(limit) = v.get("volumeBytes") {
        match limit.as_u64() {
            Some(0) => (),
            Some(bytes @ 64_000..=1_099_511_627_776) => {
                c.arg(format!("-v{bytes}b"));
            }
            _ => return Err("Tamanho de parte inválido.".into()),
        }
    }
    if v["private"] == true {
        for pattern in volumes::EXCLUDES {
            c.arg(format!("-xr!{pattern}"));
        }
    }
    c.arg(out).arg("--");
    if contents {
        c.current_dir(src).arg(".");
    } else {
        c.current_dir(src.parent().ok_or("Origem inválida")?)
            .arg(Path::new(".").join(src.file_name().ok_or("Origem inválida")?));
    }
    seven(&mut c, pass)
}
fn unpack(src: &Path, out: &Path, pass: &str) -> R<()> {
    let mut c = cmd(&runtime("7z.exe"));
    c.args(["x", "-bsp1", "-sccUTF-8", "-aou", "-y"])
        .arg(format!("-o{}", out.display()))
        .arg("--")
        .arg(src);
    seven(&mut c, pass)?;
    check_tree(out)
}
fn media(src: &Path, out: &Path, fmt: &str) -> R<()> {
    let mut c = cmd(&runtime("ffmpeg.exe"));
    c.args([
        "-nostdin",
        "-v",
        "error",
        "-n",
        "-protocol_whitelist",
        "file,pipe",
        "-i",
    ])
    .arg(src);
    match fmt {
        "png" | "webp" | "jpg" | "bmp" => {
            c.args(["-frames:v", "1", "-update", "1"]);
        }
        "mp3" | "wav" | "flac" | "ogg" | "m4a" => {
            c.arg("-vn");
        }
        "mp4" | "webm" | "mkv" | "mov" => {}
        _ => return Err("Formato inválido".into()),
    }
    wait(c.arg(out).spawn()?)
}
fn work(input: &str, v: &V, p: Option<&Proxy>) -> R<String> {
    let src = Path::new(input);
    if s(v, "mode") == "upgrade" {
        return updates::upgrade(s(v, "version"));
    }
    if s(v, "mode") == "update" {
        return tools::update();
    }
    if s(v, "mode") == "scan" {
        return tools::scan(src, p);
    }
    let mode = s(v,"mode");
    let dest = if s(v,"dest").is_empty() && matches!(mode,"pack"|"extract"|"convert"|"upscale"|"crypto"|"premiere"){
        src.parent().ok_or("Escolha uma pasta de destino")?
    }else{
        Path::new(s(v, "dest"))
    };
    if !dest.is_absolute() || !dest.is_dir() {
        return Err("Escolha uma pasta de destino".into());
    }
    let fmt = s(v, "fmt");
    if mode == "download" {
        return tools::download(input, dest, v);
    }
    if mode=="drive"{return drive::download(input,dest,v,p)}
    {
        if !src.is_absolute() || linked(src) {
            return Err("Origem ausente ou link".into());
        }
        if src.is_dir()
            && Path::new(&dest.canonicalize()?.to_string_lossy().to_lowercase())
                .starts_with(src.canonicalize()?.to_string_lossy().to_lowercase())
        {
            return Err("O destino está dentro da origem".into());
        }
    }
    if mode=="premiere" {
        #[cfg(test)] return premiere::downgrade(src,dest);
        #[cfg(not(test))] {
            let engine=modules::premiere_binary(&studio::root()?);
            if !engine.is_file() || linked(&engine) {return Err("Instale o Premiere Downgrader.".into())}
            let mut child=cmd(engine.to_str().ok_or("Premiere")?).arg(src).arg(dest).stdout(Stdio::piped()).spawn()?;
            let mut output=child.stdout.take().unwrap();
            wait(child)?;
            let mut msg=String::new();
            output.read_to_string(&mut msg)?;
            return Ok(msg.trim().to_owned())
        }
    }
    if mode=="crypto" {return crypto::process(src,dest,v,p);}
    let temp = stage(dest)?;
    let out = temp.0.join("out");
    fs::create_dir(&out)?;
    let stem = src.file_stem().unwrap_or_default().to_string_lossy();
    let name = if mode == "upscale" {
        format!("{}-{}x", stem, s(v, "scale"))
    } else if mode == "pack" {
        src.file_name()
            .ok_or("Nome inválido")?
            .to_string_lossy()
            .to_string()
    } else {
        stem.to_string()
    };
    let is_dir = mode=="extract";
    let make = |base: &str| {
        if is_dir {
            base.to_string()
        } else {
            format!("{base}.{fmt}")
        }
    };
    if !fmt.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Formato inválido".into());
    }
    let mut base = name.clone();
    let mut i = 2;
    while dest.join(make(&base)).exists() || dest.join(format!("{}.001", make(&base))).exists() {
        base = format!("{name} ({i})");
        i += 1;
    }
    let target = out.join(make(&base));
    match mode {
        "upscale" => tools::upscale(src, &target, v,p)?,
        "pack" => {
            let count = volumes::count(v)?;
            pack(src, &target, v, false)?;
            if count > 0 {
                volumes::divide(&target, count, p)?;
            }
        }
        "extract" => unpack(src, &target, s(v, "password"))?,

        "convert" if matches!(fmt, "zip" | "7z" | "tar" | "wim") => {
            let raw = temp.0.join("raw");
            unpack(src, &raw, s(v, "oldpass"))?;
            pack(&raw, &target, v, true)?;
        }
        "convert" => media(src, &target, fmt)?,
        _ => return Err("Operação inválida".into()),
    }
    guard()?;
    let mut files = vec![];
    for entry in fs::read_dir(&out)? {
        let e = entry?;
        let final_path = dest.join(e.file_name());
        if final_path.exists() {
            return Err("Já existe uma parte com esse nome".into());
        }
        files.push((e.path(), final_path));
    }
    if files.is_empty() {
        return Err("Nenhum arquivo produzido".into());
    }
    for (i, (a, b)) in files.iter().enumerate() {
        if let Err(e) = fs::rename(a, b) {
            for (x, y) in &files[..i] {
                let _ = fs::rename(y, x);
            }
            return Err(e.into());
        }
    }
    if mode=="upscale" {
        if let Some(proxy)=p {
            let result=&files[0].1;
            send(proxy,json!({"comparison":{"input":src,"output":result,"image":preview::register(result)}}));
        }
    }
    Ok(if files.len() > 1 {
        format!("{} • {} partes", make(&base), files.len())
    } else {
        files[0]
            .1
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string()
    })
}
struct Meter<'a, T> {
    input: T,
    p: Option<&'a Proxy>,
    total: u64,
    last: std::time::Instant,
}
impl<T: Read> Read for Meter<'_, T> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if STOP.load(SeqCst) {
            return Err(std::io::Error::other("Cancelado"));
        }
        let n = self.input.read(buf)?;
        self.total += n as u64;
        if self.last.elapsed().as_millis() > 250 {
            if let Some(p) = self.p {
                send(p, json!({"bytes":self.total}));
            }
            self.last = std::time::Instant::now();
        }
        Ok(n)
    }
}
fn stream(reader: &mut impl Read, out: &Path, p: Option<&Proxy>) -> R<()> {
    fs::create_dir(out)?;
    let input = std::io::BufReader::with_capacity(131072, (&b"PK\x03\x04"[..]).chain(reader));
    let meter = Meter {
        input,
        p,
        total: 0,
        last: std::time::Instant::now(),
    };
    zip::unstable::stream::ZipStreamReader::new(meter)
        .enforce_header_consistency(true)
        .extract(out)?;
    check_tree(out)
}
fn handle(v: V, p: Proxy) -> R<()> {
    let mode = s(&v, "mode");
    match s(&v, "action") {
        "media"=>media::handle(&v,&p)?,
        "labPick"|"labRun"=>lab::handle(&v,&p),
        "craftCheck"=>studio::check(p,v["all"]==true),
        "craftInstall"|"craftLaunch"=>{
            let res=if s(&v,"action")=="craftInstall"{studio::install(&v,&p)}else{studio::launch(s(&v,"id"),p.clone(),v["embed"]==true,v["maximize"]==true)};
            if let Err(e)=res{send(&p,json!({"craftError":e.to_string()}))}
        }
        "inspectParts" => {
            let request = &v["request"];
            match multipart::inspect(&v["inputs"], s(&v,"password")) {
                Ok(rows) => send(&p,json!({"inspected":request,"packages":rows})),
                Err(err) => send(&p,json!({"inspected":request,"scanError":err.to_string()})),
            }
        }
        "forgetImages" => preview::forget(&v["ids"]),
        "pick" => {
            let kind = s(&v, "kind");
            let paths = pick(kind)?;
            if let Some(first) = paths.first() {
                if kind == "dest" {
                    send(&p, json!({"dest":first,"mode":mode}));
                } else if kind == "batch" {
                    add(
                        &p,
                        fs::read_dir(first)?
                            .filter_map(|e| e.ok().map(|e| e.path()))
                            .filter(|x| {
                                if mode == "pack" {
                                    x.is_dir()
                                } else {
                                    x.is_file()
                                }
                            })
                            .collect(),
                        mode,
                    );
                } else {
                    add(&p, paths, mode)
                }
            }
        }
        "external" => tools::external(&v)?,
        "checkApp" => {
            let feed = s(&v, "feed").to_owned();
            send(
                &p,
                json!({"probe":distribution::check(feed.clone()),"origin":feed}),
            );
        }
        "check" => {
            let online = v["online"] == true;
            let feed = s(&v, "feed").to_owned();
            let app = thread::spawn(move || {
                if online {
                    distribution::check(feed)
                } else {
                    json!({"status":"offline"})
                }
            });
            let mut report = updates::check(online).unwrap_or(json!({"error":true}));
            report["app"] = app.join().unwrap_or(json!({"status":"failed"}));
            send(&p, json!({"report":report}));
        }
        "selfUpdate" => {
            if studio::editors_open(){
                send(&p,json!({"appError":true,"phase":"editors"}));
                return Ok(());
            }
            if BUSY.swap(true, SeqCst) {
                send(&p, json!({"appError":true}));
                return Ok(());
            }
            STOP.store(false, SeqCst);
            match distribution::install(&v,&p) {
                Ok(file) => send(&p, json!({"installer":file})),
                Err(_) => {
                    BUSY.store(false, SeqCst);
                    send(&p, json!({"appError":true,"phase":if STOP.load(SeqCst){"canceled"}else{"error"}}));
                }
            }
        }
        "open" => {
            let path = Path::new(s(&v, "dest"));
            if path.is_dir() && path.is_absolute() {
                cmd(r"C:\Windows\explorer.exe").arg(path).spawn()?;
            }
        }
        "addTool" | "removeTool" => {
            if BUSY.swap(true,SeqCst){send(&p,json!({"toolError":"Aguarde a tarefa atual."}));return Ok(())}
            let res=(||->R<V>{
                let exe=std::env::current_exe()?;
                let root=exe.parent().ok_or("Pasta inválida")?;
                let tmp=stage(root)?;
                if s(&v,"action")=="removeTool" {
                    uninstall::remove(root,&tmp.0,s(&v,"tool"))?;
                } else {
                modules::activate(root,&tmp.0,s(&v,"tool"),|g,n|if n==0{send(&p,json!({"toolGroup":g}))})?;
                }
                Ok(modules::state(root))
            })();
            BUSY.store(false,SeqCst);
            match res{Ok(data)=>send(&p,json!({"toolState":data,"removed":if s(&v,"action")=="removeTool"{s(&v,"tool")}else{""}})),Err(e)=>send(&p,json!({"toolError":e.to_string()}))}
        }
        "run" => {
            if BUSY.swap(true, SeqCst) {
                return Ok(());
            }
            STOP.store(false, SeqCst);
            let mut ok = 0;
            let mut fail = 0;
            // Recheck the whole selection before creating even the first destination.
            let mut selected=v["inputs"].clone();
            if mode=="extract" {
                send(&p,json!({"checkingParts":true}));
                match multipart::inspect(&selected,s(&v,"password")) {
                    Ok(rows) if !multipart::blocked(&rows) => {
                        selected=V::Array(rows.into_iter().map(|r|r["path"].clone()).collect());
                    }
                    result => {
                        BUSY.store(false,SeqCst);
                        let event=match result {
                            Ok(rows)=>json!({"extractionBlocked":true,"packages":rows}),
                            Err(err)=>json!({"extractionBlocked":true,"scanError":err.to_string()}),
                        };
                        send(&p,event);
                        return Ok(());
                    }
                }
            }
            for (i, item) in selected.as_array().into_iter().flatten().enumerate() {
                if STOP.load(SeqCst) {
                    break;
                }
                let input = item.as_str().unwrap_or("");
                let label = if mode == "download" {
                    url::Url::parse(input)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_owned))
                        .unwrap_or("Mídia".into())
                } else if mode == "drive" {
                    "Google Drive".to_owned()
                } else {
                    Path::new(input)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string()
                };
                send(&p, json!({"index":i,"label":label}));
                match work(input, &v, Some(&p)) {
                    Ok(name) => {
                        ok += 1;
                        send(&p, json!({"result":name,"ok":true}));
                    }
                    Err(e) => {
                        fail += 1;
                        send(&p, json!({"result":format!("{label} • {e}"),"ok":false}));
                    }
                }
            }
            BUSY.store(false, SeqCst);
            send(
                &p,
                json!({"done":true,"success":ok,"fail":fail,"stop":STOP.load(SeqCst)}),
            );
        }
        _ => {}
    }
    Ok(())
}
fn preference_file() -> R<PathBuf> {
    let dir =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA")?).join("DeckManager");
    fs::create_dir_all(&dir)?;
    Ok(dir.join("preferences.json"))
}
fn persist(v: &V) -> R<()> {
    store_preferences(&preference_file()?, v)
}
fn store_preferences(file: &Path, v: &V) -> R<()> {
    let data = serde_json::to_vec(v)?;
    if data.len() > 131072 {
        return Err("Configuração inválida".into());
    }
    let temp = file.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, data)?;
    fs::rename(temp, file)?;
    Ok(())
}
fn load_preferences(file: &Path) -> R<V> {
    Ok(serde_json::from_slice(&fs::read(file)?)?)
}
#[test]
fn preference_roundtrip() -> R<()> {
    let tmp = stage(&std::env::temp_dir())?;
    let path = tmp.0.join("preferences.json");
    store_preferences(&path, &json!({"prefs":{"lang":"pt-BR"}}))?;
    let new = json!({"prefs":{"theme":"light","lang":"es","enabled":false},"notes":[{"read":true,"kind":"scan"}]});
    store_preferences(&path, &new)?;
    assert_eq!(load_preferences(&path)?, new);
    Ok(())
}
fn main() {
    if std::env::args().any(|a| a == "--verify-package") {
        if distribution::validate_package(Path::new("public")).is_err() {
            std::process::exit(1)
        }
        return;
    }

    if std::env::args().any(|a| a == "--check-updates") {
        if let Ok(v) = updates::check(true) {
            println!("{v}");
        }
        return;
    }
    let check_tray = std::env::args().any(|a| a == "--check-tray");
    let smoke = check_tray || std::env::args().any(|a| a == "--check-ui");
    let events = EventLoopBuilder::<V>::with_user_event().build();
    let initial = events.primary_monitor().map(|m| {
        let size = m.size().to_logical::<f64>(m.scale_factor());
        LogicalSize::new((size.width * 0.94).clamp(560.,1380.), (size.height - 110.).clamp(440.,860.))
    }).unwrap_or(LogicalSize::new(900.,620.));
    let window = WindowBuilder::new()
        .with_visible(!smoke)
        .with_title("DeckManager")
        .with_window_icon(
            tao::window::Icon::from_rgba(include_bytes!("../mark.rgba").to_vec(), 64, 64).ok(),
        )
        .with_inner_size(initial)
        .with_min_inner_size(LogicalSize::new(560, 440))
        .with_theme(Some(tao::window::Theme::Dark))
        .build(&events)
        .unwrap();
    if smoke {
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(if std::env::var_os("DM_TEST_LINK").is_some(){48}else{12}));
            std::process::exit(2);
        });
    }
    let p = events.create_proxy();
    let _ = UI.set(p.clone());
    let ticker = p.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(60));
            if ticker.send_event(json!({"tick":true})).is_err() {
                break;
            }
        }
    });
    let dropper = p.clone();
    let first_load = AtomicBool::new(true);
    let auto_start=json!(if smoke{Some(false)}else{startup::state(None)});
    let state = if smoke {
        json!({})
    } else {
        preference_file()
            .ok()
            .and_then(|f| load_preferences(&f).ok())
            .unwrap_or(json!({}))
    };
    let mut tray = tray::Tray::new(&window);
    let mut language = s(&state["prefs"], "lang").to_string();
    let mut background = state["prefs"]["background"] == true;
    // Keep a one-time tray session alive across preference saves and Explorer restarts.
    let mut hidden_in_tray = false;
    tray.configure(background, &language, false);
    let default_feed = json!(distribution::DEFAULT_FEED);
    let ver = distribution::VERSION;
    let updated=!smoke && std::env::args().any(|a|a=="--updated");
    let view = wry::WebViewBuilder::new()
        .with_custom_protocol("deckart".into(), |_,req| {
            let key=req.uri().path().trim_start_matches('/');
            if matches!(key,"pack"|"extract"|"crypto"|"drive") {
                if let Ok(bytes)=tools::engines().and_then(|root|Ok(fs::read(root.join(format!("tools/{key}.webp")))?)){
                    return wry::http::Response::builder().header("Content-Type","image/webp").body(std::borrow::Cow::Owned(bytes)).unwrap()
                }
            }
            let bytes: &[u8] = match req.uri().path() {
                "/player" => include_bytes!("art/player.webp"),
                "/handbrake" => include_bytes!("art/handbrake.webp"),
                "/password" => include_bytes!("art/password.webp"),
                "/craft" => include_bytes!("art/craft.webp"),
                "/pdf" => include_bytes!("art/pdf.webp"),
                "/inspector" => include_bytes!("art/inspector.webp"),
                "/premiere" => include_bytes!("art/premiere.webp"),
                "/crypto" => include_bytes!("profiles/crypto.webp"),
                "/pack" => include_bytes!("profiles/pack.webp"),
                "/extract" => include_bytes!("profiles/extract.webp"),
                "/convert" => include_bytes!("art/convert.webp"),
                "/drive" => include_bytes!("profiles/drive.webp"),
                "/download" => include_bytes!("art/download.webp"),
                "/upscale" => include_bytes!("art/upscale.webp"),
                "/scan" => include_bytes!("art/scan.webp"),
                _ => &[],
            };
            wry::http::Response::builder()
                .status(if bytes.is_empty() {404} else {200})
                .header("Content-Type","image/webp")
                .body(std::borrow::Cow::Borrowed(bytes)).unwrap()
        })
        .with_asynchronous_custom_protocol("dmstream".into(), |_,req,responder|media::serve(req,responder))
        .with_asynchronous_custom_protocol("dmimage".into(), |_,req,responder|preview::serve(req,responder))
        .with_initialization_script(&format!("if(window===window.top){{window.craftIcons={};window.craftInstalled={};}}",artcraft::icons(),artcraft::inventory(&studio::root().unwrap())))
        .with_initialization_script(&format!("if(window===window.top){{window.toolState={};}}",modules::state(std::env::current_exe().unwrap().parent().unwrap())))
        .with_initialization_script(&format!("if(window===window.top){{window.autoStart={auto_start};window.justUpdated={updated};window.defaultFeed={default_feed};window.appVersion='{ver}';window.saved={state};window.smoke={smoke};}}"))
        .with_html({
            let mut html=include_str!("index.html")
                .replace("/*SETTINGS_STYLE*/",include_str!("settings.css"))
                .replace("/*PREVIEW_STYLE*/",include_str!("preview.css"))
                .replace("/*PREVIEW_SCRIPT*/",include_str!("preview.js"))
                .replace("/*NOTIFICATION_STYLE*/",include_str!("notifications.css"))
                .replace("/*NOTIFICATION_SCRIPT*/",include_str!("notifications.js"))
                .replace("/*MULTIPART*/",include_str!("multipart.js"))
                .replace("/*VOLUMES*/",include_str!("volumes.js"))
                .replace("/*CRYPTO*/",include_str!("crypto.js"))
                .replace("/*LAUNCHER_STYLE*/",include_str!("launcher.css"))
                .replace("/*EXTRAS_STYLE*/",include_str!("extras.css"))
                .replace("/*EXTRAS_SCRIPT*/",concat!(include_str!("extras.js"),"\n",include_str!("inspector.js")))
                .replace("/*UPDATE_VIEW*/",include_str!("update-view.js"))
                .replace("/*MEDIA_SCRIPT*/",include_str!("media.js"))
                .replace("/*HB_PROFILES*/[]",&serde_json::to_string(&handbrake::PRESETS.lines().collect::<Vec<_>>()).unwrap())
                .replace("/*VAULT_SCRIPT*/",include_str!("vault.js"))
                .replace("/*LAUNCHER_SCRIPT*/",include_str!("launcher.js"))
                .replace("/*I18N*/",include_str!("i18n.js"))
                .replace("/*SETTINGS_SCRIPT*/",include_str!("settings.js"));
            if smoke{
                let before=preview::register(Path::new("mark.png")).unwrap();
                let after=preview::register(Path::new("DeckManager.png")).unwrap();
                html.push_str(&format!("<script>const fixtures=[{before},{after}]</script>"));
                if let Ok(file)=std::env::var("DM_TEST_MEDIA"){
                    let clip=media::register(Path::new(&file));
                    html.push_str(&format!("<script>window.testMedia={};window.testClip={}</script>",json!(file),json!(clip)));
                }
                if std::env::var_os("DM_TEST_LINK").is_some(){html.push_str("<script>window.testLink=true</script>");}
                html.push_str(include_str!("check-ui.html"));
            }
            html
        })
        .with_navigation_handler(move |u| u=="about:blank"||(u.starts_with("data:text/html;") && first_load.swap(false,SeqCst)))
        .with_drag_drop_handler(move |e| {
            if let wry::DragDropEvent::Drop { paths, .. } = e {
                add(&dropper, paths, "drop");
            }
            true
        })
        .with_ipc_handler(move |req| {
            if matches!(req.uri().scheme_str(),Some("https"|"http")) {return}
            if let Ok(v) = serde_json::from_str::<V>(req.body()) {
                if s(&v,"action")=="startup"{
                    if let Some(enabled)=v["enabled"].as_bool(){
                        let proxy=p.clone();
                        thread::spawn(move||{
                            let actual=if smoke{Some(enabled)}else{startup::state(Some(enabled))};
                            send(&proxy,json!({"startup":actual}));
                        });
                    }
                    return
                }
                if s(&v,"action")=="vault"{
                    if !smoke {
                        if s(&v,"op")=="lock"{vault::lock()}else{let proxy=p.clone();vault::dispatch(v,proxy);}
                    }
                    return
                }
                if smoke && s(&v,"action")=="ui-ready"{std::process::exit(0);}
                if smoke && s(&v,"action")=="ui-failure"{
                    eprintln!("{}",s(&v,"message"));
                    std::process::exit(3);
                }
                if matches!(s(&v,"action"),"craftCheck"|"craftInstall"|"craftLaunch"|"craftCancel"|"craftDetach"|"craftRestart") {
                    if smoke{return}
                    match s(&v,"action"){
                        "craftCancel"=>studio::cancel(),
                        "craftDetach"=>send(&p,json!({"detachEditor":true,"maximize":v["maximize"]==true})),
                        "craftRestart"=>send(&p,json!({"restartDeck":true})),
                        _=>{let proxy=p.clone();thread::spawn(move||{let _=handle(v,proxy);});}
                    }
                    return
                }
                if s(&v,"action")=="volumePreview" {
                    let token=volumes::PREVIEW.fetch_add(1,SeqCst)+1;
                    if !smoke && v["inputs"].as_array().is_some_and(|x|!x.is_empty()){
                        let proxy=p.clone();
                        thread::spawn(move ||volumes::preview(&v,&proxy,token));
                    }
                    return
                }
                if s(&v,"action")=="run" {volumes::PREVIEW.fetch_add(1,SeqCst);}
                if s(&v,"action")=="hideTray" {
                    if !smoke {send(&p,json!({"tray":"hide"}));}
                    return
                }
                if s(&v,"action")=="native"{
 if !smoke{send(&p,json!({"native":v["message"]}));}return
 }
 if s(&v,"action")=="save"{
 if !smoke{send(&p,json!({"configure":v["state"]["prefs"]}));}
                    if !smoke&&persist(&v["state"]).is_err(){send(&p,json!({"saveFailed":true}));}
                    return
                }
                if s(&v, "action") == "cancel" {
                    STOP.store(true, SeqCst);
                    return;
                }
                let p = p.clone();
                thread::spawn(move || {
                    if let Err(err) = handle(v, p.clone()) {
                        send(&p, json!({"error":err.to_string()}));
                    }
                });
            }
        })
        .build(&window)
        .unwrap();
    if check_tray {
        let proxy = events.create_proxy();
        send(&proxy, json!({"tray":"hide"}));
        send(&proxy, json!({"configure":{"background":false,"lang":"pt-BR"}}));
        send(&proxy, json!({"checkHidden":true}));
    }
    let mut dock:Option<studio::Dock>=None;
    events.run(move |e, _, flow| {
        *flow = ControlFlow::Wait;
        match e {
            Event::LoopDestroyed=>media::clear_cache(),
            Event::UserEvent(v) if v.get("attachEditor").is_some()=>{
                if dock.is_none(){dock=studio::Dock::attach(&window,&v)}
                let response=if dock.as_ref().is_some_and(|d|v["pid"]==d.pid){json!({"craftDocked":v["name"]})}else{json!({"craftExternal":v["name"],"fallback":true})};
                let _=view.evaluate_script(&format!("receive({response})"));
            }
            Event::WindowEvent{event:WindowEvent::Resized(_),..}=>{if let Some(d)=&dock{d.resize(&window)}}
            Event::UserEvent(v) if v["detachEditor"]==true||v.get("editorExit").is_some()=>{
                if dock.as_ref().is_some_and(|d|v["detachEditor"]==true||v["editorExit"]==d.pid){
                    if let Some(d)=dock.take(){d.release(v["maximize"]==true)}
                    let _=view.evaluate_script("receive({craftDetached:true})");
                }
            }
            Event::UserEvent(v) if v["restartDeck"]==true=>{
                if BUSY.load(SeqCst)||studio::editors_open(){
                    let _=view.evaluate_script("alert(tr('Feche os editores e aguarde as tarefas antes de reiniciar.'))");
                }else if std::env::current_exe().ok().and_then(|path|Command::new(path).spawn().ok()).is_some(){
                    dock.take();tray.remove();*flow=ControlFlow::Exit;
                }else{let _=view.evaluate_script("alert(tr('Reinicie o DeckManager.'))");}
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if background && tray::ENABLED.load(SeqCst) {
                    hidden_in_tray = true;
                    vault::lock();let _=view.evaluate_script("closeVault()");window.set_visible(false);
                } else if BUSY.load(SeqCst) {
                    let _ = view.evaluate_script("alert(tr('Cancele a tarefa antes de sair.'))");
                } else {
                    dock.take();tray.remove();
                    *flow = ControlFlow::Exit
                }
            }
            Event::UserEvent(v) if v.get("configure").is_some() => {
                language = s(&v["configure"], "lang").to_owned();
                background = v["configure"]["background"] == true;
                tray.configure(background || hidden_in_tray, &language, false);
                if background && !tray::ENABLED.load(SeqCst) {
                    let _ = view.evaluate_script("alert(tr('A bandeja do Windows está indisponível.'))");
                }
            }
            Event::UserEvent(v) if check_tray && v.get("checkHidden").is_some() => {
                let hidden = hidden_in_tray && !window.is_visible() && tray::ENABLED.load(SeqCst);
                let roundtrip = (|| -> R<bool> {
                    let root = stage(&std::env::temp_dir())?;
                    let file = root.0.join("tray.bin");
                    fs::write(&file, vec![76u8; 1_600_000])?;
                    let options = json!({"mode":"pack","fmt":"zip","level":"0","volumeBytes":750_000});
                    work(file.to_str().unwrap(), &options, None)?;
                    let first = root.0.join("tray.bin.zip.001");
                    let restored = root.0.join("restored");
                    unpack(&first, &restored, "")?;
                    Ok(fs::metadata(first)?.len() == 750_000
                        && fs::read(restored.join("tray.bin"))? == fs::read(file)?)
                })();
                tray.configure(false, &language, false);
                let ok = hidden && !window.is_visible() && !tray::ENABLED.load(SeqCst)
                    && matches!(roundtrip, Ok(true));
                std::process::exit(if ok { 0 } else { 4 });
            }
            Event::UserEvent(v) if v.get("native").is_some() => {
                if !window.is_visible() || window.is_minimized() || !window.is_focused() {
                    tray.balloon(s(&v, "native"));
                }
            }
            Event::UserEvent(v) if v.get("tray").is_some() => {
                let op = s(&v, "tray");
                if op == "hide" {
                    tray.configure(true, &language, false);
                    if tray::ENABLED.load(SeqCst) {
                        hidden_in_tray = true;
                        vault::lock();let _=view.evaluate_script("closeVault()");window.set_visible(false);
                    } else {
                        let _ = view.evaluate_script("alert(tr('A bandeja do Windows está indisponível.'))");
                    }
                } else if op == "exit" && !BUSY.load(SeqCst) {
                    dock.take();tray.remove();
                    *flow = ControlFlow::Exit;
                } else if op == "restore" {
                    tray.configure(background || hidden_in_tray, &language, true);
                    if !tray::ENABLED.load(SeqCst) {
                        hidden_in_tray = false;
                        window.set_visible(true)
                    }
                } else {
                    hidden_in_tray = false;
                    tray.configure(background, &language, false);
                    window.set_visible(true);
                    window.set_minimized(false);
                    window.set_focus();
                    if op == "inbox" {
                        let _ = view.evaluate_script(
                            "if(!document.querySelector('dialog[open]'))openFeed()",
                        );
                    }
                    if op == "exit" {
                        let _ =
                            view.evaluate_script("alert(tr('Cancele a tarefa antes de sair.'))");
                    }
                }
            }
            Event::UserEvent(v) if v.get("installer").is_some() => {
                if STOP.load(SeqCst)||studio::editors_open(){
                    BUSY.store(false,SeqCst);
                    let _=view.evaluate_script(&format!("receive({})",json!({"appError":true,"phase":if STOP.load(SeqCst){"canceled"}else{"editors"}})));
                    return
                }
                if Command::new(s(&v, "installer"))
                    .arg("/UPDATE").arg(format!("/LANG={language}"))
                    .spawn()
                    .is_ok()
                {
                    dock.take();tray.remove();
                    *flow = ControlFlow::Exit;
                } else {
                    BUSY.store(false, SeqCst);
                    let _ = view.evaluate_script("receive({appError:true})");
                }
            }
            Event::UserEvent(v) => {
                let _ = view.evaluate_script(&format!("receive({v})"));
            }
            _ => {}
        }
        let _ = &window;
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_volumes() -> R<()> {
        let root = stage(&std::env::temp_dir())?;
        let source = root.0.join("original.bin");
        let bytes = vec![45u8; 1_600_163];
        fs::write(&source, &bytes)?;
        for fmt in ["zip","7z","tar","wim"] {
            let folder = root.0.join(fmt);
            fs::create_dir(&folder)?;
            let settings = json!({"mode":"pack","fmt":fmt,"dest":folder,
                "level":"0","volumeBytes":750_000,"password":if fmt=="7z" {"split-test"} else {""}});
            work(source.to_str().unwrap(), &settings, None)?;
            let first = folder.join(format!("original.bin.{fmt}.001"));
            assert_eq!(fs::metadata(&first)?.len(),750_000);
            for item in fs::read_dir(&folder)? {
                assert!(item?.metadata()?.len() <= 750_000);
            }
            let restored = folder.join("restored");
            unpack(&first, &restored, s(&settings,"password"))?;
            assert_eq!(fs::read(restored.join("original.bin"))?, bytes);
        }
        for invalid in [json!(-1),json!(1.5),json!(63_999),json!(1_099_511_627_777u64)] {
            let settings=json!({"mode":"pack","fmt":"zip","volumeBytes":invalid});
            assert!(work(source.to_str().unwrap(), &settings, None).is_err());
        }
        Ok(())
    }
    #[test]
    fn adjacent_outputs() -> R<()> {
        let root=stage(&std::env::temp_dir())?;
        for sub in ["Origem A","Origem B"] {
            let dir=root.0.join(sub);
            fs::create_dir(&dir)?;
            let image=dir.join("foto.png");
            fs::copy("mark.png",&image)?;
            let convert=json!({"mode":"convert","fmt":"jpg","dest":""});
            work(image.to_str().unwrap(),&convert,None)?;
            work(image.to_str().unwrap(),&convert,None)?;
            assert!(dir.join("foto.jpg").is_file() && dir.join("foto (2).jpg").is_file());
            assert_eq!(fs::read(image)?,fs::read("mark.png")?);
            let archive=work(dir.to_str().unwrap(),&json!({"mode":"pack","fmt":"zip"}),None)?;
            let file=root.0.join(archive);
            assert!(file.is_file());
            let folder=work(file.to_str().unwrap(),&json!({"mode":"extract"}),None)?;
            assert!(root.0.join(folder).join(sub).join("foto.png").is_file());
        }
        assert!(work("https://example.com",&json!({"mode":"download"}),None).is_err());
        Ok(())
    }
    #[test]
    #[ignore="Requires Vulkan"]
    fn adjacent_upscale() -> R<()> {
        let root=stage(&std::env::temp_dir())?;
        let image=root.0.join("ilustração.png");
        fs::copy("mark.png",&image)?;
        for scale in 1..=4 {
        let name=work(image.to_str().unwrap(),&json!({"mode":"upscale","fmt":"png","scale":scale.to_string(),"model":"upscayl-lite-4x"}),None)?;
        let output=fs::read(root.0.join(name))?;
        let dim=|bytes:&[u8],i|u32::from_be_bytes(bytes[i..i+4].try_into().unwrap());
        for i in [16usize,20] {assert_eq!(dim(&output,i),scale*dim(&fs::read(&image)?,i));}
        if scale==1 {assert_ne!(output,fs::read(&image)?);}
        }
        Ok(())
    }
    #[test]
    fn roundtrip() -> R<()> {
        let root = stage(&std::env::temp_dir())?;
        let d = &root.0;
        let dir = d.join("Ação");
        fs::create_dir_all(dir.join("vazia"))?;
        fs::write(dir.join("teste.txt"), "Olá")?;
        fs::write(dir.join(".env"), "test")?;
        let mut v = json!({"mode":"pack","dest":d,"fmt":"zip","private":true});
        work(dir.to_str().unwrap(), &v, None)?;
        let zip = d.join("Ação.zip");
        let b = fs::read(&zip)?;
        stream(&mut &b[4..], &d.join("stream"), None)?;
        assert_eq!(fs::read_to_string(d.join("stream/Ação/teste.txt"))?, "Olá");
        assert!(!d.join("stream/Ação/.env").exists());
        assert!(d.join("stream/Ação/vazia").is_dir());
        for fmt in ["zip", "7z", "tar", "wim"] {
            v["fmt"] = json!(fmt);
            v["password"] = json!(if fmt == "zip" || fmt == "7z" {
                "Senha123!"
            } else {
                ""
            });
            let name = work(dir.to_str().unwrap(), &v, None)?;
            let file = d.join(name);
            let test = d.join(fmt);
            unpack(&file, &test, s(&v, "password"))?;
            assert!(test.join("Ação/teste.txt").exists());
            if !s(&v, "password").is_empty() {
                assert!(unpack(&file, &d.join("wrong"), "bad").is_err());
            }
        }
        fs::write(dir.join("grande"), vec![1u8; 2200000])?;
        let split = json!({"mode":"pack","dest":d,"fmt":"zip","volumeBytes":1_048_576,"level":"0"});
        work(dir.to_str().unwrap(), &split, None)?;
        let part = fs::read_dir(d)?
            .flatten()
            .find(|e| e.path().extension().is_some_and(|x| x == "001"))
            .unwrap();
        unpack(&part.path(), &d.join("parts"), "")?;
        assert_eq!(fs::metadata(d.join("parts/Ação/grande"))?.len(), 2200000);
        assert!(stream(&mut &b[4..b.len() - 10], &d.join("bad"), None).is_err());
        let convert = json!({"mode":"convert","dest":d,"fmt":"7z"});
        work(zip.to_str().unwrap(), &convert, None)?;
        assert!(d.join("Ação (2).7z").is_file());
        media(Path::new("logo.png"), &d.join("img.jpg"), "jpg")?;
        Ok(())
    }
}


