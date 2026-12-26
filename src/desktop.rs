//! The user's own file manager and recycle bin.

use std::path::{Path, PathBuf};

/// Can't be in a file name.
pub fn odd(c: char) -> bool {
    c.is_control() || c == '/' || cfg!(windows) && r#"<>:"|?*\"#.contains(c)
}

/// Shows a folder in whichever file manager the user has set up.
pub fn open(dir: &Path) {
    let dir = dir.to_owned();
    // the shell may take a moment to find the right program
    std::thread::spawn(move || show(&dir));
}

#[cfg(windows)]
fn wide(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    // a list of files ends with two zeros
    p.as_os_str().encode_wide().chain([0, 0]).collect()
}

#[cfg(windows)]
fn show(dir: &Path) {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let (verb, dir) = (wide(Path::new("open")), wide(dir));
    let none = std::ptr::null();
    unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), dir.as_ptr(), none, none, SW_SHOWNORMAL) };
}

/// Whether this program has the rights of an administrator.
#[cfg(windows)]
pub fn admin() -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    static on: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *on.get_or_init(|| unsafe {
        let mut t = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) == 0 {
            return false;
        }
        let (mut e, mut n) = (TOKEN_ELEVATION { TokenIsElevated: 0 }, 0);
        let size = size_of::<TOKEN_ELEVATION>() as u32;
        let ok = GetTokenInformation(t, TokenElevation, &raw mut e as _, size, &mut n) != 0;
        CloseHandle(t);
        ok && e.TokenIsElevated != 0
    })
}

/// Starts Duobug once more as administrator. Windows asks first, and false means that was a no.
#[cfg(windows)]
pub fn raise() -> bool {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let (verb, exe) = (wide(Path::new("runas")), wide(&std::env::current_exe().unwrap_or_default()));
    let none = std::ptr::null();
    unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), exe.as_ptr(), none, none, SW_SHOWNORMAL) as isize > 32 }
}

#[cfg(not(windows))]
pub fn admin() -> bool {
    false
}

#[cfg(not(windows))]
pub fn raise() -> bool {
    false
}

/// Moves it to the recycle bin.
#[cfg(windows)]
pub fn trash(p: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW,
    };
    let from = wide(p);
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16;
    match unsafe { SHFileOperationW(&mut op) } {
        0 if op.fAnyOperationsAborted == 0 => Ok(()),
        n => Err(format!("Windows could not delete it (code {n}). It may be open in another program")),
    }
}

#[cfg(not(windows))]
fn show(dir: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(dir).status();
}

#[cfg(not(windows))]
pub fn trash(p: &Path) -> Result<(), String> {
    match std::process::Command::new("gio").arg("trash").arg(p).output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_owned()),
        Err(_) => Err("There is no trash on this system".into()),
    }
}

/// Where the user's downloads go.
#[cfg(windows)]
pub fn downloads() -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath},
    };
    let mut raw = std::ptr::null_mut();
    let found = unsafe {
        let ok = SHGetKnownFolderPath(&FOLDERID_Downloads, 0, std::ptr::null_mut(), &mut raw) == 0;
        let n = if ok { (0..).take_while(|n| *raw.add(*n) != 0).count() } else { 0 };
        let s = ok.then(|| std::ffi::OsString::from_wide(std::slice::from_raw_parts(raw, n)));
        CoTaskMemFree(raw as _);
        s
    };
    found.map_or_else(|| std::env::home_dir().unwrap_or_default().join("Downloads"), PathBuf::from)
}

#[cfg(not(windows))]
pub fn downloads() -> PathBuf {
    let own = std::process::Command::new("xdg-user-dir").arg("DOWNLOAD").output().ok();
    let own = own.map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim())).filter(|p| p.is_absolute());
    own.unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join("Downloads"))
}

/// Lets Windows know that a file came from someone else, so it checks programs before they run.
pub fn mark(f: &Path) {
    if cfg!(windows) {
        let mut s = f.as_os_str().to_owned();
        s.push(":Zone.Identifier");
        let _ = std::fs::write(s, "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
}
