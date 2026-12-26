//! The screen, mouse and keyboard of this PC, for a friend's agent that was let in to use them.
//! It never touches Duobug's own window, or it could say yes to itself.
#![cfg_attr(not(windows), allow(dead_code))]

use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use crate::remote::Act;

/// Only Windows for now. The agent's own PC can run anything.
pub const able: bool = cfg!(windows);

/// Text, and a jpeg in base64.
pub type Seen = Result<(String, Option<String>), String>;

/// The part of the desktop the agent saw last, and how large its picture was.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct View {
    n: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    pw: i32,
    ph: i32,
}

#[derive(Default)]
pub struct Eyes {
    view: Option<View>,
    /// the window that was in front before ours, to go back to after a yes
    last: isize,
}

impl View {
    fn new(n: usize, x: i32, y: i32, w: i32, h: i32) -> Self {
        let (pw, ph) = fit(w, h);
        Self { n, x, y, w, h, pw, ph }
    }

    /// From a place in the picture to one on the desktop.
    fn at(&self, x: i32, y: i32) -> Result<(i32, i32), String> {
        if !(0..self.pw).contains(&x) || !(0..self.ph).contains(&y) {
            return Err(format!("{x}, {y} is outside the picture, which is {}x{}.", self.pw, self.ph));
        }
        Ok((self.x + (x * self.w + self.w / 2) / self.pw, self.y + (y * self.h + self.h / 2) / self.ph))
    }
}

/// The size agents see without shrinking it again, which would move every place in it.
fn fit(w: i32, h: i32) -> (i32, i32) {
    let (a, b) = (w.max(1) as f64, h.max(1) as f64);
    let k = (1568.0 / a.max(b)).min((1_100_000.0 / (a * b)).sqrt()).min(1.0);
    (((a * k) as i32).max(1), ((b * k) as i32).max(1))
}

/// "ctrl+shift+s" as the key numbers of Windows, in the order they go down.
fn keys(s: &str) -> Result<Vec<u16>, String> {
    let s = s.trim().to_lowercase();
    let held = |k: &str| {
        Some(match k {
            "ctrl" | "control" => 0x11,
            "shift" => 0x10,
            "alt" => 0x12,
            "win" | "windows" | "super" | "meta" | "cmd" => 0x5b,
            _ => return None,
        })
    };
    let mut out = vec![];
    let mut parts = s.split('+').map(str::trim).peekable();
    while let Some(k) = parts.next() {
        let last = parts.peek().is_none();
        let code = match (held(k), k) {
            (Some(c), _) => c,
            _ if !last => return Err(format!("{k} can't be held. Only ctrl, shift, alt and win go before another key.")),
            (_, "enter" | "return") => 0x0d,
            (_, "esc" | "escape") => 0x1b,
            (_, "tab") => 0x09,
            (_, "space") => 0x20,
            (_, "backspace") => 0x08,
            (_, "delete" | "del") => 0x2e,
            (_, "insert") => 0x2d,
            (_, "home") => 0x24,
            (_, "end") => 0x23,
            (_, "pageup") => 0x21,
            (_, "pagedown") => 0x22,
            (_, "left") => 0x25,
            (_, "up") => 0x26,
            (_, "right") => 0x27,
            (_, "down") => 0x28,
            (_, "menu") => 0x5d,
            (_, "plus" | "=") => 0xbb,
            (_, "minus" | "-") => 0xbd,
            (_, ",") => 0xbc,
            (_, ".") => 0xbe,
            (_, "/") => 0xbf,
            _ => match (k.as_bytes(), k.strip_prefix('f').and_then(|n| n.parse::<u16>().ok())) {
                ([c], _) if c.is_ascii_alphanumeric() => c.to_ascii_uppercase() as u16,
                (_, Some(n @ 1..=24)) => 0x6f + n,
                _ => return Err(format!("There is no key called {k}.")),
            },
        };
        out.push(code);
    }
    Ok(out)
}

/// Does one thing and looks at what came of it. One at a time, and it ends early once `off` is set.
#[cfg(windows)]
pub fn run(act: &Act, eyes: &Mutex<Eyes>, off: &AtomicBool) -> Seen {
    win::run(act, &mut eyes.lock().unwrap_or_else(|e| e.into_inner()), off)
}

