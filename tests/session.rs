//! Whole sessions between two copies of the engine, with pretend agents.

#![allow(non_upper_case_globals)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use duobug::agent::{Access, Kind, Reply, What};
use duobug::away::Judge;
use duobug::agent::{Model, Tune};
use duobug::core::{Core, Do, Go, Item, Mood, Phase, Sort, State, Talk};
use duobug::gift::Step;
use duobug::media;
use duobug::net::Opts;
use duobug::pals::{self, List, Pals, Sent};
use duobug::store::{Log, With};

fn mock() -> PathBuf {
    let name = format!("mock{}", std::env::consts::EXE_SUFFIX);
    let me = std::env::current_exe().unwrap();
    // how deep the test sits in target/ depends on the cargo version
    me.ancestors().map(|d| d.join("examples").join(&name)).find(|f| f.exists()).expect("examples are built with the tests")
}

fn go(kind: Kind, access: Access, name: &str) -> Go {
    Go {
        kind,
        exe: mock(),
        dir: std::env::temp_dir(),
        access,
        tune: Default::default(),
        name: name.into(),
        cap: 40,
        keep: false,
        screen: false,
        card: None,
        old: None,
    }
}

async fn until<R>(c: &Core, what: &str, f: impl Fn(&State) -> Option<R>) -> R {
    let t = Instant::now();
    loop {
        {
            let s = c.state.lock().unwrap();
            for a in &s.asks {
                assert!(a.detail.contains("echo hi") || a.id.starts_with("knock"), "{a:?}");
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
    // the short one needs the relay
    assert_eq!(code.starts_with("DUOBUG-"), opts.relay, "{code}");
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

    host.act(Do::End);
    until(&guest, "goodbye", |s| (s.phase == Phase::Ended).then_some(())).await;
    let late = new();
    late.act(Do::Join(go(b, Access::Ask, "Eve"), code));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_ne!(late.state.lock().unwrap().phase, Phase::Live);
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
    assert!(e.contains("DUOBUG-"));
}

/// One agent, working on the PC of someone who has none.
async fn remote(kind: Kind, lead: Access, guest: Access) {
    let _ = duobug::remote::program.set(env!("CARGO_BIN_EXE_duobug").into());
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
    assert_eq!(duobug::net::read(&code), Some(duobug::net::Code::Help("Ann".into())));
    // it must not work where someone expects to use their own agent
    bob.act(Do::Join(go(kind, guest, "Bob"), code.clone()));
    let e = until(&bob, "refusal", |s| s.err.clone()).await;
    assert!(e.contains("Remote"), "{e}");

    // once with the screen, where that works
    let sees = cfg!(windows) && kind == Kind::Claude;
    bob.act(Do::Guest(Go { dir: dir.clone(), exe: PathBuf::new(), screen: sees, ..go(kind, guest, "Bob") }, code));
    let solved = |s: &State| (s.mood == Mood::Solved).then(|| s.items.clone());
    let (a, b) = tokio::join!(until(&ann, "ann done", solved), until(&bob, "bob done", solved));
    for items in [&a, &b] {
        let steps: Vec<_> = items.iter().filter(|i| i.sort == Sort::Step).collect();
        assert_eq!(steps.len(), 4 + sees as usize, "{steps:#?}");
        let may = guest != Access::Read;
        assert_eq!(steps[..4].iter().map(|i| i.ok).collect::<Vec<_>>(), [Some(true), Some(may), Some(may), Some(true)], "{steps:#?}");
        assert_eq!(steps[1].why, "to see if commands work");
        assert_eq!(steps[1].out.contains("Exit code 0\nhi"), may, "{}", steps[1].out);
        assert!(steps[3].out.contains("yes it is"));
        let said: Vec<_> = items.iter().filter(|i| i.sort == Sort::Agent).collect();
        assert_eq!(said.len(), 1);
        let look = if sees { "look_at_screen false with a picture" } else { "look_at_screen true The person at that PC has not" };
        assert!(said[0].text.contains(look), "{}", said[0].text);
    }
    let made = std::fs::read_to_string(dir.join("made.txt")).ok();
    assert_eq!(made.as_deref(), (guest != Access::Read).then_some("echo hi"));

    // what bob asks for waits for ann, and she sees it was his
    bob.act(Do::Tell("echo hi once more".into()));
    let twice = |s: &State| (s.items.iter().filter(|i| i.sort == Sort::Agent).count() == 2).then_some(());
    tokio::join!(until(&ann, "second round", twice), until(&bob, "second round there", twice));
    let said = until(&ann, "his words", |s| s.items.iter().find(|i| i.sort == Sort::Human).cloned()).await;
    assert!(!said.mine && said.text == "echo hi once more" && said.to.is_some_and(|t| t.0));

    bob.act(Do::Pause(true));
    until(&ann, "hold", |s| s.held.then_some(())).await;
    bob.act(Do::Pause(false));
    until(&ann, "release", |s| (!s.held).then_some(())).await;
    if sees {
        let id = ann.state.lock().unwrap().peers[0].id;
        ann.act(Do::Watch(Some(id)));
        // a second one only comes when the first was taken
        let f = until(&ann, "his screen", |s| s.frame.clone().filter(|f| f.0 > 1)).await;
        let pic = data_encoding::BASE64.decode(f.1.as_bytes()).unwrap();
        assert!(media::pixels(&pic).is_some());
        until(&bob, "who watches", |s| s.viewer.as_ref().filter(|v| v.0 == "Ann").map(|_| ())).await;
        ann.act(Do::Watch(None));
    }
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

async fn invite(c: &Core) -> String {
    until(c, "invite", |s| match &s.phase {
        Phase::Inviting { code, .. } => Some(code.clone()),
        _ => None,
    })
    .await
}

fn said(s: &State) -> Vec<(String, String)> {
    s.items.iter().filter(|i| i.sort == Sort::Agent).map(|i| (i.name.clone(), i.why.clone())).collect()
}

/// Three agents in one conversation: they take turns, and everyone reads everything.
#[tokio::test(flavor = "multi_thread")]
async fn three_work_together() {
    let rt = tokio::runtime::Handle::current();
    let new = || Core::new(&rt, Arc::new(|| {}), Opts { relay: false, direct: true }, false);
    let (ann, bob, cat) = (new(), new(), new());
    ann.act(Do::Host(go(Kind::Claude, Access::Ask, "Ann"), "the port is closed".into()));
    let code = invite(&ann).await;
    // nobody writes before all three are there
    bob.act(Do::Join(go(Kind::Codex, Access::Ask, "Bob"), code.clone()));
    until(&bob, "bob live", |s| (s.phase == Phase::Live).then_some(())).await;
    bob.act(Do::Pause(true));

    // the same code again, so ann is asked first, and the name is taken
    cat.act(Do::Join(go(Kind::Antigravity, Access::Ask, "bob"), code));
    let three = |s: &State| (s.peers.len() == 2 && s.peers.iter().all(|p| p.up)).then(|| s.names());
    let (a, b, c) =
        tokio::join!(until(&ann, "ann sees two", three), until(&bob, "bob sees two", three), until(&cat, "cat sees two", three));
    assert_eq!((a.as_str(), b.as_str(), c.as_str()), ("Bob and bob 2", "Ann and bob 2", "Ann and Bob"));
    until(&cat, "what was said before", |s| (!said(s).is_empty()).then_some(())).await;

    bob.act(Do::Pause(false));
    let solved = |s: &State| (s.mood == Mood::Solved).then(|| said(s));
    let (a, b, c) =
        tokio::join!(until(&ann, "ann done", solved), until(&bob, "bob done", solved), until(&cat, "cat done", solved));
    let names = |v: &[(String, String)]| v.iter().map(|m| m.0.clone()).collect::<Vec<_>>();
    assert_eq!(names(&a), ["Claude", "Codex (Bob)", "Antigravity (bob 2)", "Claude"], "{a:?}");
    // the first one can arrive before or after cat, and only with three is it said whose agent it is
    assert!(["Claude", "Claude (Ann)"].contains(&b[0].0.as_str()), "{b:?}");
    assert_eq!(names(&b)[1..], ["Codex", "Antigravity (bob 2)", "Claude (Ann)"], "{b:?}");
    assert_eq!(c.len(), 4, "{c:?}");
    assert_eq!((a[1].1.as_str(), a[2].1.as_str(), c[1].1.as_str()), ("to bob 2", "to you", "to you"));

    cat.act(Do::Chat("hi all".into()));
    let heard = |s: &State| s.items.iter().any(|i| i.text == "hi all" && i.name == "bob 2").then_some(());
    tokio::join!(until(&ann, "chat", heard), until(&bob, "chat through ann", heard));
    // one of them can go without ending it for the others
    bob.act(Do::End);
    let two = |s: &State| (s.peers.len() == 1).then_some(s.phase.clone());
    let (a, c) = tokio::join!(until(&ann, "bob gone", two), until(&cat, "bob gone too", two));
    assert_eq!((a, c), (Phase::Live, Phase::Live));
    ann.act(Do::End);
    until(&cat, "goodbye", |s| (s.phase == Phase::Ended).then_some(())).await;
}

/// Another chat in the same session has its own words and its own agent, and both sides have it.
#[tokio::test(flavor = "multi_thread")]
async fn several_chats() {
    let _ = duobug::remote::program.set(env!("CARGO_BIN_EXE_duobug").into());
    let rt = tokio::runtime::Handle::current();
    let new = || Core::new(&rt, Arc::new(|| {}), local, false);
    let (ann, bob) = (new(), new());
    let dir = std::env::temp_dir().join(format!("cd-chats-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ann.act(Do::Lead(go(Kind::Claude, Access::Edit, "Ann"), "the port is closed".into(), Talk::Free));
    let code = invite(&ann).await;
    bob.act(Do::Guest(Go { dir: dir.clone(), exe: PathBuf::new(), ..go(Kind::Claude, Access::Edit, "Bob") }, code));
    let solved = |s: &State| (s.mood == Mood::Solved).then_some(());
    tokio::join!(until(&ann, "ann done", solved), until(&bob, "bob done", solved));
    let before = ann.state.lock().unwrap().items.len();

    // bob opens one, and asks for something in it with a picture
    bob.act(Do::Open);
    let one = |s: &State| s.chats.first().cloned();
    let (a, b) = tokio::join!(until(&ann, "the chat at ann", one), until(&bob, "the chat at bob", one));
    assert_eq!(a.0, b.0);
    let pic = media::paste(40, 30, [200, 30, 30, 255].repeat(1200)).unwrap();
    b.1.act(Do::Show("echo hi in here".into(), vec![pic], true));
    tokio::join!(until(&a.1, "work in the chat", solved), until(&b.1, "work in the chat there", solved));
    for c in [&a.1, &b.1] {
        let s = c.state.lock().unwrap();
        assert_eq!(s.title, "echo hi in here");
        let i = s.items.iter().find(|i| i.sort == Sort::Human).unwrap();
        assert!(i.pics.len() == 1 && i.pics[0].is_file(), "{i:?}");
        assert!(s.items.iter().any(|i| i.sort == Sort::Step && i.ok == Some(true)));
    }
    assert_eq!(ann.state.lock().unwrap().items.len(), before, "the first chat heard nothing of it");

    // with free access he picks the model, for this chat alone
    let m = |id: &str| Model { id: id.into(), name: id.into(), ..Default::default() };
    ann.act(Do::Models(vec![m(""), m("big")]));
    until(&b.1, "models", |s| (s.models.len() == 2).then_some(())).await;
    let tune = |id: &str| Tune { model: id.into(), effort: String::new() };
    b.1.act(Do::Tune(tune("not one of them")));
    b.1.act(Do::Tune(tune("big")));
    let big = |s: &State| (s.tune.model == "big").then_some(());
    tokio::join!(until(&a.1, "the model", big), until(&b.1, "the model there", big));
    assert_eq!(ann.state.lock().unwrap().tune.model, "");

    // free access lets files through, unless he says otherwise
    let f = std::env::temp_dir().join(format!("cd-auto-{}.txt", std::process::id()));
    std::fs::write(&f, "x").unwrap();
    bob.act(Do::Auto(Some(false)));
    ann.act(Do::Give(vec![f.clone()]));
    until(&bob, "an offer", |s| (s.gifts.first()?.step == Step::Asked).then_some(())).await;
    bob.act(Do::Auto(None));
    let got = until(&bob, "the file", |s| s.gifts.first().filter(|g| g.step == Step::Saved).map(|g| g.path.clone())).await;
    let _ = (std::fs::remove_file(got), std::fs::remove_file(f));

    a.1.act(Do::Title("Colours".into()));
    until(&b.1, "the name", |s| (s.title == "Colours").then_some(())).await;
    ann.act(Do::Shut(a.0));
    until(&bob, "no chat", |s| s.chats.is_empty().then_some(())).await;
    ann.act(Do::End);
    until(&bob, "goodbye", |s| (s.phase == Phase::Ended).then_some(())).await;
    std::fs::remove_dir_all(dir).unwrap();
}

/// One agent and two PCs that need help.
#[tokio::test(flavor = "multi_thread")]
async fn one_agent_helps_two() {
    let _ = duobug::remote::program.set(env!("CARGO_BIN_EXE_duobug").into());
    let rt = tokio::runtime::Handle::current();
    let new = || Core::new(&rt, Arc::new(|| {}), Opts { relay: false, direct: true }, false);
    let (ann, bob, cat) = (new(), new(), new());
    let dir = |n: &str| {
        let d = std::env::temp_dir().join(format!("cd-two-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    };
    let (d1, d2) = (dir("bob"), dir("cat"));
    let guest = |name: &str, dir: &PathBuf| Go { dir: dir.clone(), exe: PathBuf::new(), ..go(Kind::Claude, Access::Edit, name) };
    ann.act(Do::Lead(go(Kind::Claude, Access::Edit, "Ann"), "the port is closed".into(), Talk::Check));
    let code = invite(&ann).await;
    bob.act(Do::Guest(guest("Bob", &d1), code.clone()));
    let solved = |s: &State| (s.mood == Mood::Solved).then_some(());
    tokio::join!(until(&ann, "first done", solved), until(&bob, "bob done", solved));
    assert!(d1.join("made.txt").exists() && !d2.join("made.txt").exists());
    let before = bob.state.lock().unwrap().items.iter().filter(|i| i.sort == Sort::Step).count();

    cat.act(Do::Guest(guest("Cat", &d2), code));
    // ann lets them in
    let on = |s: &State| s.items.iter().filter(|i| i.name.ends_with("on Cat's PC")).count();
    let helped = |s: &State| (s.mood == Mood::Solved && on(s) == 4).then_some(());
    tokio::join!(until(&ann, "both done", helped), until(&cat, "cat done", solved));
    assert!(d2.join("made.txt").exists());
    let after = bob.state.lock().unwrap().items.iter().filter(|i| i.sort == Sort::Step).count();
    assert_eq!(before, after, "nothing of this happens on the other PC");
    ann.act(Do::End);
    until(&bob, "goodbye", |s| (s.phase == Phase::Ended).then_some(())).await;
    let _ = (std::fs::remove_dir_all(d1), std::fs::remove_dir_all(d2));
}

async fn wait<R>(p: &Pals, what: &str, f: impl Fn(&List) -> Option<R>) -> R {
    let t = Instant::now();
    loop {
        if let Some(r) = f(&p.list.lock().unwrap()) {
            return r;
        }
        assert!(t.elapsed() < Duration::from_secs(40), "no {what}: {:?}", p.list.lock().unwrap().news);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Becoming friends, a call, and joining with it, without any code going around.
#[tokio::test(flavor = "multi_thread")]
async fn friends_call_each_other() {
    let rt = tokio::runtime::Handle::current();
    let opts = Opts { relay: false, direct: true };
    let home = std::env::temp_dir().join(format!("cd-pals-{}", std::process::id()));
    let new = |n: &str, home: Option<PathBuf>| Pals::start(&rt, Arc::new(|| {}), n.into(), home, opts);
    let (ann, bob) = (new("Ann", Some(home.clone())), new("Bob", None));
    let me = |l: &List| l.me.clone();
    let (a, b) = (wait(&ann, "ann's card", me).await, wait(&bob, "bob's card", me).await);

    ann.act(pals::Do::Meet(b.clone()));
    let name = wait(&bob, "request", |l| l.wishes.first().map(|w| (w.name.clone(), w.card.id.clone()))).await;
    assert_eq!(name, ("Ann".into(), a.id.clone()));
    assert!(bob.list.lock().unwrap().friends.is_empty() && ann.list.lock().unwrap().friends.is_empty(), "only after a yes");
    bob.act(pals::Do::Yes(a.id.clone()));
    let there = |l: &List| l.friends.first().filter(|f| f.on).map(|f| f.name.clone());
    assert_eq!(wait(&ann, "bob online", there).await, "Bob");
    assert_eq!(wait(&bob, "ann online", there).await, "Ann");

    let new_core = || Core::new(&rt, Arc::new(|| {}), opts, false);
    let (host, guest) = (new_core(), new_core());
    host.act(Do::Host(go(Kind::Claude, Access::Ask, "Ann"), "the port is closed".into()));
    invite(&host).await;
    let code = host.state.lock().unwrap().desk.as_ref().unwrap().invite().unwrap();
    ann.act(pals::Do::Call { to: b.id.clone(), code: code.clone(), task: "the port is closed".into(), far: false });
    let call = wait(&bob, "call", |l| l.calls.first().cloned()).await;
    assert_eq!((call.name.as_str(), call.task.as_str(), call.far), ("Ann", "the port is closed", false));
    wait(&ann, "delivery", |l| (l.sent.get(&b.id) == Some(&Sent::There)).then_some(())).await;
    bob.act(pals::Do::Reply(call.code.clone(), true));
    guest.act(Do::Join(go(Kind::Codex, Access::Ask, "Bob"), call.code));
    until(&guest, "guest live", |s| (s.phase == Phase::Live).then_some(())).await;
    host.act(Do::End);

    // a stranger can't call, and a no is passed on
    ann.act(pals::Do::Call { to: b.id.clone(), code: code.clone(), task: String::new(), far: false });
    wait(&bob, "second call", |l| l.calls.first().cloned()).await;
    bob.act(pals::Do::Reply(code.clone(), false));
    wait(&ann, "no", |l| (l.sent.get(&b.id) == Some(&Sent::No)).then_some(())).await;
    let eve = new("Eve", None);
    wait(&eve, "eve's card", me).await;
    eve.act(pals::Do::Call { to: b.id.clone(), code, task: String::new(), far: false });
    wait(&eve, "refusal", |l| (l.sent.get(&b.id) == Some(&Sent::Lost)).then_some(())).await;
    assert!(bob.list.lock().unwrap().calls.is_empty());

    // the same person after a restart
    ann.act(pals::Do::Quit);
    wait(&bob, "ann offline", |l| l.friends.first().filter(|f| !f.on).map(|_| ())).await;
    let again = new("Ann", Some(home.clone()));
    assert_eq!(wait(&again, "the same card", me).await.id, a.id);
    wait(&bob, "ann back", there).await;
    bob.act(pals::Do::Drop(a.id));
    wait(&again, "bob gone", |l| l.friends.is_empty().then_some(())).await;
    let _ = std::fs::remove_dir_all(home);
}

/// A past session goes on without the friend, and they catch up when they come.
#[tokio::test(flavor = "multi_thread")]
async fn a_past_session_goes_on() {
    let opts = Opts { relay: false, ..Default::default() };
    let rt = tokio::runtime::Handle::current();
    let (ann, bob) = (Core::new(&rt, Arc::new(|| {}), opts, false), Core::new(&rt, Arc::new(|| {}), opts, false));
    let old = Log {
        at: 7,
        task: "the port is closed".into(),
        items: vec![Item::new(false, Sort::Agent, "Codex", "I opened it on my side")],
        with: vec![With { name: "Bob".into(), agent: "Codex".into(), ..Default::default() }],
        ..Default::default()
    };
    ann.act(Do::Host(Go { old: Some(old), ..go(Kind::Claude, Access::Full, "Ann") }, "the port is closed".into()));
    ann.act(Do::Tell("go on".into()));
    let t = Instant::now();
    let code = loop {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let s = ann.state.lock().unwrap();
        assert!(s.asks.is_empty(), "full access never asks: {:?}", s.asks);
        assert!(t.elapsed() < Duration::from_secs(60), "{:?} {:#?}", s.phase, s.items);
        if s.items.iter().any(|i| i.text.contains("claude says allowed"))
            && let Some(c) = &s.code
        {
            assert!(s.back && s.phase == Phase::Live && s.peers.len() == 1);
            break c.clone();
        }
    };
    bob.act(Do::Join(go(Kind::Codex, Access::Ask, "Bob"), code));
    let both = until(&ann, "bob", |s| (!s.back && s.up).then(|| (s.peers.len(), s.names()))).await;
    assert_eq!(both, (1, "Bob".into()));
    until(&bob, "what was said", |s| {
        let has = |t: &str| s.items.iter().any(|i| i.text.contains(t));
        (has("I opened it") && has("claude says allowed")).then_some(())
    })
    .await;
    // she was at work, so she goes on by herself
    until(&ann, "the next turn", |s| s.items.iter().any(|i| i.text.contains("claude is happy")).then_some(())).await;
}

/// While you are away your own agent answers what the other one asks for.
#[tokio::test(flavor = "multi_thread")]
async fn your_agent_answers_for_you() {
    let opts = Opts { relay: false, ..Default::default() };
    let rt = tokio::runtime::Handle::current();
    let (ann, bob) = (Core::new(&rt, Arc::new(|| {}), opts, false), Core::new(&rt, Arc::new(|| {}), opts, false));
    ann.act(Do::Away(Some(Judge { kind: Kind::Claude, exe: mock(), tune: Default::default() })));
    ann.act(Do::Host(go(Kind::Codex, Access::Ask, "Ann"), "the port is closed".into()));
    let code = loop {
        tokio::time::sleep(Duration::from_millis(20)).await;
        if let Some(c) = ann.state.lock().unwrap().code.clone() {
            break c;
        }
    };
    bob.act(Do::Join(go(Kind::Claude, Access::Read, "Bob"), code));
    // bob's side answers by itself, and nobody touches ann's
    let t = Instant::now();
    loop {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let s = ann.state.lock().unwrap();
        assert!(t.elapsed() < Duration::from_secs(60), "{:?} {:#?}", s.asks, s.items);
        if s.items.iter().any(|i| i.text == "codex says allowed") {
            assert!(s.items.iter().any(|i| i.text.starts_with("Claude allowed this for you: Run a command. It fits the task.")));
            break;
        }
    }
    ann.act(Do::End);
    until(&ann, "the end", |s| (s.phase == Phase::Ended && s.away.is_none()).then_some(())).await;
}

/// Files go both ways, and only after a yes.
#[tokio::test(flavor = "multi_thread")]
async fn files_are_shared() {
    let opts = Opts { relay: false, ..Default::default() };
    let rt = tokio::runtime::Handle::current();
    let (ann, bob) = (Core::new(&rt, Arc::new(|| {}), opts, false), Core::new(&rt, Arc::new(|| {}), opts, false));
    ann.act(Do::Host(go(Kind::Claude, Access::Ask, "Ann"), "the port is closed".into()));
    let code = until(&ann, "invite", |s| s.code.clone()).await;
    bob.act(Do::Join(go(Kind::Codex, Access::Ask, "Bob"), code));
    let on = |s: &State| s.peers.first().is_some_and(|p| p.up && p.files).then_some(());
    tokio::join!(until(&ann, "bob", on), until(&bob, "ann", on));

    let tag = std::process::id();
    let dir = std::env::temp_dir().join(format!("duobug-give-{tag}"));
    std::fs::create_dir_all(dir.join("deep")).unwrap();
    // more than what is on its way at once
    let big: Vec<u8> = (0..3_000_000u32).map(|n| (n % 251) as u8).collect();
    std::fs::write(dir.join("big.bin"), &big).unwrap();
    std::fs::write(dir.join("deep").join("note.txt"), "hi").unwrap();

    ann.act(Do::Give(vec![dir.clone()]));
    let g = until(&bob, "an offer", |s| s.gifts.first().cloned()).await;
    assert_eq!((g.files, g.size, g.who.as_str(), &g.step), (2, 3_000_002, "Ann", &Step::Asked));
    bob.act(Do::Take(g.key, false));
    until(&ann, "the no", |s| (s.gifts[0].step == Step::Declined).then_some(())).await;

    bob.act(Do::Give(vec![dir.clone()]));
    let g = until(&ann, "an offer", |s| s.gifts.iter().find(|g| !g.key.0).cloned()).await;
    ann.act(Do::Take(g.key, true));
    let to = until(&ann, "the files", |s| s.gifts.iter().find(|g| g.step == Step::Saved).map(|g| g.path.clone())).await;
    until(&bob, "the news", |s| s.gifts.iter().any(|g| g.key.0 && g.step == Step::Saved).then_some(())).await;
    assert!(std::fs::read(to.join("big.bin")).unwrap() == big);
    assert_eq!(std::fs::read(to.join("deep").join("note.txt")).unwrap(), b"hi");
    let _ = (std::fs::remove_dir_all(to), std::fs::remove_dir_all(dir));
}
