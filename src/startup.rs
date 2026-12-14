//! User-controlled Windows sign-in shortcut. No machine-wide setting.
use super::{R, linked};
use std::{fs, path::Path};
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
    core::{HSTRING, Interface},
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
fn shortcut(folder: &Path, exe: &Path, desired: Option<bool>) -> R<bool> {
    let path = folder.join("DeckManager - Startup.lnk");
    let file = HSTRING::from(path.as_path());
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let store: IPersistFile = link.cast()?;
        if path.try_exists()? {
            if linked(&path) {
                return Err("Atalho inválido".into());
            }
            store.Load(&file, STGM_READ)?;
            let mut buf = [0u16; 32768];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
            let target = String::from_utf16(
                &buf[..buf.iter().position(|&x| x == 0).ok_or("Atalho inválido")?],
            )?;
            if !target.eq_ignore_ascii_case(&exe.to_string_lossy()) {
                return Err("Outro atalho".into());
            }
            if desired == Some(false) {
                fs::remove_file(path)?;
                return Ok(false);
            }
            return Ok(true);
        }
        if desired != Some(true) {
            return Ok(false);
        }
        link.SetPath(&HSTRING::from(exe))?;
        link.SetWorkingDirectory(&HSTRING::from(exe.parent().ok_or("Caminho")?))?;
        store.Save(&file, true)?;
    }
    Ok(true)
}
fn run(desired: Option<bool>) -> R<bool> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apt = Apartment;
        let raw = SHGetKnownFolderPath(
            &FOLDERID_Startup,
            if desired == Some(true) {
                KF_FLAG_CREATE
            } else {
                KF_FLAG_DEFAULT
            },
            None,
        )?;
        let folder = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        shortcut(Path::new(&folder?), &std::env::current_exe()?, desired)
    }
}
pub fn state(desired: Option<bool>) -> Option<bool> {
    std::thread::spawn(move || run(desired).ok())
        .join()
        .ok()
        .flatten()
}
#[test]
fn isolated_shortcut() -> R<()> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? }
    let _apt = Apartment;
    let tmp = super::stage(&std::env::temp_dir())?;
    let exe = std::env::current_exe()?;
    assert!(!shortcut(&tmp.0, &exe, None)?);
    assert!(shortcut(&tmp.0, &exe, Some(true))?);
    assert!(shortcut(&tmp.0, &exe, None)?);
    assert!(shortcut(&tmp.0, &exe.with_file_name("other.exe"), Some(false)).is_err());
    assert!(!shortcut(&tmp.0, &exe, Some(false))?);
    assert!(!shortcut(&tmp.0, &exe, None)?);
    Ok(())
}
