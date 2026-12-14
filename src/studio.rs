use super::{BUSY, Proxy, R, SeqCst, V, artcraft as art, json, s, send, stage};
use std::{
    path::PathBuf,
    process::Command,
    sync::{LazyLock, Mutex, atomic::AtomicBool},
    thread,
    time::Duration,
};
use tao::platform::windows::WindowExtWindows;
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    UI::WindowsAndMessaging::*,
};

static RESTART: AtomicBool = AtomicBool::new(false);
static QUERY: AtomicBool = AtomicBool::new(false);
static OPENING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static RUNNING: LazyLock<Mutex<Vec<u32>>> = LazyLock::new(Default::default);

pub fn root() -> R<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .ok_or("DeckManager")?
        .to_owned())
}
pub fn editors_open() -> bool {
    OPENING.load(SeqCst) || !RUNNING.lock().unwrap().is_empty()
}
pub fn cancel() {
    STOP.store(true, SeqCst)
}
pub fn check(p: Proxy, all: bool) {
    if QUERY.swap(true, SeqCst) {
        return;
    }
    if let Ok(dir) = root() {
        for id in art::IDS {
            let current = art::installed(&dir, id);
            if current.is_none() && !all {
                continue;
            }
            match art::latest(id) {
                Ok(r) => send(
                    &p,
                    json!({"craftLatest":id,"version":r.version.to_string(),"size":r.bytes,"fixes":r.fixes,"update":current.is_some_and(|v|v<r.version)}),
                ),
                Err(_) => send(&p, json!({"craftLatest":id,"offline":true})),
            }
        }
    }
    QUERY.store(false, SeqCst);
    send(&p, json!({"craftChecked":true}))
}
pub fn install(v: &V, p: &Proxy) -> R<()> {
    let id = s(v, "id");
    if BUSY.swap(true, SeqCst) {
        return Err("Aguarde a tarefa atual.".into());
    }
    STOP.store(false, SeqCst);
    let result = (|| -> R<()> {
        let dir = root()?;
        let r = art::latest(id)?;
        if !s(v, "version").is_empty() && s(v, "version") != r.version.to_string() {
            return Err("A versão mudou. Verifique novamente.".into());
        }
        let old = art::installed(&dir, id);
        if old.as_ref().is_some_and(|v| v >= &r.version) {
            return Err("Versão já instalada.".into());
        }
        let tmp = stage(&dir)?;
        let next = tmp.0.join("next");
        art::prepare(
            &next,
            id,
            &r,
            || STOP.load(SeqCst),
            |n, t| send(p, json!({"craftProgress":id,"doneBytes":n,"totalBytes":t})),
        )?;
        if STOP.load(SeqCst) {
            return Err("Cancelado".into());
        }
        art::commit(&dir, &next, id, &r)?;
        if old.is_some() {
            RESTART.store(true, SeqCst)
        }
        send(
            p,
            json!({"craftDone":id,"version":r.version.to_string(),"restart":old.is_some()}),
        );
        Ok(())
    })();
    BUSY.store(false, SeqCst);
    result
}
pub fn launch(id: &str, p: Proxy, embed: bool, maximize: bool) -> R<()> {
    if RESTART.load(SeqCst) {
        return Err("Reinicie o DeckManager.".into());
    }
    let dir = root()?;
    let version = art::installed(&dir, id).ok_or("Instale o editor primeiro.")?;
    let base = art::safe_dir(&dir, id)?.join(version.to_string());
    let exe = base.join(format!("{id}.exe"));
    if super::linked(&base) || super::linked(&exe) {
        return Err("Caminho inválido.".into());
    }
    if OPENING.swap(true, SeqCst) {
        return Err("Aguarde a abertura.".into());
    }
    let mut child = match Command::new(exe).current_dir(base).spawn() {
        Ok(c) => c,
        Err(e) => {
            OPENING.store(false, SeqCst);
            return Err(e.into());
        }
    };
    let pid = child.id();
    let name = id.to_owned();
    RUNNING.lock().unwrap().push(pid);
    thread::spawn(move || {
        let mut attached = false;
        if embed || maximize {
            let mut prev = 0usize;
            for _ in 0..100 {
                if child.try_wait().ok().flatten().is_some() {
                    break;
                }
                let mut info = Candidate {
                    pid,
                    handle: 0,
                    area: 0,
                };
                unsafe {
                    let _ = EnumWindows(
                        Some(candidate),
                        LPARAM(&mut info as *mut Candidate as isize),
                    );
                }
                if info.handle != 0 && info.handle == prev {
                    if maximize {
                        unsafe {
                            let _ = ShowWindowAsync(HWND(prev as _), SW_MAXIMIZE);
                        }
                        break;
                    }
                    send(&p, json!({"attachEditor":prev,"pid":pid,"name":name}));
                    attached = true;
                    break;
                }
                prev = info.handle;
                thread::sleep(Duration::from_millis(250));
            }
        }
        OPENING.store(false, SeqCst);
        if !attached {
            send(&p, json!({"craftExternal":name,"fallback":embed}))
        }
        let _ = child.wait();
        RUNNING.lock().unwrap().retain(|v| *v != pid);
        send(&p, json!({"editorExit":pid}));
    });
    Ok(())
}
struct Candidate {
    pid: u32,
    handle: usize,
    area: i64,
}
unsafe extern "system" fn candidate(h: HWND, param: LPARAM) -> windows::core::BOOL {
    unsafe {
        let c = &mut *(param.0 as *mut Candidate);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == c.pid && IsWindowVisible(h).as_bool() && GetWindow(h, GW_OWNER).is_err() {
            let mut r = RECT::default();
            if GetWindowRect(h, &mut r).is_ok() {
                let area = i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
                if area > c.area && r.right - r.left >= 580 && r.bottom - r.top >= 360 {
                    c.area = area;
                    c.handle = h.0 as usize
                }
            }
        }
        true.into()
    }
}
pub struct Dock {
    hwnd: HWND,
    pub pid: u32,
    style: i32,
    attached: bool,
    rect: RECT,
}
impl Dock {
    pub fn release(self, maximize: bool) {
        let h = self.hwnd;
        let pid = self.pid;
        drop(self);
        if maximize {
            unsafe {
                let mut owner = 0;
                GetWindowThreadProcessId(h, Some(&mut owner));
                if owner == pid {
                    let _ = ShowWindowAsync(h, SW_MAXIMIZE);
                }
            }
        }
    }
    pub fn valid(&self) -> bool {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(self.hwnd, Some(&mut pid));
            pid == self.pid
        }
    }
    pub fn attach(w: &tao::window::Window, v: &V) -> Option<Self> {
        unsafe {
            let parent = HWND(w.hwnd() as _);
            let h = HWND(v["attachEditor"].as_u64()? as _);
            let mut dock = Self {
                hwnd: h,
                pid: v["pid"].as_u64()? as u32,
                style: 0,
                attached: false,
                rect: RECT::default(),
            };
            if !dock.valid() || !RUNNING.lock().unwrap().contains(&dock.pid) {
                return None;
            }
            GetWindowRect(h, &mut dock.rect).ok()?;
            dock.style = GetWindowLongW(h, GWL_STYLE);
            if dock.style == 0 {
                return None;
            }
            let style = (dock.style as u32
                & !(WS_POPUP | WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZE | WS_MINIMIZE).0)
                | WS_CHILD.0;
            SetWindowLongW(h, GWL_STYLE, style as i32);
            let _ = SetParent(h, Some(parent));
            if !IsChild(parent, h).as_bool() {
                SetWindowLongW(h, GWL_STYLE, dock.style);
                return None;
            }
            dock.attached = true;
            dock.resize(w);
            Some(dock)
        }
    }
    pub fn resize(&self, w: &tao::window::Window) {
        if !self.valid() {
            return;
        }
        let size = w.inner_size();
        let top = (56. * w.scale_factor()).round() as i32;
        if size.height > top as u32 {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOP),
                    0,
                    top,
                    size.width as i32,
                    size.height as i32 - top,
                    SWP_FRAMECHANGED
                        | SWP_ASYNCWINDOWPOS
                        | if self.style as u32 & WS_VISIBLE.0 != 0 {
                            SWP_SHOWWINDOW
                        } else {
                            SWP_NOACTIVATE
                        },
                );
            }
        }
    }
}
impl Drop for Dock {
    fn drop(&mut self) {
        if !self.attached || !self.valid() {
            return;
        }
        unsafe {
            let r = self.rect;
            let _ = SetParent(self.hwnd, None);
            SetWindowLongW(self.hwnd, GWL_STYLE, self.style);
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOP),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED
                    | SWP_ASYNCWINDOWPOS
                    | if self.style as u32 & WS_VISIBLE.0 != 0 {
                        SWP_SHOWWINDOW
                    } else {
                        SWP_NOACTIVATE
                    },
            );
        }
    }
}
#[test]
#[ignore = "Windows UI"]
fn dock_roundtrip() {
    use tao::{
        event_loop::EventLoopBuilder, platform::windows::EventLoopBuilderExtWindows,
        window::WindowBuilder,
    };
    let events = EventLoopBuilder::<()>::with_user_event()
        .with_any_thread(true)
        .build();
    let window = || {
        WindowBuilder::new()
            .with_visible(false)
            .build(&events)
            .unwrap()
    };
    let parent = window();
    let child = window();
    let pid = std::process::id();
    let input = json!({"pid":pid,"attachEditor":child.hwnd() as usize});
    let h = HWND(child.hwnd() as _);
    let p = HWND(parent.hwnd() as _);
    let before = unsafe { GetWindowLongW(h, GWL_STYLE) };
    assert!(Dock::attach(&parent, &input).is_none());
    assert_eq!(before, unsafe { GetWindowLongW(h, GWL_STYLE) });
    RUNNING.lock().unwrap().push(pid);
    let dock = Dock::attach(&parent, &input).unwrap();
    assert!(unsafe { IsChild(p, h).as_bool() });
    drop(dock);
    child.set_visible(false);
    assert!(!unsafe { IsChild(p, h).as_bool() });
    assert_eq!(before, unsafe { GetWindowLongW(h, GWL_STYLE) });
    RUNNING.lock().unwrap().retain(|v| *v != pid);
}
#[test]
#[ignore = "Explicit GUI test with a verified portable SoundCraft build"]
fn soundcraft_dock() -> R<()> {
    use tao::{
        event_loop::EventLoopBuilder, platform::windows::EventLoopBuilderExtWindows,
        window::WindowBuilder,
    };
    let events = EventLoopBuilder::<()>::with_user_event()
        .with_any_thread(true)
        .build();
    let parent = WindowBuilder::new().with_visible(false).build(&events)?;
    let dir =
        std::path::Path::new("target/test147/engines/artcraft/soundcraft/0.21.0").canonicalize()?;
    let mut child = Command::new(dir.join("soundcraft.exe"))
        .current_dir(dir)
        .spawn()?;
    let pid = child.id();
    let mut prev = 0;
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(250));
        if child.try_wait()?.is_some() {
            return Err("SoundCraft exited".into());
        }
        let mut info = Candidate {
            pid,
            handle: 0,
            area: 0,
        };
        unsafe {
            EnumWindows(
                Some(candidate),
                LPARAM(&mut info as *mut Candidate as isize),
            )?;
        }
        if info.handle != 0 && prev == info.handle {
            RUNNING.lock().unwrap().push(pid);
            let input = json!({"pid":pid,"attachEditor":prev});
            let h = HWND(prev as _);
            let p = HWND(parent.hwnd() as _);
            let dock = Dock::attach(&parent, &input);
            thread::sleep(Duration::from_millis(600));
            let success = dock.is_some() && unsafe { IsChild(p, h).as_bool() };
            if let Some(d) = dock {
                d.release(true)
            }
            thread::sleep(Duration::from_millis(700));
            let maximized = unsafe { IsZoomed(h).as_bool() };
            let mut owner = 0;
            unsafe {
                GetWindowThreadProcessId(h, Some(&mut owner));
            }
            let restored = owner == pid && !unsafe { IsChild(p, h).as_bool() };
            if restored {
                unsafe {
                    PostMessageW(Some(h), WM_CLOSE, Default::default(), Default::default())?;
                }
            }
            for _ in 0..50 {
                if child.try_wait()?.is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            RUNNING.lock().unwrap().retain(|v| *v != pid);
            assert!(success && restored && maximized && child.try_wait()?.is_some());
            return Ok(());
        }
        prev = info.handle;
    }
    Err("No editor window".into())
}
