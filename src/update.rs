//! New versions: looks for one on GitHub, downloads it, checks it and puts it in the place of this one.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::proc::Wake;

pub const ours: &str = env!("CARGO_PKG_VERSION");
pub const page: &str = "https://github.com/z6gg/Duobug/releases/latest";
const api: &str = "https://api.github.com/repos/z6gg/Duobug/releases/latest";
const from: &str = "https://github.com/z6gg/Duobug/releases/download/";

/// The list of what changed that belongs to this version.
pub const log: &str = include_str!("../CHANGELOG.md");

#[derive(Clone, Debug, PartialEq)]
pub struct New {
    pub ver: String,
    pub notes: String,
    pub size: u64,
    url: String,
    sum: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Step {
    #[default]
    Quiet,
    Looking,
    /// this is the newest
    Same,
    Found(New),
    /// how much is here
    Going(New, u64),
    /// in place, it starts next time
    Ready(New),
    Failed(String, Option<New>),
}

pub type Now = Arc<Mutex<Step>>;

/// Where this program is. Asked once at the start, later its file has another name.
pub fn exe() -> &'static Path {
    static at: OnceLock<PathBuf> = OnceLock::new();
    at.get_or_init(|| std::env::current_exe().unwrap_or_default())
}

/// It came with a package manager, which also updates it.
pub fn packed() -> bool {
    !cfg!(windows) && exe().starts_with("/usr")
}

fn parts(v: &str) -> Vec<u32> {
    v.trim_start_matches('v').split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// The entry of one version, without its headline. The newest one for an empty `ver`.
pub fn news(text: &str, ver: &str) -> String {
    let found = text.split("\n## ").skip(1).find(|s| ver.is_empty() || s.lines().next().is_some_and(|l| l.trim() == ver));
    found.and_then(|s| s.split_once('\n')).map_or(String::new(), |s| s.1.trim().to_owned())
}

/// Reads what GitHub says about the newest release.
pub fn read(v: &Value, now: &str) -> Result<Option<New>, String> {
    let odd = "The answer from GitHub made no sense";
    let ver = v["tag_name"].as_str().ok_or(odd)?.trim_start_matches('v').to_owned();
    if parts(&ver) <= parts(now) {
        return Ok(None);
    }
    let fits = |n: &str| if cfg!(windows) { n == "Duobug.exe" } else { n.ends_with("-linux-x86_64.tar.gz") };
    let a = v["assets"].as_array().into_iter().flatten().find(|a| a["name"].as_str().is_some_and(fits));
    // a release that is still being put together
    let Some(a) = a else { return Ok(None) };
    let url = a["browser_download_url"].as_str().filter(|u| u.starts_with(from)).ok_or(odd)?.to_owned();
    let sum = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).ok_or(odd)?;
    let sum = data_encoding::HEXLOWER_PERMISSIVE.decode(sum.as_bytes()).map_err(|_| odd)?;
    // below the line is how to install it, for people who come to the page
    let notes = v["body"].as_str().unwrap_or_default().split("\n---").next().unwrap_or_default().trim().to_owned();
    let size = a["size"].as_u64().filter(|n| *n < 500_000_000).ok_or(odd)?;
    Ok(Some(New { ver, notes, size, url, sum }))
}

