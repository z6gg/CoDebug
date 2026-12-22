//! Runs a whole session between two real agents on one PC, over the real relay:
//! duo <claude|codex|antigravity> <dir> <claude|codex|antigravity> <dir> <problem>
//! It approves everything, so only point it at throwaway folders.

use std::sync::Arc;
use std::time::Duration;

use codebug::agent::{Access, Kind, Reply};
use codebug::core::{Core, Do, Go, Mood, Phase};
use codebug::net::Opts;

fn go(kind: &str, dir: &str, name: &str) -> Go {
    let kind = match kind {
        "claude" => Kind::Claude,
        "codex" => Kind::Codex,
        _ => Kind::Antigravity,
    };
    let model = if kind == Kind::Claude { "haiku" } else { "" };
    let exe = kind.find().expect("agent not installed");
    Go { kind, exe, dir: dir.into(), access: Access::Ask, model: model.into(), name: name.into(), cap: 8, keep: false }
}

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let rt = tokio::runtime::Handle::current();
    let opts = Opts { relay: true, direct: std::env::var_os("relay_only").is_none() };
    let new = || Core::new(&rt, Arc::new(|| {}), opts, false);
    let (host, guest) = (new(), new());
    host.act(Do::Host(go(&a[0], &a[1], "Host"), a[4].clone()));
    let mut second = Some(go(&a[2], &a[3], "Guest"));
    let mut shown = 0;
    for _ in 0..3000 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        for c in [&host, &guest] {
            let s = c.state.lock().unwrap();
            for q in &s.asks {
                println!("[approve] {} {}", q.title, q.detail.replace('\n', " "));
                c.act(Do::Answer(q.id.clone(), Reply::Once));
            }
            if let Some(e) = &s.err {
                return println!("[error] {e}");
            }
        }
        let s = host.state.lock().unwrap();
        if let Phase::Inviting { code, relay } = &s.phase
            && let Some(g) = second.take()
        {
            println!("[invite] {} characters, relay {relay}", code.len());
            guest.act(Do::Join(g, code.clone()));
        }
        for i in &s.items[shown..] {
            println!("[{} {:?}] {}: {}", if i.mine { "host" } else { "guest" }, i.sort, i.name, i.text);
        }
        shown = s.items.len();
        if matches!(s.mood, Mood::Solved | Mood::Limit | Mood::Failed | Mood::NeedsYou) {
            println!("[end] {:?} after {} messages over {:?}", s.mood, s.count, s.path);
            break;
        }
    }
    host.act(Do::End);
    tokio::time::sleep(Duration::from_secs(1)).await;
}
