#![windows_subsystem = "windows"]
#[path="../modules.rs"]
#[allow(dead_code)]
mod modules;
#[path="../artcraft.rs"]
#[allow(dead_code)]
mod artcraft;
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File},
    io::{Read, Write},
    os::windows::{ffi::OsStrExt, fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    thread,
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::WindowBuilderExtWindows,
    window::WindowBuilder,
};
use windows::Win32::{System::Com::*, UI::Shell::*};
type R<T> = Result<T, Box<dyn std::error::Error>>;
const VERSION: &str = env!("CARGO_PKG_VERSION");
static CANCEL: AtomicBool = AtomicBool::new(false);
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDiskFreeSpaceExW(
        path: *const u16,
        free: *mut u64,
        total: *mut u64,
        unused: *mut u64,
    ) -> i32;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: isize,
        sub: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut u16,
        len: *mut u32,
    ) -> i32;
}
fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}
fn existing() -> Option<PathBuf> {
    let mut buffer = [0u16; 1024];
    let mut len = 2048;
    let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DeckManager".as_ref());
    let name = wide("InstallLocation".as_ref());
    if unsafe {
        RegGetValueW(
            0x80000001u32 as i32 as isize,
            sub.as_ptr(),
            name.as_ptr(),
            2,
            std::ptr::null_mut(),
            buffer.as_mut_ptr(),
            &mut len,
        )
    } != 0
    {
        return None;
    }
    let path = PathBuf::from(String::from_utf16_lossy(
        &buffer[..buffer.iter().position(|c| *c == 0)?],
    ));
    (path.ends_with("DeckManager") && path.join("DeckManager.exe").is_file()).then_some(path)
}
fn free(path: &Path) -> u64 {
    let Some(p) = path.ancestors().find(|p| p.is_dir()) else {
        return 0;
    };
    let mut n = 0;
    unsafe {
        GetDiskFreeSpaceExW(
            wide(p.as_os_str()).as_ptr(),
            &mut n,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
    }
    n
}
fn browse() -> R<Option<PathBuf>> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(
            dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR,
        )?;
        if dialog.Show(None).is_err() {
            return Ok(None);
        }
        let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let value = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        let mut dest = PathBuf::from(value?);
        if !dest.ends_with("DeckManager") {
            dest.push("DeckManager")
        }
        Ok(Some(dest))
    }
}
fn archive() -> R<zip::ZipArchive<std::io::Cursor<Vec<u8>>>> {
    let mut bytes=Vec::new();
    File::open(env::current_exe()?)?.take(modules::CORE).read_to_end(&mut bytes)?;
    let end=modules::CORE as usize-16;
    if bytes.len()!=end+16 || &bytes[end..end+8]!=b"DMCORE01"{return Err("Instalador incompleto".into())}
    let start=u32::from_le_bytes(bytes[end+8..end+12].try_into()?) as usize;
    let length=u32::from_le_bytes(bytes[end+12..].try_into()?) as usize;
    let core=bytes[..end].get(start..start+length).ok_or("Pacote inválido")?;
    Ok(zip::ZipArchive::new(std::io::Cursor::new(core.to_vec()))?)
}
fn offline()->bool{env::current_exe().and_then(fs::metadata).is_ok_and(|f|f.len()>modules::CORE)}
fn skip(name: &str, keep: bool) -> bool {
    keep && name.starts_with("engines/clamav/")
}
fn required(path: &Path) -> R<u64> {
    let keep = path.join("engines/clamav/clamscan.exe").is_file();
    let mut zip = archive()?;
    let mut size = 0;
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        if !skip(&f.name()?, keep) {
            size += f.size()
        }
    }
    Ok(size)
}
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn stage(parent: &Path) -> R<Temp> {
    let path = parent.join(format!(".deckmanager-install-{}", std::process::id()));
    fs::create_dir(&path)?;
    Ok(Temp(path))
}
fn check_folder(path: &Path, test: bool) -> R<()> {
    if !path.is_absolute()
        || path.parent().is_none()
        || (!test && !path.ends_with("DeckManager"))
        || path.as_os_str().encode_wide().count() > 175
    {
        return Err("Escolha uma pasta local com um caminho mais curto.".into());
    }
    if path.exists() {
        let linked =
            |p: &Path| fs::symlink_metadata(p).is_ok_and(|m| m.file_attributes() & 1024 != 0);
        if linked(path)
            || linked(&path.join("engines"))
            || (!path.join("DeckManager.exe").is_file() && fs::read_dir(path)?.next().is_some())
        {
            return Err("Selecione uma pasta vazia ou uma instalação do DeckManager.".into());
        }
    }
    Ok(())
}
fn install(path: &Path, desktop: bool, test: bool, keys:Vec<String>, progress: impl Fn(Value)) -> R<()> {
    check_folder(path, test)?;
    let exe = path.join("DeckManager.exe");
    if exe.exists() && File::options().write(true).open(&exe).is_err() {
        return Err(
            "Feche o DeckManager, inclusive na bandeja do Windows, e tente novamente.".into(),
        );
    }
    let (craft,keys):(Vec<_>,Vec<_>)=keys.into_iter().partition(|k|artcraft::IDS.contains(&k.as_str()));
    if keys.is_empty() && craft.is_empty() && !env::args().any(|s|s=="/UPDATE"){return Err("Selecione uma ferramenta.".into())}
    let core=required(path)?;let cost=modules::cost(path,&keys);let total=core+cost;
    if env::args().any(|s|s=="/UPDATE"){progress(json!({"updateTotal":total}))}
    if total == 0 || free(path) < total + 16 * 1024 * 1024+cost.min(181000000) {
        return Err("Não há espaço suficiente. Escolha outra unidade.".into());
    }
    let keep = path.join("engines/clamav/clamscan.exe").is_file();
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    let tmp = stage(parent)?;
    let next = tmp.0.join("new");
    let old = tmp.0.join("old");
    let mut zip = archive()?;
    let mut buf = vec![0; 262144];
    let mut done = 0u64;
    let mut last = 0;
    let mut entries = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if skip(&f.name()?, keep) {
            continue;
        }
        let relative = f.enclosed_name().ok_or("Pacote inválido")?.to_owned();
        if f.is_symlink() || f.is_dir() {
            return Err("Entrada inválida".into());
        }
        let out = next.join(&relative);
        fs::create_dir_all(out.parent().unwrap())?;
        let mut writer = File::create(&out)?;
        loop {
            if CANCEL.load(SeqCst) {
                return Err("Cancelado".into());
            }
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n])?;
            done += n as u64;
            let tick = done * 400 / total;
            if tick > last {
                progress(
                    json!({"done":done,"file":relative.file_name().unwrap().to_string_lossy(),"group":f.name()?.split('/').nth(1).unwrap_or("app")}),
                );
                last = tick;
            }
        }
        if relative != Path::new("register.exe") {
            entries.push(relative)
        }
    }
    if done != core || !next.join("DeckManager.exe").is_file() {
        return Err("Pacote incompleto".into());
    }
    if CANCEL.load(SeqCst) {
        return Err("Cancelado".into());
    }
    let exe=env::current_exe()?;
    let mut base=done;
    let mut prior=String::new();
    let mut prev=0;
    let mut notify=|group:&str,n:u64|{
        if prior!=group {base+=prev;prior=group.to_owned();}
        prev=n;
        if n==0 || (base+n)*400/total>last {
            progress(json!({"done":base+n,"group":group,"file":if n==0{"Preparando componente…"}else{"Instalando componente…"}}));
            last=(base+n)*400/total;
        }
    };
    entries.extend(modules::prepare(path,&next,&keys,offline().then_some(exe.as_path()),||CANCEL.load(SeqCst),&mut notify)?);
    if CANCEL.load(SeqCst){return Err("Cancelado".into())}
    for id in craft{
        if artcraft::installed(path,&id).is_some(){continue}
        if CANCEL.load(SeqCst){return Err("Cancelado".into())}
        progress(json!({"craft":id,"received":0,"total":0}));
        let release=artcraft::latest(&id)?;
        entries.extend(artcraft::prepare(&next,&id,&release,||CANCEL.load(SeqCst),|n,t|progress(json!({"craft":id,"received":n,"total":t})))?);
    }
    let source=PathBuf::from("engines/source.txt");
    fs::write(next.join(&source),if offline(){exe.to_string_lossy().to_string()}else{String::new()})?;
    entries.push(source);
    progress(json!({"commit":true}));
    let mut applied = Vec::<PathBuf>::new();
    let result = (|| -> R<()> {
        for rel in entries.into_iter().chain([PathBuf::from("Uninstall.exe")]) {
            let dest = path.join(&rel);
            let back = old.join(&rel);
            let folder = dest.parent().unwrap();
            for ancestor in folder.ancestors().take_while(|p| *p != parent) {
                if fs::symlink_metadata(ancestor).is_ok_and(|m| m.file_attributes() & 1024 != 0) {
                    return Err("Pasta vinculada. Escolha outro destino.".into());
                }
            }
            fs::create_dir_all(folder)?;
            if dest.exists() {
                if !dest.is_file() {
                    return Err("Destino ocupado.".into());
                }
                fs::create_dir_all(back.parent().unwrap())?;
                fs::rename(&dest, &back)
                    .map_err(|_| "Feche o DeckManager pela bandeja e tente novamente.")?;
            }
            applied.push(rel.clone());
            if rel != Path::new("Uninstall.exe") {
                fs::rename(next.join(rel), dest)?
            }
        }
        let mut reg = Command::new(next.join("register.exe"));
        reg.creation_flags(0x08000000);
        if test {
            reg.arg("/TESTONLY");
        }
        if env::args().any(|s|s=="/UPDATE"){reg.arg("/UPDATE");}
        if !desktop {
            reg.arg("/NODESKTOP");
        }
        if !reg
            .raw_arg(format!("/D={}", path.display()))
            .status()?
            .success()
            || !path.join("Uninstall.exe").is_file()
        {
            return Err("Não foi possível registrar a instalação.".into());
        }
        Ok(())
    })();
    if result.is_err() {
        let mut failed = false;
        for rel in applied.iter().rev() {
            let dest = path.join(rel);
            let back = old.join(rel);
            let _ = fs::remove_file(&dest);
            if back.exists() && fs::rename(back, dest).is_err() {
                failed = true
            }
        }
        if failed {
            let backup = tmp.0.display().to_string();
            std::mem::forget(tmp);
            return Err(format!("Cópia de recuperação em {backup}").into());
        }
    }
    result
}
fn auto_update(path:&Path,test:bool,progress:impl Fn(Value))->R<()> {
    let exe=path.join("DeckManager.exe");
    if !exe.is_file(){return Err("Instalação não encontrada. Abra o instalador manualmente.".into())}
    for _ in 0..150 {
        if File::options().write(true).open(&exe).is_ok(){break}
        thread::sleep(std::time::Duration::from_millis(100));
    }
    let file=path.join("engines/tools.json");
    let mut keys:Vec<String>=if file.try_exists()? {
        serde_json::from_slice(&fs::read(file)?)?
    } else {
        modules::state(path)["tools"].as_object().unwrap().iter()
            .filter(|(_,t)|t["selected"]==true).map(|(k,_)|k.clone()).collect()
    };
    keys.retain(|k| k != "player");
    if keys.iter().any(|k|!modules::TOOLS.contains(&k.as_str())){return Err("Seleção de ferramentas inválida.".into())}
    install(path,false,test,keys,progress)
}
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let test = args.iter().any(|a| a == "/TESTONLY");
    let smoke = args.iter().any(|a| a == "--check-ui");
    let preview = args.iter().any(|a| a == "--preview");
    let local = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap());
    let prev = existing();
    let locked = prev.is_some();
    let mut path = prev.unwrap_or_else(|| local.join("Programs").join("DeckManager"));
    let updating=args.iter().any(|a|a=="/UPDATE")&&!preview&&!smoke;
    if updating && test {
        path=args.iter().find_map(|s|s.strip_prefix("/D=")).map(PathBuf::from).unwrap_or_else(||std::process::exit(2));
    }
    let prefs:Value=fs::read(local.join("DeckManager/preferences.json")).ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or_default();
    let lang=match args.iter().find_map(|a|a.strip_prefix("/LANG=")).or(prefs["prefs"]["lang"].as_str()){
        Some("en")=>"en",Some("es")=>"es",_=>"pt-BR"
    };
    if !updating && test && args.iter().any(|a| a == "/S") {
        let Some(dest) = args.iter().find_map(|s| s.strip_prefix("/D=")) else {
            std::process::exit(2)
        };
        if args.iter().any(|a| a == "--cancel-test") {
            CANCEL.store(true, SeqCst)
        }
        let result = install(Path::new(dest), false, true, args.iter().find_map(|s|s.strip_prefix("/TOOLS=")).unwrap_or(&modules::DEFAULTS.join(",")).split(',').map(String::from).collect(), |_| {});
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    let events = EventLoopBuilder::<Value>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_inner_size(if updating{LogicalSize::new(560,350)}else{LogicalSize::new(724, 618)})
        .with_visible(false)
        .with_title("DeckManager · Instalação")
        .with_window_icon(
            tao::window::Icon::from_rgba(include_bytes!("../../mark.rgba").to_vec(), 64, 64).ok(),
        )
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_resizable(false)
        .with_theme(Some(tao::window::Theme::Dark))
        .build(&events)
        .unwrap();
    if let Some(m) = window.current_monitor() {
        let pos = m.position();
        let area = m.size();
        let size = window.outer_size();
        window.set_outer_position(tao::dpi::PhysicalPosition::new(
            pos.x + area.width.saturating_sub(size.width) as i32 / 2,
            pos.y + area.height.saturating_sub(size.height) as i32 / 2,
        ));
    }
    let proxy = events.create_proxy();
    let ipc = proxy.clone();
    if smoke {
        thread::spawn(|| {
            thread::sleep(std::time::Duration::from_secs(14));
            std::process::exit(2)
        });
    }
    let mut context = wry::WebContext::new(Some(local.join("DeckManager/SetupWebView")));
    let view = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_background_color((17, 17, 20, 255))
        .with_ipc_handler(move |req| {
            if let Ok(v) = serde_json::from_str::<Value>(req.body()) {
                let _ = ipc.send_event(v);
            }
        })
        .with_navigation_handler(|s| s == "about:blank" || s.starts_with("data:text/html;"))
        .with_initialization_script(&format!("window.craftIcons={};",artcraft::icons()))
        .with_html(if updating {
            include_str!("../../release-tools/update.html").replace("/*UPDATE_VIEW*/",include_str!("../update-view.js")).replace("@LANG@",lang)
        }else{include_str!("../../release-tools/setup.html").to_string()}.replace("@VERSION@", VERSION))
        .build(&window)
        .unwrap();
    let mut busy = false;
    let mut finished = false;
    let mut commit = false;
    events.run(move|e,_,flow|{
        *flow=ControlFlow::Wait;
        let v=match e{Event::UserEvent(v)=>v,Event::WindowEvent{event:WindowEvent::CloseRequested,..}=>json!({"cmd":"close"}),_=>return};
        let tell=|data:Value|{let _=view.evaluate_script(&format!("receive({data})"));};
        let info=|p:&Path|json!({"craftInstalled":artcraft::inventory(p),"modules":modules::state(p),"offline":offline(),"path":p,"locked":locked,"size":required(p).unwrap_or(if preview{1050000000}else{0}),"free":free(p),"existing":p.join("DeckManager.exe").exists(),"smoke":smoke,"preview":preview});
        match v["cmd"].as_str().unwrap_or(""){
            "ready" if updating=>{
                if busy||finished{return}
                busy=true;
                if !test{window.set_visible(true);window.set_focus();}
                let tx=proxy.clone();let dir=path.clone();
                thread::spawn(move||{
                    let res=auto_update(&dir,test,|n|{let _=tx.send_event(n);});
                    let _=tx.send_event(match res{Ok(())=>json!({"finished":true}),Err(e)=>json!({"error":e.to_string()})});
                });
            }
            "ready"=>{tell(info(&path));if !smoke{window.set_visible(true);window.set_focus();}}
            "diagnostic" if smoke=>{eprintln!("{v}");}
            "checked" if smoke=>std::process::exit(0),
            "drag"=>{let _=window.drag_window();}
            "min"=>window.set_minimized(true),
            "close" if updating&&(busy||finished)=>{},
            "close" if !busy=>*flow=ControlFlow::Exit,
            "close" if !commit=>tell(json!({"ask":true})),
            "cancel" if busy&&!commit=>CANCEL.store(true,SeqCst),
            "browse" if !updating&&!locked&&!busy&&!finished=>{
                let tx=proxy.clone();
                thread::spawn(move||{if let Ok(Some(dir))=browse(){let _=tx.send_event(json!({"picked":dir}));}});
            }
            "start" if !updating&&!busy&&!finished&&!preview&&!smoke=>{
                busy=true;commit=false;CANCEL.store(false,SeqCst);
                let tx=proxy.clone();let dir=path.clone();
                thread::spawn(move||{
                    let res=install(&dir,v["desktop"]==true,test,serde_json::from_value(v["tools"].clone()).unwrap_or_default(),|n|{let _=tx.send_event(n);});
                    let _=tx.send_event(match res{Ok(())=>json!({"finished":true}),Err(e)=>json!({"error":e.to_string()})});
                });
            }
            "launch" if finished=>{
                let mut app=Command::new(path.join("DeckManager.exe"));
                app.current_dir(&path);
                if updating {
                    app.arg("--updated");
                    if test {
                        let status=app.arg("--check-ui").status();
                        eprintln!("Restart: {status:?}");
                        std::process::exit(if status.is_ok_and(|s|s.success()){0}else{3})
                    }
                }
                if app.spawn().is_ok(){*flow=ControlFlow::Exit}else{
                    if updating{finished=false}
                    tell(json!({"launchError":true}))
                }
            }
            ""=>{
                if let Some(p)=v["picked"].as_str(){if !busy&&!locked&&!finished{path=p.into();tell(info(&path))}return}
                if v["commit"]==true{commit=true}
                if v["finished"]==true{
                    busy=false;finished=true;
                    if updating {
                        let tx=proxy.clone();
                        thread::spawn(move||{
                            thread::sleep(std::time::Duration::from_millis(800));
                            let _=tx.send_event(json!({"cmd":"launch"}));
                        });
                    }
                }
                if updating&&test&&v["error"].is_string(){eprintln!("{v}");std::process::exit(1)}
                if v["error"].is_string(){busy=false;commit=false;}
                tell(v)
            }
            _=>{}
        }
    })
}
