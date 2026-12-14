use super::*;
use std::sync::atomic::AtomicU32;
use tao::platform::windows::WindowExtWindows;
use windows::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::PCWSTR,
};
const MSG: u32 = WM_APP + 410;
static LANG: AtomicU32 = AtomicU32::new(0);
static RESTART: AtomicU32 = AtomicU32::new(0);
pub static ENABLED: AtomicBool = AtomicBool::new(false);
fn event(cmd: &str) {
    if let Some(ui) = UI.get() {
        send(ui, json!({"tray":cmd}))
    }
}
unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if msg == MSG {
            match l.0 as u32 {
                WM_LBUTTONUP => event("show"),
                NIN_BALLOONUSERCLICK => event("inbox"),
                WM_RBUTTONUP => {
                    if let Ok(menu) = CreatePopupMenu() {
                        let mut point = POINT::default();
                        let _ = GetCursorPos(&mut point);
                        let lang = LANG.load(SeqCst) as usize;
                        for (i, key) in [
                            ["Abrir DeckManager", "Open DeckManager", "Abrir DeckManager"],
                            ["Notificações", "Notifications", "Notificaciones"],
                            ["Sair", "Exit", "Salir"],
                        ]
                        .iter()
                        .enumerate()
                        {
                            let name: Vec<u16> = key[lang].encode_utf16().chain([0]).collect();
                            let _ = AppendMenuW(menu, MF_STRING, i + 1, PCWSTR(name.as_ptr()));
                        }
                        let _ = SetForegroundWindow(hwnd);
                        let choice = TrackPopupMenu(
                            menu,
                            TPM_RETURNCMD | TPM_RIGHTBUTTON,
                            point.x,
                            point.y,
                            None,
                            hwnd,
                            None,
                        )
                        .0;
                        let _ = DestroyMenu(menu);
                        match choice {
                            1 => event("show"),
                            2 => event("inbox"),
                            3 => event("exit"),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            return LRESULT(0);
        }
        if msg == RESTART.load(SeqCst) && msg != 0 && ENABLED.load(SeqCst) {
            event("restore")
        }
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(callback), id);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}
fn put<const N: usize>(array: &mut [u16; N], s: &str) {
    for (slot, c) in array.iter_mut().take(N - 1).zip(s.encode_utf16()) {
        *slot = c;
    }
}
pub struct Tray {
    data: NOTIFYICONDATAW,
    present: bool,
    ready: bool,
}
impl Tray {
    pub fn new(window: &tao::window::Window) -> Self {
        unsafe {
            let hwnd = HWND(window.hwnd() as _);
            let mut data = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 72,
                uCallbackMessage: MSG,
                ..Default::default()
            };
            put(&mut data.szTip, "DeckManager");
            let module = HINSTANCE(GetWindowLongPtrW(hwnd, GWLP_HINSTANCE) as _);
            data.hIcon = LoadIconW(Some(module), PCWSTR(32512usize as _)).unwrap_or_default();
            RESTART.store(
                RegisterWindowMessageW(windows::core::w!("TaskbarCreated")),
                SeqCst,
            );
            let ready = SetWindowSubclass(hwnd, Some(callback), 72, 0).as_bool();
            Self {
                data,
                present: false,
                ready,
            }
        }
    }
    pub fn configure(&mut self, enabled: bool, lang: &str, reset: bool) {
        LANG.store(
            match lang {
                "en" => 1,
                "es" => 2,
                _ => 0,
            },
            SeqCst,
        );
        if reset {
            self.present = false;
        }
        if enabled && self.ready && !self.present {
            self.data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
            self.present = unsafe { Shell_NotifyIconW(NIM_ADD, &self.data).as_bool() };
        } else if !enabled && self.present {
            self.remove()
        }
        ENABLED.store(self.present, SeqCst);
    }
    pub fn balloon(&self, message: &str) {
        if !self.present {
            return;
        }
        let mut data = self.data;
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        put(&mut data.szInfoTitle, "DeckManager");
        put(&mut data.szInfo, message);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }
    pub fn remove(&mut self) {
        if self.present {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            }
            self.present = false;
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
    }
}