fn client() -> Result<reqwest::Client, String> {
    // fails when there is one already, which is just as good
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .user_agent(concat!("Duobug/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(40))
        .build()
        .map_err(|e| e.to_string())
}

pub async fn look() -> Result<Option<New>, String> {
    let e = |_| "Could not reach GitHub".to_owned();
    let r = client()?.get(api).send().await.map_err(e)?.error_for_status().map_err(e)?;
    let v = serde_json::from_slice(&r.bytes().await.map_err(e)?).map_err(|e| e.to_string())?;
    read(&v, ours)
}

/// Looks for a new version. Unless you asked for it, only a new one is worth a word.
pub async fn check(now: Now, asked: bool, wake: Wake) {
    {
        let mut s = now.lock().unwrap();
        if matches!(*s, Step::Looking | Step::Going(..) | Step::Ready(_)) {
            return;
        }
        if asked {
            *s = Step::Looking;
        }
    }
    wake();
    let got = look().await;
    let mut s = now.lock().unwrap();
    match got {
        Ok(Some(n)) => *s = Step::Found(n),
        Ok(None) if asked => *s = Step::Same,
        Err(why) if asked => *s = Step::Failed(why, None),
        _ => {}
    }
    drop(s);
    wake();
}

/// Downloads it and puts it in place.
pub async fn get(now: Now, new: New, wake: Wake) {
    let show = |s: Step| {
        *now.lock().unwrap() = s;
        wake();
    };
    show(Step::Going(new.clone(), 0));
    // next to this one, because a file can't be moved to another drive in one go
    let file = exe().with_extension(if cfg!(windows) { "new" } else { "tar.gz" });
    let got = match load(&new, &file, |n| show(Step::Going(new.clone(), n))).await {
        Ok(()) => {
            let file = file.clone();
            tokio::task::spawn_blocking(move || put(&file, exe())).await.unwrap_or_else(|e| Err(e.to_string()))
        }
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_file(&file);
    show(match got {
        Ok(()) => Step::Ready(new),
        Err(why) => Step::Failed(why, Some(new)),
    });
}

async fn load(new: &New, to: &Path, mut show: impl FnMut(u64)) -> Result<(), String> {
    let e = |_| "The download broke off".to_owned();
    let mut f = std::fs::File::create(to).map_err(|e| format!("Duobug can't write to its own folder: {e}"))?;
    let mut r = client()?.get(&new.url).send().await.map_err(e)?.error_for_status().map_err(e)?;
    let (mut sum, mut done, mut said) = (Sha256::new(), 0u64, 0u64);
    while let Some(b) = r.chunk().await.map_err(e)? {
        done += b.len() as u64;
        if done > new.size {
            break;
        }
        sum.update(&b);
        f.write_all(&b).map_err(|e| e.to_string())?;
        if done - said > 200_000 {
            said = done;
            show(done);
        }
    }
    if done != new.size || sum.finalize().as_slice() != new.sum.as_slice() {
        return Err("What came in is not what was released, so nothing was changed".into());
    }
    f.sync_all().map_err(|e| e.to_string())
}

#[cfg(windows)]
fn put(file: &Path, exe: &Path) -> Result<(), String> {
    swap(file, exe)
}

/// On Linux the program is inside an archive.
#[cfg(not(windows))]
fn put(file: &Path, exe: &Path) -> Result<(), String> {
    let dir = exe.with_extension("unpacked");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ok = std::process::Command::new("tar").arg("xzf").arg(file).arg("-C").arg(&dir).arg("--strip-components=1").status();
    let got = match ok {
        Ok(s) if s.success() => swap(&dir.join("duobug"), exe),
        _ => Err("Could not unpack it".into()),
    };
    let _ = std::fs::remove_dir_all(&dir);
    got
}

/// A program that runs can't be replaced, but it can be renamed.
fn swap(new: &Path, exe: &Path) -> Result<(), String> {
    let e = |e: std::io::Error| format!("Could not put the new version in place: {e}");
    let old = exe.with_extension("old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(e)?;
    std::fs::rename(new, exe).map_err(|why| {
        let _ = std::fs::rename(&old, exe);
        e(why)
    })
}

/// Removes the version before this one, which may still be closing.
pub fn sweep() {
    let old = exe().with_extension("old");
    if old.exists() {
        std::thread::spawn(move || {
            for _ in 0..20 {
                if std::fs::remove_file(&old).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, name: &str, url: &str) -> Value {
        let sum = format!("sha256:{}", "ab".repeat(32));
        serde_json::json!({"tag_name": tag, "body": "notes", "assets": [{"name": name, "browser_download_url": url, "size": 9, "digest": sum}]})
    }

    #[test]
    fn picks_only_what_is_newer() {
        let name = if cfg!(windows) { "Duobug.exe" } else { "duobug-9.0.0-linux-x86_64.tar.gz" };
        let url = format!("{from}v9.0.0/{name}");
        let see = |tag: &str, now: &str| read(&release(tag, name, &url), now).unwrap().map(|n| n.ver);
        assert_eq!(see("v2.10.0", "2.9.1"), Some("2.10.0".into()));
        assert_eq!(see("v2.1.0", "2.1.0"), None);
        assert_eq!(see("v2.1.0", "2.2.0"), None);
        assert_eq!(read(&release("v9.0.0", "other.zip", &url), "2.0.0"), Ok(None));
        assert!(read(&release("v9.0.0", name, "https://example.com/x"), "2.0.0").is_err());
    }

    #[test]
    fn the_list_has_this_version() {
        assert!(news(log, ours).contains("- "), "CHANGELOG.md has nothing about {ours}");
        assert_eq!(news(log, ours), news(log, ""), "{ours} is the newest");
    }

    #[test]
    fn a_new_program_takes_the_place() {
        let dir = std::env::temp_dir().join(format!("duobug-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, new) = (dir.join("app.exe"), dir.join("app.new"));
        std::fs::write(&exe, "one").unwrap();
        assert!(swap(&new, &exe).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"one", "a failure leaves everything as it was");
        std::fs::write(&new, "two").unwrap();
        swap(&new, &exe).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"two");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Needs the internet, CI runs it by name.
    #[tokio::test]
    #[ignore]
    async fn github_answers() {
        let r = client().unwrap().get(api).send().await.unwrap();
        // without a login GitHub only answers so many times an hour
        if r.status() != 403 && r.status() != 429 {
            let v = serde_json::from_slice(&r.bytes().await.unwrap()).unwrap();
            let new = read(&v, "0.0.1").unwrap().unwrap();
            let file = std::env::temp_dir().join("duobug-download");
            load(&new, &file, |_| ()).await.unwrap();
            assert_eq!(std::fs::metadata(&file).unwrap().len(), new.size);
        }
    }
}
