//! Notifications of the system. A click on one brings the app back to the front.

/// `open` runs when it is clicked, on a thread of its own.
pub fn send(title: &str, text: &str, sound: bool, open: impl Fn() + Send + 'static) {
    let (title, text) = (title.to_owned(), text.to_owned());
    std::thread::spawn(move || show(&title, &text, sound, open));
}

#[cfg(windows)]
fn show(title: &str, text: &str, sound: bool, open: impl Fn() + Send + 'static) {
    use tauri_winrt_notification::{Sound, Toast};
    let name = if known() { "CoDebug" } else { Toast::POWERSHELL_APP_ID };
    let _ = Toast::new(name)
        .title(title)
        .text1(text)
        .sound(sound.then_some(Sound::Default))
        .on_activated(move |_| {
            open();
            Ok(())
        })
        .show();
}

/// Windows only shows a name and an icon on notifications of apps it finds in the registry.
#[cfg(windows)]
fn known() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    let icon = crate::store::root().join("icon.png");
    let _ = std::fs::create_dir_all(crate::store::root());
    let _ = std::fs::write(&icon, include_bytes!("../assets/icon.png"));
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let key = wide(r"Software\Classes\AppUserModelId\CoDebug");
    [("DisplayName", "CoDebug"), ("IconUri", &icon.to_string_lossy())].into_iter().all(|(name, value)| {
        let (name, value) = (wide(name), wide(value));
        let size = value.len() as u32 * 2;
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), size) == 0 }
    })
}

#[cfg(not(windows))]
fn show(title: &str, text: &str, sound: bool, open: impl Fn() + Send + 'static) {
    let mut n = notify_rust::Notification::new();
    // some desktops read the text as html
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    n.appname("CoDebug").summary(title).body(&text).icon("codebug").action("default", "Open");
    if sound {
        n.sound_name("message-new-instant");
    }
    if let Ok(h) = n.show() {
        h.wait_for_action(|a| {
            if a == "default" {
                open();
            }
        });
    }
}