#[cfg(not(windows))]
pub fn run(_: &Act, _: &Mutex<Eyes>, _: &AtomicBool) -> Seen {
    Err("Duobug can't use the screen of this system yet, only of Windows.".into())
}

#[cfg(windows)]
mod win {
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::sleep;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    use super::{Eyes, Seen, View, keys};
    use crate::remote::Act;

    const stopped: &str = "You were stopped.";

    fn ms(n: u64) {
        sleep(Duration::from_millis(n));
    }

    pub fn run(act: &Act, eyes: &mut Eyes, off: &AtomicBool) -> Seen {
        let over = || off.load(Ordering::Relaxed);
        if over() {
            return Err(stopped.into());
        }
        if let Act::Look { screen, part, secs } = act {
            for _ in 0..secs * 10 {
                if over() {
                    return Err(stopped.into());
                }
                ms(100);
            }
            return look(eyes, *screen, *part);
        }
        let v = eyes.view.ok_or("Use look_at_screen first.")?;
        match act {
            Act::Click { x, y, button, times, .. } => {
                let at = v.at(*x, *y)?;
                let (down, up) = side(button)?;
                clear(eyes, Some(at))?;
                go(at)?;
                ms(40);
                for _ in 0..(*times).clamp(1, 3) {
                    mouse(down, 0)?;
                    ms(30);
                    mouse(up, 0)?;
                    ms(50);
                }
            }
            Act::Drag { x, y, to_x, to_y } => {
                let (a, b) = (v.at(*x, *y)?, v.at(*to_x, *to_y)?);
                let (down, up) = side("left")?;
                clear(eyes, Some(b))?;
                clear(eyes, Some(a))?;
                go(a)?;
                ms(40);
                mouse(down, 0)?;
                let mut moved = Ok(());
                for n in 1..=25 {
                    if over() {
                        break;
                    }
                    ms(12);
                    moved = go((a.0 + (b.0 - a.0) * n / 25, a.1 + (b.1 - a.1) * n / 25));
                }
                ms(60);
                // whatever happened, the button must not stay down
                mouse(up, 0)?;
                moved?;
            }
            Act::Scroll { x, y, by } => {
                let at = v.at(*x, *y)?;
                clear(eyes, Some(at))?;
                go(at)?;
                for _ in 0..by.unsigned_abs().min(50) {
                    mouse(MOUSEEVENTF_WHEEL, -120 * by.signum())?;
                    ms(15);
                }
            }
            Act::Type { text } => {
                clear(eyes, None)?;
                for (n, c) in text.replace("\r\n", "\n").chars().enumerate() {
                    if over() || ours(unsafe { GetForegroundWindow() }) {
                        return Err(format!("Stopped after {n} characters, another window came to the front."));
                    }
                    match c {
                        '\n' => press(&[VK_RETURN])?,
                        '\t' => press(&[VK_TAB])?,
                        c => {
                            for u in c.encode_utf16(&mut [0; 2]) {
                                key(0, *u, KEYEVENTF_UNICODE)?;
                                key(0, *u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)?;
                            }
                        }
                    }
                    ms(4);
                }
            }
            Act::Keys { keys: k, times } => {
                let all = keys(k)?;
                for _ in 0..(*times).clamp(1, 50) {
                    if over() {
                        return Err(stopped.into());
                    }
                    clear(eyes, None)?;
                    press(&all)?;
                    ms(40);
                }
            }
            _ => return Err("Not something for the screen".into()),
        }
        ms(600);
        if over() {
            return Err(stopped.into());
        }
        look(eyes, 0, None)
    }

    fn look(eyes: &mut Eyes, screen: usize, part: Option<[i32; 4]>) -> Seen {
        let all = screens();
        let n = if screen > 0 { screen } else { eyes.view.map_or(1, |v| v.n) };
        let v = *all.get(n - 1).ok_or(format!("There is no screen {n}, only {}.", all.len()))?;
        let front = unsafe { GetForegroundWindow() };
        if !front.is_null() && !ours(front) {
            eyes.last = front as isize;
        }
        let mut name = [0u16; 200];
        let len = unsafe { GetWindowTextW(front, name.as_mut_ptr(), 200) }.max(0) as usize;
        let name = String::from_utf16_lossy(&name[..len]);
        if let Some([x, y, w, h]) = part {
            let v = eyes.view.ok_or("Look at the whole screen first.")?;
            let (a, b) = (v.at(x, y)?, v.at((x + w.max(1) - 1).min(v.pw - 1), (y + h.max(1) - 1).min(v.ph - 1))?);
            let near = View::new(v.n, a.0, a.1, (b.0 - a.0).max(1), (b.1 - a.1).max(1));
            return Ok((
                "A closer look at that part. Clicks still take their numbers from the last picture of the whole screen.".into(),
                Some(grab(&near)?),
            ));
        }
        let pic = grab(&v)?;
        eyes.view = Some(v);
        Ok((format!("Screen {n} of {}, a picture of {}x{}. In front: {name}", all.len(), v.pw, v.ph), Some(pic)))
    }

