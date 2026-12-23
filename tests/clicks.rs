//! Two real windows and a mouse: start, join, approve, solve, end.

use std::path::Path;
use std::time::Duration;

use duobug::agent::{Access, Kind, Status};
use duobug::core::{Mood, Phase, State};
use duobug::store::Cfg;
use duobug::ui::{App, Tab};
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

type Win = Harness<'static, App>;

fn window(kind: Kind, dir: &Path, task: &str) -> Win {
    let cfg = Cfg { kind, dir: dir.to_string_lossy().into(), task: task.into(), ready: true, ..Default::default() };
    let mut h = Harness::builder()
        .with_size([1180.0, 780.0])
        .allow_missing_glyphs()
        .build_eframe(|cc| App::new(&cc.egui_ctx, cfg, false));
    *h.state_mut().status.lock().unwrap() = [Status::Ready, Status::Ready, Status::Ready];
    h.run_steps(3);
    h
}

fn click(h: &mut Win, name: &str) {
    // the layout has to settle, or the click lands where the button used to be
    h.run_steps(3);
    h.get_by_label(name).click();
    h.run_steps(3);
}

fn look<R>(h: &Win, f: impl Fn(&State) -> R) -> R {
    f(&h.state().core.state.lock().unwrap())
}

/// Lets both windows run, allowing whatever the agents ask, until `done`.
fn until(a: &mut Win, b: &mut Win, what: &str, done: impl Fn(&Win, &Win) -> bool) {
    for _ in 0..1200 {
        for h in [&mut *a, &mut *b] {
            h.run_steps(1);
            for b in ["Allow once", "Skip"] {
                if h.query_by_label(b).is_some() {
                    click(h, b);
                }
            }
        }
        if done(a, b) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let s = |h: &Win| look(h, |s| format!("{:?} {:?} {:?} {:?}", s.phase, s.mood, s.err, s.items));
    panic!("no {what}\n{}\n{}", s(a), s(b));
}

/// A folder with the pretend agent under the names of the real ones, first in the PATH. All tests
/// share it, so none of them deletes it.
fn agents() -> std::path::PathBuf {
    static made: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    made.get_or_init(make).clone()
}

fn make() -> std::path::PathBuf {
    let me = std::env::current_exe().unwrap();
    let ext = std::env::consts::EXE_SUFFIX;
    let mock = me.ancestors().map(|d| d.join("examples").join(format!("mock{ext}"))).find(|f| f.exists()).unwrap();
    let dir = std::env::temp_dir().join(format!("cd-click-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for n in ["claude", "codex"] {
        std::fs::copy(&mock, dir.join(format!("{n}{ext}"))).unwrap();
    }
    let path =
        std::env::join_paths(std::iter::once(dir.clone()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())));
    // whoever comes first does this before anything is started
    unsafe { std::env::set_var("PATH", path.unwrap()) };
    dir
}

#[test]
fn a_friend_without_an_agent_gets_help() {
    agents();
    let _ = duobug::remote::program.set(env!("CARGO_BIN_EXE_duobug").into());
    let dir = std::env::temp_dir().join(format!("cd-help-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut a = window(Kind::Claude, &dir, "");
    let mut b = window(Kind::Claude, &dir, "");
    // whoever gets help has nothing installed
    *b.state_mut().status.lock().unwrap() = [Status::Missing, Status::Missing, Status::Missing];
    click(&mut a, "Remote");
    a.state_mut().cfg.errand = "the port is closed".into();
    a.run_steps(10);
    assert!(a.query_by_label("Files").is_none(), "nothing about this PC in the way");
    click(&mut a, "Create invite");
    until(&mut a, &mut b, "invite", |a, _| look(a, |s| matches!(s.phase, Phase::Inviting { .. })));
    let code = look(&a, |s| match &s.phase {
        Phase::Inviting { code, .. } => code.clone(),
        _ => unreachable!(),
    });
    click(&mut a, "Together");
    assert!(a.state().cfg.remote, "an open session keeps its tab");

    // the friend is still in the other tab, the code knows where to go
    b.state_mut().cfg.share = dir.to_string_lossy().into();
    b.state_mut().code_in = code;
    b.run_steps(2);
    click(&mut b, "Continue");
    until(&mut a, &mut b, "whose agent it is", |_, b| b.state().visit.is_some());
    b.run_steps(20);
    assert!(look(&b, |s| s.phase == Phase::Idle), "nobody is let in before a yes");
    click(&mut b, "Ask me each time");
    click(&mut b, "Allow and connect");
    until(&mut a, &mut b, "solution", |a, b| [a, b].iter().all(|h| look(h, |s| s.mood == Mood::Solved)));
    assert_eq!(std::fs::read_to_string(dir.join("made.txt")).unwrap(), "echo hi");
    b.run_steps(20);
    click(&mut b, "Details of to see if commands work");
    click(&mut b, "Changes");
    assert_eq!(b.state().tab, Tab::Changes);
    click(&mut b, "Current session");
    b.run_steps(20);
    click(&mut b, "Stop it now");
    until(&mut a, &mut b, "end", |a, b| [a, b].iter().all(|h| look(h, |s| s.phase == Phase::Ended)));
    click(&mut b, "Together");
    until(&mut a, &mut b, "reset", |_, b| look(b, |s| s.phase == Phase::Idle));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_whole_session_with_the_mouse() {
    let dir = agents();

    let mut a = window(Kind::Claude, &dir, "the port is closed");
    let mut b = window(Kind::Codex, &dir, "");
    click(&mut a, "Start session");
    until(&mut a, &mut b, "invite", |a, _| look(a, |s| matches!(s.phase, Phase::Inviting { .. })));
    let code = look(&a, |s| match &s.phase {
        Phase::Inviting { code, .. } => code.clone(),
        _ => unreachable!(),
    });
    click(&mut a, "Copy code");
    b.state_mut().code_in = format!("  {code}\n");
    b.run_steps(2);
    click(&mut b, "Join session");
    until(&mut a, &mut b, "solution", |a, b| [a, b].iter().all(|h| look(h, |s| s.mood == Mood::Solved)));

    a.state_mut().words = "thanks!".into();
    click(&mut a, "Friend");
    click(&mut a, "Send");
    until(&mut a, &mut b, "chat", |_, b| look(b, |s| s.items.iter().any(|i| i.text == "thanks!")));

    for (name, tab) in [("Files", Tab::Files), ("Changes", Tab::Changes), ("Run", Tab::Run), ("Settings", Tab::Settings)] {
        click(&mut a, name);
        assert_eq!(a.state().tab, tab);
    }
    click(&mut a, "Current session");
    click(&mut a, "Hide sidebar");
    click(&mut a, "Show sidebar");
    click(&mut a, "End session");
    until(&mut a, &mut b, "end", |a, b| [a, b].iter().all(|h| look(h, |s| s.phase == Phase::Ended)));
    click(&mut b, "New session");
    until(&mut a, &mut b, "reset", |_, b| look(b, |s| s.phase == Phase::Idle));
}

#[test]
fn the_setup_keeps_what_was_picked() {
    let mut h = Harness::builder()
        .with_size([1180.0, 780.0])
        .allow_missing_glyphs()
        .build_eframe(|cc| App::new(&cc.egui_ctx, Cfg::default(), false));
    *h.state_mut().status.lock().unwrap() = [Status::Ready, Status::Ready, Status::Ready];
    // long enough for the animation and for each step to slide in
    h.run_steps(200);
    for (pick, next) in
        [("", "Get started"), ("Light", "Continue"), ("Codex", "Continue"), ("Read only", "Continue"), ("Unlimited", "Continue")]
    {
        if !pick.is_empty() {
            click(&mut h, pick);
        }
        click(&mut h, next);
        h.run_steps(30);
    }
    click(&mut h, "Open Duobug");
    h.run_steps(100);
    let app = h.state();
    let c = &app.cfg;
    assert!(app.intro.is_none() && c.ready && c.light);
    assert_eq!((c.kind, c.access, c.limit()), (Kind::Codex, Access::Read, 0));
    // the app itself is there and works
    click(&mut h, "Settings");
    assert!(h.state().tab == Tab::Settings);
    h.run_steps(10);
    click(&mut h, "Unlimited");
    let old = h.state().cfg.cap.to_string();
    h.get_by_label("Messages").focus();
    h.run_steps(2);
    for _ in 0..old.len() {
        h.key_press(egui::Key::Backspace);
    }
    h.get_by_label("Messages").type_text("75");
    h.run_steps(2);
    assert_eq!(h.state().cfg.limit(), 75);
}

/// The card of a friend who calls is all it takes to join.
#[test]
fn a_friend_calls() {
    let dir = agents();
    let mut a = window(Kind::Claude, &dir, "the port is closed");
    let mut b = window(Kind::Codex, &dir, "");
    click(&mut a, "Start session");
    until(&mut a, &mut b, "invite", |a, _| look(a, |s| matches!(s.phase, Phase::Inviting { .. })));
    let code = look(&a, |s| s.desk.as_ref().unwrap().invite().unwrap());
    let call = duobug::pals::Call {
        id: "x".into(),
        name: "Ann".into(),
        task: "the port is closed".into(),
        far: false,
        code,
        again: false,
    };
    b.state().pals.list.lock().unwrap().calls.push(call);
    b.run_steps(20);
    click(&mut b, "Friends");
    click(&mut b, "Join");
    b.state().pals.list.lock().unwrap().calls.clear();
    assert_eq!(b.state().tab, Tab::Session);
    until(&mut a, &mut b, "solution", |a, b| [a, b].iter().all(|h| look(h, |s| s.mood == Mood::Solved)));
}
