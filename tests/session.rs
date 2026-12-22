//! Whole sessions between two copies of the engine, with pretend agents.

#![allow(non_upper_case_globals)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use codebug::agent::{Access, Kind, Reply, What};
use codebug::core::{Core, Do, Go, Mood, Phase, Sort, State, Talk};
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
                c.act(match a.what {
                    What::Question => Do::Words(a.id.clone(), "yes it is".into()),
                    _ => Do::Answer(a.id.clone(), Reply::Once),
                });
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

/// One agent, working on the PC of someone who has none.
async fn remote(kind: Kind, lead: Access, guest: Access) {
    let _ = codebug::remote::program.set(env!("CARGO_BIN_EXE_codebug").into());
    let rt = tokio::runtime::Handle::current();
    let new = || Core::new(&rt, Arc::new(|| {}), local, false);
    let (ann, bob) = (new(), new());
    let dir = std::env::temp_dir().join(format!("cd-far-{kind:?}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ann.act(Do::Lead(go(kind, lead, "Ann"), "the port is closed".into(), Talk::Check));
    let code = until(&ann, "invite", |s| match &s.phase {
        Phase::Inviting { code, .. } => Some(code.clone()),
        _ => None,
    })
    .await;
    assert_eq!(codebug::net::read(&code), Some(codebug::net::Code::Help("Ann".into())));
    // it must not work where someone expects to use their own agent
    bob.act(Do::Join(go(kind, guest, "Bob"), code.clone()));
    let e = until(&bob, "refusal", |s| s.err.clone()).await;
    assert!(e.contains("Remote"), "{e}");

    bob.act(Do::Guest(Go { dir: dir.clone(), exe: PathBuf::new(), ..go(kind, guest, "Bob") }, code));
    let solved = |s: &State| (s.mood == Mood::Solved).then(|| s.items.clone());
    let (a, b) = tokio::join!(until(&ann, "ann done", solved), until(&bob, "bob done", solved));
    for items in [&a, &b] {
        let steps: Vec<_> = items.iter().filter(|i| i.sort == Sort::Step).collect();
        assert_eq!(steps.len(), 4, "{steps:#?}");
        let may = guest != Access::Read;
        assert_eq!(steps.iter().map(|i| i.ok).collect::<Vec<_>>(), [Some(true), Some(may), Some(may), Some(true)], "{steps:#?}");
        assert_eq!(steps[1].why, "to see if commands work");
        assert_eq!(steps[1].out.contains("Exit code 0\nhi"), may, "{}", steps[1].out);
        assert!(steps[3].out.contains("yes it is"));
        assert_eq!(items.iter().filter(|i| i.sort == Sort::Agent).count(), 1);
    }
    let made = std::fs::read_to_string(dir.join("made.txt")).ok();
    assert_eq!(made.as_deref(), (guest != Access::Read).then_some("echo hi"));

    // what bob asks for waits for ann, and she sees it was his
    bob.act(Do::Tell("echo hi once more".into()));
    let twice = |s: &State| (s.items.iter().filter(|i| i.sort == Sort::Agent).count() == 2).then_some(());
    tokio::join!(until(&ann, "second round", twice), until(&bob, "second round there", twice));
    let said = until(&ann, "his words", |s| s.items.iter().find(|i| i.sort == Sort::Human).cloned()).await;
    assert!(!said.mine && said.text == "echo hi once more");

    bob.act(Do::Pause(true));
    until(&ann, "hold", |s| s.held.then_some(())).await;
    bob.act(Do::Pause(false));
    until(&ann, "release", |s| (!s.held).then_some(())).await;
    bob.act(Do::End);
    until(&ann, "goodbye", |s| (s.phase == Phase::Ended).then_some(())).await;
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_helps_someone_without_an_agent() {
    remote(Kind::Claude, Access::Edit, Access::Ask).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn codex_asks_its_own_user_too() {
    remote(Kind::Codex, Access::Ask, Access::Edit).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn antigravity_may_only_look() {
    remote(Kind::Antigravity, Access::Edit, Access::Read).await;
}