    /// Every screen, the main one first.
    fn screens() -> Vec<View> {
        unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, to: LPARAM) -> windows_sys::core::BOOL {
            unsafe { (*(to as *mut Vec<RECT>)).push(*r) };
            1
        }
        let mut all: Vec<RECT> = vec![];
        unsafe { EnumDisplayMonitors(null_mut(), null(), Some(each), &raw mut all as LPARAM) };
        all.sort_by_key(|r| ((r.left, r.top) != (0, 0), r.left, r.top));
        all.iter().enumerate().map(|(n, r)| View::new(n + 1, r.left, r.top, r.right - r.left, r.bottom - r.top)).collect()
    }

    fn grab(v: &View) -> Result<String, String> {
        let mut raw = vec![0u8; (v.pw * v.ph * 4) as usize];
        let ok = unsafe {
            let from = GetDC(null_mut());
            let to = CreateCompatibleDC(from);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: v.pw,
                // negative, so the first row is the top one
                biHeight: -v.ph,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits = null_mut();
            let map = CreateDIBSection(from, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let mut ok = false;
            if !map.is_null() {
                let old = SelectObject(to, map);
                SetStretchBltMode(to, HALFTONE);
                SetBrushOrgEx(to, 0, 0, null_mut());
                ok = StretchBlt(to, 0, 0, v.pw, v.ph, from, v.x, v.y, v.w, v.h, SRCCOPY | CAPTUREBLT) != 0;
                GdiFlush();
                if ok {
                    std::ptr::copy_nonoverlapping(bits as *const u8, raw.as_mut_ptr(), raw.len());
                }
                SelectObject(to, old);
                DeleteObject(map);
            }
            DeleteDC(to);
            ReleaseDC(null_mut(), from);
            ok
        };
        if !ok {
            return Err("The screen can't be seen right now. The PC may be locked, or Windows is asking for permission.".into());
        }
        let mut out = vec![];
        let e = jpeg_encoder::Encoder::new(&mut out, 82);
        e.encode(&raw, v.pw as u16, v.ph as u16, jpeg_encoder::ColorType::Bgra).map_err(|e| e.to_string())?;
        Ok(data_encoding::BASE64.encode(&out))
    }

    fn ours(w: HWND) -> bool {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(w, &mut pid) };
        pid == std::process::id()
    }

    /// Makes sure that what comes next does not land in Duobug. A yes there puts it in front,
    /// so the window from before gets its place back.
    fn clear(eyes: &Eyes, at: Option<(i32, i32)>) -> Result<(), String> {
        let hit = || unsafe {
            ours(match at {
                Some((x, y)) => WindowFromPoint(POINT { x, y }),
                None => GetForegroundWindow(),
            })
        };
        if hit() && eyes.last != 0 {
            unsafe { SetForegroundWindow(eyes.last as HWND) };
            ms(250);
        }
        match hit() {
            true => Err("Duobug's own window is there, and you can't use that one. Click another window first, or ask the person to move Duobug aside.".into()),
            false => Ok(()),
        }
    }

    fn side(button: &str) -> Result<(u32, u32), String> {
        let left = (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP);
        let right = (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP);
        // for left-handed people Windows swaps what we send
        let swap = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        Ok(match button {
            "" | "left" => {
                if swap {
                    right
                } else {
                    left
                }
            }
            "right" => {
                if swap {
                    left
                } else {
                    right
                }
            }
            "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            b => return Err(format!("There is no {b} button, only left, right and middle.")),
        })
    }

    fn go((x, y): (i32, i32)) -> Result<(), String> {
        if unsafe { SetCursorPos(x, y) } == 0 { Err("Windows did not let the mouse move.".into()) } else { Ok(()) }
    }

    fn send(i: INPUT) -> Result<(), String> {
        match unsafe { SendInput(1, &i, size_of::<INPUT>() as i32) } {
            1 => Ok(()),
            _ => Err("Windows blocked it. The window may belong to a program that runs as administrator.".into()),
        }
    }

    fn mouse(flags: u32, wheel: i32) -> Result<(), String> {
        let mi = MOUSEINPUT { mouseData: wheel as u32, dwFlags: flags, ..Default::default() };
        send(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } })
    }

    fn key(vk: u16, scan: u16, flags: u32) -> Result<(), String> {
        let ki = KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, ..Default::default() };
        send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } })
    }

    /// All down in order, then up again the other way round.
    fn press(all: &[u16]) -> Result<(), String> {
        let one = |k: u16, up: u32| {
            let far = matches!(k, 0x21..=0x28 | 0x2d | 0x2e | 0x5b | 0x5d);
            let scan = unsafe { MapVirtualKeyW(k as u32, MAPVK_VK_TO_VSC) } as u16;
            key(k, scan, up | if far { KEYEVENTF_EXTENDEDKEY } else { 0 })
        };
        let down = all.iter().try_for_each(|k| one(*k, 0));
        ms(20);
        for k in all.iter().rev() {
            let _ = one(*k, KEYEVENTF_KEYUP);
        }
        down
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_and_keys() {
        assert_eq!(fit(1024, 768), (1024, 768));
        let v = View::new(2, -3840, 0, 3840, 2160);
        assert!(v.pw <= 1568 && v.pw * v.ph <= 1_100_000);
        let (x, y) = v.at(v.pw - 1, v.ph - 1).unwrap();
        assert!((-4..0).contains(&x) && (2156..2160).contains(&y), "{x} {y}");
        assert!(v.at(v.pw, 0).is_err() && v.at(0, -1).is_err());

        assert_eq!(keys("Ctrl+Shift+S"), Ok(vec![0x11, 0x10, 0x53]));
        assert_eq!((keys("f12"), keys("win")), (Ok(vec![0x7b]), Ok(vec![0x5b])));
        assert!(keys("a+b").is_err() && keys("nope").is_err() && keys("").is_err());
    }

    /// Takes over the mouse, so it only runs where the ignored tests do.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn uses_a_real_window() {
        let to = std::env::temp_dir().join(format!("duobug-typed-{}.txt", std::process::id()));
        let form = "Add-Type -A System.Windows.Forms;$f=New-Object Windows.Forms.Form -Property @{TopMost=$true;StartPosition='Manual';Left=100;Top=100;Width=500;Height=300;Text='duotest'};\
$t=New-Object Windows.Forms.TextBox -Property @{Multiline=$true;Dock='Fill'};$f.Controls.Add($t);[void]$f.ShowDialog();[IO.File]::WriteAllText($env:DUO_TO,$t.Text)";
        let mut c = std::process::Command::new("powershell");
        let mut c = c.args(["-NoProfile", "-Command", form]).env("DUO_TO", &to).spawn().unwrap();
        let (eyes, off) = (Mutex::default(), AtomicBool::new(false));
        let act = |a: Act| run(&a, &eyes, &off);
        assert!(act(Act::Keys { keys: "a".into(), times: 1 }).is_err(), "nothing before the first look");
        let (text, pic) = act(Act::Look { screen: 0, part: None, secs: 8 }).unwrap();
        println!("{text}");
        assert!(data_encoding::BASE64.decode(pic.unwrap().as_bytes()).unwrap().starts_with(&[0xff, 0xd8]));
        let v = eyes.lock().unwrap().view.unwrap();
        let (x, y) = (350 * v.pw / v.w, 250 * v.ph / v.h);
        act(Act::Click { x, y, on: String::new(), button: String::new(), times: 1 }).unwrap();
        println!("{}", act(Act::Type { text: "one مرحبا\n🙂 twoo".into() }).unwrap().0);
        act(Act::Keys { keys: "backspace".into(), times: 1 }).unwrap();
        act(Act::Look { screen: 0, part: Some([x - 50, y - 50, 100, 100]), secs: 0 }).unwrap();
        act(Act::Keys { keys: "alt+f4".into(), times: 1 }).unwrap();
        c.wait().unwrap();
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "one مرحبا\r\n🙂 two");
        std::fs::remove_file(to).unwrap();
    }
}
