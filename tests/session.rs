//! Whole sessions between two copies of the engine, with pretend agents.

#![allow(non_upper_case_globals)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use codebug::agent::{Access, Kind, Reply};
use codebug::core::{Core, Do, Go, Mood, Phase, Sort, State};
use codebug::net::Opts;

fn mock() -> PathBuf {
    let name = format!("mock{}", std::env::consts::EXE_SUFFIX);
    let me = std::env::current_exe().unwrap();
    // how deep the test sits in target/ depends on the cargo version
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|f| f.exists()).expect("examples are built with the tests")
}

fn go(kind: Kind, access: Access, name: &str) -> Go {
    Go { kind, exe: mock(), dir: std::env::temp_dir(), access, model: String::new(), name: name.into(), cap: 40, keep: false }
}

async fn until<R>(c: &Core, what: &str, f: impl Fn(&State) -> Option<R>) -> R {
    let t = Instant::now();
    loop {
        {
            let s = c.state.lock().unwrap();
            for a in &s.asks {
                assert!(a.detail.contains("echo hi"), "{a:?}");
                c.act(Do::Answer(a.id.clone(), Reply::Once));
            }
            if let Some(r) = f(&s) {
                return r;
            }
            assert!(t.elapsed() < Duration::from_secs(60), "no {what}: {:?} {:?} {:?} {:#?}", s.phase, s.mood, s.err, s.items);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn session(a: Kind, b: Kind, guest_access: Access, opts: Opts) {
    let rt = tokio::runtime::Handle::current();
    let new = || Core::new(&rt, Arc::new(|| {}), opts, false);
    let (host, guest) = (new(), new());
    host.act(Do::Host(go(a, Access::Ask, "Ann"), "the port is closed".into()));
    let code = until(&host, "invite", |s| match &s.phase {
        Phase::Inviting { code, .. } => Some(code.clone()),
        _ => None,
    })
    .await;
    guest.act(Do::Join(go(b, guest_access, "Bob"), code.clone()));

    let live = |s: &State| (s.phase == Phase::Live).then_some(());
    until(&guest, "guest live", live).await;
    guest.act(Do::Pause(true));
    tokio::join!(
        until(&host, "first message", |s| (s.count == 1).then_some(())),
        until(&guest, "paused message", |s| (s.mood == Mood::Paused && s.count == 1).then_some(())),
    );
    guest.act(Do::Pause(false));
    guest.act(Do::Chat("hi from bob".into()));
    let (done, ok) = tokio::join!(
        until(&host, "host solved", |s| (s.mood == Mood::Solved).then(|| s.items.clone())),
        until(&guest, "guest solved", |s| (s.mood == Mood::Solved).then(|| s.task.clone())),
    );
    assert_eq!(ok, "the port is closed");
    let said: Vec<_> = done.iter().filter(|i| i.sort == Sort::Agent).map(|i| (i.mine, i.text.to_lowercase())).collect();
    let word = if guest_access == Access::Read { "denied" } else { "allowed" };
    assert_eq!(said.len(), 3, "{said:?}");
    assert_eq!(said[0], (true, format!("{} says allowed", a.name().to_lowercase())));
    assert_eq!(said[1], (false, format!("{} says {word}", b.name().to_lowercase())));
    assert!(said[2].0 && said[2].1.ends_with("is happy"));
    until(&host, "chat", |s| s.items.iter().any(|i| i.sort == Sort::Human && i.text == "hi from bob").then_some(())).await;

    // the code let one person in, so a third one is turned away
    let third = new();
    third.act(Do::Join(go(b, Access::Ask, "Eve"), code));
    host.act(Do::End);
    until(&guest, "goodbye", |s| (s.phase == Phase::Ended).then_some(())).await;
    assert_ne!(third.state.lock().unwrap().phase, Phase::Live);
}

const local: Opts = Opts { relay: false, direct: true };

#[tokio::test(flavor = "multi_thread")]
async fn claude_with_antigravity() {
    session(Kind::Claude, Kind::Antigravity, Access::Ask, local).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn codex_with_claude() {
    session(Kind::Codex, Kind::Claude, Access::Ask, local).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn antigravity_with_read_only_codex() {
    session(Kind::Antigravity, Kind::Codex, Access::Read, local).await;
}

/// Needs the internet: no direct path at all, everything goes through the relay.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn relay_only() {
    session(Kind::Claude, Kind::Codex, Access::Ask, Opts { relay: true, direct: false }).await;
}

#[tokio::test]
async fn bad_code_is_explained() {
    let c = Core::new(&tokio::runtime::Handle::current(), Arc::new(|| {}), local, false);
    c.act(Do::Join(go(Kind::Claude, Access::Ask, "Bob"), "nonsense".into()));
    let e = until(&c, "error", |s| s.err.clone()).await;
    assert!(e.contains("cd1-"));
}
