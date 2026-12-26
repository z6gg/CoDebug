//! Draws every screen to shots/*.png, so a change to the UI can be looked at from CI.
//! Only on Linux, the Windows runner takes ten times as long.
#![cfg(target_os = "linux")]

use duobug::agent::{Access, Ask, Kind, Model, Status, What};
use duobug::core::{Core, Item, Mood, Peer, Phase, Role, Sort, State, Talk};
use duobug::gift::{Gift, Step};
use duobug::media::{self, Clip};
use duobug::pals::{self, Card, Friend, Sent, Wish};
use duobug::store::{Cfg, Log, now};
use duobug::ui::{App, Intro, Relay, Tab};
use duobug::update::Step as Update;
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn item(mine: bool, sort: Sort, name: &str, text: &str, ok: Option<bool>) -> Item {
    Item { ok, ..Item::new(mine, sort, name, text) }
}

fn card(n: u8) -> Card {
    let id = [
        "Qm9iIGlzIGEgZnJpZW5kIG9mIEFubiBhbmQgQ2F0IDEy",
        "T21hciBoYXMgYSBnYW1lIHNlcnZlciBhdCBob21lIDM0",
        "TGFpbGEgYnVpbGRzIHRoZSB3ZWJzaXRlIGhlcmUgNTY5",
        "WW91c3NlZiBpcyBvZmZsaW5lIG1vc3QgZGF5cyA3ODkw",
    ];
    Card { id: id[n as usize].into(), addrs: vec![] }
}

/// Three friends, someone who wants to be one, and a call.
fn pals(app: &App, call: bool) {
    let mut l = app.pals.list.lock().unwrap();
    let f = |n: u8, name: &str, on, busy| Friend { id: card(n).id, name: name.into(), on, busy, ..Default::default() };
    l.me = Some(card(0));
    l.codes.insert(card(0).id, "PAL-K7Q-2MX-4TB".into());
    l.friends = vec![f(1, "Omar", true, false), f(2, "Laila", true, true), f(3, "Youssef", false, false)];
    if call {
        l.calls = vec![pals::Call {
            id: card(1).id,
            name: "Omar".into(),
            task: "Connect my website to your server and find out why the login loops".into(),
            far: false,
            code: "cd2-x".into(),
            again: false,
        }];
    }
}

/// Four people and their agents.
fn group(s: &mut State) {
    live(s);
    s.asks.clear();
    s.mood = Mood::Idle;
    let who = |id: u32, name: &str, agent: &str, mood| Peer {
        id,
        name: name.into(),
        agent: agent.into(),
        mood,
        up: true,
        card: Some(card(id as u8)),
        ..Default::default()
    };
    s.peers = vec![
        who(1, "Omar", "Codex", Mood::Idle),
        who(2, "Laila", "Claude", Mood::Working),
        who(3, "Youssef", "Antigravity", Mood::Idle),
    ];
    let msg = |mine: bool, name: &str, agent: &str, to: &str, text: &str| Item {
        id: name.into(),
        why: to.into(),
        ..item(mine, Sort::Agent, &if mine { agent.to_owned() } else { format!("{agent} ({name})") }, text, None)
    };
    s.task = "Build a small game we can all play together".into();
    s.items = vec![
        item(true, Sort::Note, "", "Omar joined with Codex", None),
        item(true, Sort::Note, "", "Laila joined with Claude", None),
        msg(
            true,
            "Sara",
            "Claude",
            "to Omar",
            "I set up the project with a lobby. Omar's side should host the server, Laila's the art and Youssef's the sounds.",
        ),
        msg(
            false,
            "Omar",
            "Codex",
            "to Laila",
            "The server runs on port `7777` and answers. It sends every player's position 20 times a second.",
        ),
        item(false, Sort::Human, "Youssef", "can we have a boss level", None),
        msg(
            false,
            "Youssef",
            "Antigravity",
            "to everyone",
            "I have five sounds ready. I need the names of the events before I can connect them.",
        ),
    ];
}

fn items() -> Vec<Item> {
    vec![
        item(true, Sort::Note, "", "Omar joined with Codex", None),
        item(true, Sort::Step, "Read a file", "src/server.ts", Some(true)),
        item(true, Sort::Step, "Run a command", "netstat -ano | findstr 7777", Some(true)),
        item(
            true,
            Sort::Agent,
            "Claude",
            "The server only listens on `127.0.0.1:7777`, so it refuses anything from outside this PC.\n\nCan you run this and send me the full output?\n```powershell\nTest-NetConnection 26.10.20.30 -Port 7777\n```",
            None,
        ),
        item(
            false,
            Sort::Agent,
            "Codex",
            "**TcpTestSucceeded: False**. Ping works at 51 ms, so the route is fine and only the port is refused. That fits a loopback-only bind.",
            None,
        ),
        item(false, Sort::Human, "Omar", "السيرفر لسه مش شغال عندي، جرب npm run dev تاني وقولي", None),
        item(true, Sort::Human, "Sara", "One second, it is restarting", None),
        item(true, Sort::Step, "Edit a file", "src/config.ts", Some(true)),
        item(true, Sort::Step, "Run a command", "npm run dev -- --host", None),
    ]
}

fn live(s: &mut State) {
    s.phase = Phase::Live;
    s.mood = Mood::Asking;
    s.agent = "Claude".into();
    s.peers = vec![Peer {
        id: 1,
        name: "Omar".into(),
        agent: "Codex".into(),
        mood: Mood::Working,
        up: true,
        files: true,
        card: Some(card(1)),
        ..Default::default()
    }];
    s.up = true;
    s.path = Some(("Radmin VPN".into(), 48));
    s.task = "Omar gets \"connection refused\" when joining my server on port 7777".into();
    s.items = items();
    (s.count, s.cap, s.sent) = (3, 40, 1);
    s.asks = vec![Ask {
        id: "1".into(),
        what: What::Edit,
        title: "Edit a file".into(),
        detail: "src/config.ts\n-   host: '127.0.0.1',\n+   host: '0.0.0.0',".into(),
        inside: true,
        keep: true,
        why: String::new(),
        warn: String::new(),
        who: String::new(),
        left: false,
    }];
}

/// Sara's agent on Omar's PC, seen from either side.
fn far(s: &mut State, role: Role) {
    let lead = role == Role::Lead;
    let deed = |name: &str, text: &str, why: &str, out: &str, ok| Item {
        why: why.into(),
        out: out.into(),
        ..item(lead, Sort::Step, name, text, ok)
    };
    (s.role, s.phase, s.talk, s.up) = (role, Phase::Live, Talk::Check, true);
    s.path = Some(("Radmin VPN".into(), 48));
    s.task = "Find out why the game crashes when it starts".into();
    let (name, agent) = if lead { ("Omar", "") } else { ("Sara", "Claude") };
    s.agent = if lead { "Claude".into() } else { String::new() };
    s.mood = if lead { Mood::Working } else { Mood::Asking };
    let theirs = if lead { Mood::Asking } else { Mood::Working };
    s.peers = vec![Peer {
        name: name.into(),
        agent: agent.into(),
        mood: theirs,
        up: true,
        theirs: Some(Access::Ask),
        files: true,
        ..Default::default()
    }];
    let note = if lead { "Omar let your agent in" } else { "Claude, the agent of Sara, can now work on this PC" };
    s.items = vec![
        item(true, Sort::Note, "", note, None),
        deed("Look at the PC", "", "See what kind of PC this is", "System: windows x86_64", Some(true)),
        deed(
            "Read a file",
            "logs/latest.log",
            "Read the last crash report",
            "Lines 1 to 40 of 40\nError: port 7777 is already in use",
            Some(true),
        ),
        item(
            lead,
            Sort::Agent,
            "Claude",
            "The game stops because another program already uses port **7777**. I will look for which one it is.",
            None,
        ),
        Item {
            to: Some((lead, "Claude".into())),
            ..item(!lead, Sort::Human, "Omar", "It started after I installed the new launcher", None)
        },
        item(lead, Sort::Human, "Sara", "ok", None),
        deed(
            "Run a command",
            "Get-NetTCPConnection -LocalPort 7777",
            "Find the program that uses the port",
            "Exit code 0\nLocalPort OwningProcess\n7777      18244",
            Some(true),
        ),
        deed("Run a command", "Stop-Process -Id 18244", "Close the old copy of the game server", "", None),
    ];
    if !lead {
        s.asks = vec![Ask {
            id: "1".into(),
            what: What::Run,
            title: "Run a command".into(),
            detail: "Stop-Process -Id 18244".into(),
            inside: true,
            keep: true,
            why: "Close the old copy of the game server".into(),
            warn: String::new(),
            who: String::new(),
            left: false,
        }];
    }
}

fn shot(name: &str, light: bool, set: impl FnOnce(&mut App)) {
    shot_after(name, light, None, set);
}

fn shot_after(name: &str, light: bool, click: Option<&str>, set: impl FnOnce(&mut App)) {
    picture(&format!("shots/{name}.png"), 1.0, 12, light, click, set);
}

fn picture(to: &str, scale: f32, steps: usize, light: bool, click: Option<&str>, set: impl FnOnce(&mut App)) {
    let dir = std::env::temp_dir().join("game-server");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("src/config.ts"),
        "// where the game server listens\nexport const config = {\n  port: 7777,\n  host: '0.0.0.0',\n  tickrate: 30,\n};\n",
    )
    .unwrap();
    std::fs::write(dir.join("package.json"), "{}\n").unwrap();
    let cfg = Cfg {
        name: "Sara".into(),
        dir: dir.to_string_lossy().into(),
        task: "Omar gets \"connection refused\" when joining my server on port 7777. It works on my own PC.".into(),
        cmds: vec!["npm run dev -- --host".into(), "npm test".into()],
        light,
        ready: true,
        ..Default::default()
    };
    let mut h = Harness::builder()
        .with_size([1220.0, 800.0])
        .with_step_dt(0.1)
        .with_pixels_per_point(scale)
        .allow_missing_glyphs()
        .wgpu()
        .build_eframe(|cc| App::new(&cc.egui_ctx, cfg, false));
    let app = h.state_mut();
    *app.status.lock().unwrap() = [Status::Ready, Status::SignIn, Status::Missing];
    *app.relay.lock().unwrap() = Relay::Ok(590);
    app.ways = vec![("Radmin VPN", "26.10.20.30".parse().unwrap()), ("Tailscale", "100.100.20.30".parse().unwrap())];
    let old = |h: u64, task: &str| Log {
        at: now() - h * 3700,
        task: task.into(),
        peer: "Omar (Codex)".into(),
        solved: true,
        items: items(),
        ..Default::default()
    };
    app.logs = Some(vec![
        old(2, "Connection refused on port 7777"),
        old(30, "Login loops after the update"),
        old(75, "الصور مش بتظهر عند صاحبي"),
    ]);
    set(app);
    h.run_steps(steps);
    if let Some(c) = click {
        h.get_by_label(c).click();
        h.run_steps(12);
    }
    let img = h.render().expect("render");
    std::fs::create_dir_all(std::path::Path::new(to).parent().unwrap()).unwrap();
    img.save(to).unwrap();
}

fn state(app: &App, f: impl FnOnce(&mut State)) {
    f(&mut app.core.state.lock().unwrap());
}

fn changed(a: &App) {
    let d = std::env::temp_dir().join("cd-shot");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("config.ts"), "export const config = {\n  port: 7777,\n  host: '127.0.0.1',\n  tickrate: 30,\n};\n")
        .unwrap();
    let s = duobug::snap::Snap::take(&d);
    std::fs::write(d.join("config.ts"), "export const config = {\n  port: 7777,\n  host: '0.0.0.0',\n  tickrate: 30,\n};\n")
        .unwrap();
    std::fs::write(d.join("notes.md"), "The server has to listen on every address.\n").unwrap();
    *a.changes.lock().unwrap() = s.changes();
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn screens() {
    shot("1-start", false, |_| {});
    shot("2-invite", false, |a| state(a, |s| s.phase = Phase::Inviting { code: "DUOBUG-J38WQ-EHH2".into(), relay: true }));
    shot("2-invite-long", false, |a| {
        state(a, |s| s.phase = Phase::Inviting { code: "cd2-".to_owned() + &"IL5k9QzXw7Rr2TnVb8Yp".repeat(5), relay: false })
    });
    for (light, name) in [(false, "dark"), (true, "light")] {
        for (may, word) in [(Access::Read, "read"), (Access::Edit, "free")] {
            shot(&format!("25-{word}-{name}"), light, |a| a.cfg.access = may);
            shot(&format!("26-{word}-session-{name}"), light, |a| {
                a.cfg.access = may;
                state(a, |s| {
                    live(s);
                    s.asks.clear();
                    s.mood = Mood::Working;
                });
            });
        }
        shot(&format!("20-friends-{name}"), light, |a| {
            pals(a, false);
            a.pals.list.lock().unwrap().wishes = vec![Wish { card: card(0), name: "Mariam".into() }];
            a.tab = Tab::Friends;
        });
        shot(&format!("21-call-{name}"), light, |a| {
            pals(a, true);
            a.picks = vec![card(1).id];
        });
        shot(&format!("22-invite-{name}"), light, |a| {
            pals(a, false);
            a.pals.list.lock().unwrap().sent.insert(card(1).id, Sent::There);
            state(a, |s| {
                s.task = "Omar gets \"connection refused\" when joining my server".into();
                s.phase = Phase::Inviting { code: "DUOBUG-J38WQ-EHH2".into(), relay: true };
            });
        });
        shot(&format!("23-group-{name}"), light, |a| {
            pals(a, false);
            state(a, group);
        });
        shot(&format!("24-more-{name}"), light, |a| {
            pals(a, false);
            state(a, |s| {
                group(s);
                s.code = Some("DUOBUG-J38WQ-EHH2".into());
            });
            a.asking = true;
        });
    }
    shot("20-friends-empty", false, |a| {
        let mut l = a.pals.list.lock().unwrap();
        l.me = Some(card(0));
        l.codes.insert(card(0).id, "PAL-K7Q-2MX-4TB".into());
        drop(l);
        a.tab = Tab::Friends;
    });
    shot("3-session", false, |a| state(a, live));
    shot("3-session-light", true, |a| state(a, live));
    shot("3-solved", false, |a| {
        state(a, |s| {
            live(s);
            s.asks.clear();
            s.mood = Mood::Solved;
            s.items.truncate(5);
        })
    });
    shot("4-changes", false, |a| {
        changed(a);
        a.tab = Tab::Changes;
        state(a, live);
    });
    shot("1-empty", false, |a| {
        (a.cfg.task, a.cfg.side) = (String::new(), false);
    });
    shot_after("1-menu", false, Some("Codex"), |a| a.cfg.kind = Kind::Codex);
    shot_after("8-connection", true, Some("Ask me"), |a| {
        state(a, |s| s.err = Some("That invite code has already been used. Ask your friend for a new one.".into()))
    });
    shot("5-run", false, |a| a.tab = Tab::Run);
    shot("6-files", false, |a| {
        a.files.show_file(std::env::temp_dir().join("game-server").join("src").join("config.ts"));
        a.tab = Tab::Files;
    });
    shot("7-history", false, |a| {
        a.log_at = 0;
        a.tab = Tab::History;
    });
    let dir = || std::env::temp_dir().join("game-server").to_string_lossy().into_owned();
    let on = |a: &mut App| {
        a.cfg.remote = true;
        a.cfg.share = dir();
        a.cfg.errand = "Find out why the game crashes when it starts, and fix it.".into();
    };
    shot("13-remote", false, on);
    shot("13-remote-light", true, |a| {
        on(a);
        a.cfg.errand.clear();
    });
    shot_after("13-remote-menu", false, Some("Friend asks through me"), on);
    for light in [false, true] {
        shot(if light { "14-visit-light" } else { "14-visit" }, light, |a| {
            on(a);
            a.visit = Some("Sara".into());
            a.screen = light;
        });
        shot(if light { "15-lead-light" } else { "15-lead" }, light, |a| {
            on(a);
            state(a, |s| far(s, Role::Lead));
        });
        shot(if light { "16-guest-light" } else { "16-guest" }, light, |a| {
            on(a);
            state(a, |s| far(s, Role::Guest));
        });
    }
    shot_after("16-guest-open", false, Some("Details of Find the program that uses the port"), |a| {
        on(a);
        state(a, |s| {
            far(s, Role::Guest);
            s.items.truncate(7);
            (s.asks[0].what, s.asks[0].detail) = (What::Question, "Do you see a window called Launcher in the taskbar?".into());
            s.asks[0].why = String::new();
        });
    });
    shot("16-guest-screen", false, |a| {
        on(a);
        state(a, |s| {
            far(s, Role::Guest);
            s.screen = true;
            let a = &mut s.asks[0];
            (a.what, a.title, a.detail) = (What::Screen, "Click".into(), "the Close button of the launcher\nat 1204, 88".into());
        });
    });
    shot("17-remote-invite", false, |a| {
        on(a);
        state(a, |s| s.phase = Phase::Inviting { code: "REMOTE-7KD2M-X4TP".into(), relay: true })
    });
    shot("8-settings", false, |a| a.tab = Tab::Settings);
    shot("8-settings-light", true, |a| a.tab = Tab::Settings);
}

/// The start animation and the setup, frame by frame: one step here is 0.05 s of animation.
/// What came with 2.2.
#[test]
fn newer() {
    let gifts = |s: &mut State| {
        live(s);
        s.asks.clear();
        s.mood = Mood::Idle;
        let g = |ours, n, name: &str, files, size, done, step| Gift {
            who: "Omar".into(),
            many: files > 1,
            files,
            size,
            done,
            step,
            ..Gift::new((ours, 1, n), name)
        };
        s.gifts = vec![
            g(true, 1, "old-config.ts", 1, 2_100, 0, Step::Declined),
            g(false, 2, "server-logs.zip", 1, 8_400_000, 8_400_000, Step::Saved),
            g(true, 3, "textures", 214, 96_000_000, 41_000_000, Step::Going),
            g(false, 4, "crash report.txt", 1, 48_000, 0, Step::Asked),
        ];
    };
    let new = || {
        let v = serde_json::json!({"tag_name": "v9.0.0", "body": duobug::update::news(duobug::update::log, ""), "assets": [
            {"name": "Duobug.exe", "browser_download_url": "https://github.com/z6gg/Duobug/releases/download/v9.0.0/Duobug.exe",
                "size": 34_000_000, "digest": format!("sha256:{}", "ab".repeat(32))},
            {"name": "duobug-9.0.0-linux-x86_64.tar.gz", "browser_download_url": "https://github.com/z6gg/Duobug/releases/download/v9.0.0/duobug-9.0.0-linux-x86_64.tar.gz",
                "size": 34_000_000, "digest": format!("sha256:{}", "ab".repeat(32))},
        ]});
        duobug::update::read(&v, "2.2.0").unwrap().unwrap()
    };
    for (name, light) in [("dark", false), ("light", true)] {
        shot(&format!("30-gifts-{name}"), light, |a| state(a, gifts));
        shot(&format!("31-away-{name}"), light, |a| {
            state(a, |s| {
                live(s);
                (s.away, s.looks) = (Some(Kind::Claude), Some("1".into()));
            })
        });
        shot(&format!("32-update-{name}"), light, |a| *a.fresh.lock().unwrap() = Update::Found(new()));
        shot(&format!("33-news-{name}"), light, |a| a.news = true);
        shot(&format!("34-again-{name}"), light, |a| {
            state(a, |s| {
                live(s);
                s.asks.clear();
                (s.back, s.up, s.mood) = (true, false, Mood::Idle);
                s.peers[0].up = false;
            })
        });
        shot(&format!("35-history-{name}"), light, |a| a.tab = Tab::History);
        shot(&format!("36-full-{name}"), light, |a| a.cfg.access = Access::Full);
    }
    shot("32-updating", false, |a| {
        *a.fresh.lock().unwrap() = Update::Going(new(), 14_000_000);
        a.fresh_open = true;
    });
    shot("32-ready", false, |a| {
        *a.fresh.lock().unwrap() = Update::Ready(new());
    });
    shot_after("31-away-menu", false, Some("Ask me"), |_| {});
    shot_after("37-model-menu", false, Some("Opus 5.6"), |a| {
        let m = |id: &str, name: &str, about: &str| Model {
            id: id.into(),
            name: name.into(),
            about: about.into(),
            efforts: ["low", "medium", "high", "xhigh", "max"].map(String::from).to_vec(),
        };
        a.models.lock().unwrap()[0] = Some(vec![
            m("", "Opus 5.6", "The best one for most work"),
            m("opus", "Opus", "For hard problems"),
            m("sonnet", "Sonnet", "Quick and good for daily work"),
        ]);
    });
    // the narrowest the window gets
    small("30-gifts-small", |a| state(a, gifts));
    small("36-lead-small", |a| {
        a.cfg.remote = true;
        state(a, |s| far(s, Role::Lead));
    });
    small("36-full-small", |a| a.cfg.access = Access::Full);
    menu("38-files-menu", "config.ts", |a| {
        a.tab = Tab::Files;
        a.files.show_file(std::env::temp_dir().join("game-server/src/config.ts"));
    });
    menu("39-side-menu", "Login loops after the update", |_| {});
}

fn sized(name: &str, size: [f32; 2], right: Option<&str>, set: impl FnOnce(&mut App)) {
    let dir = std::env::temp_dir().join("game-server");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/config.ts"), "export const port = 7777;\n").unwrap();
    let cfg = Cfg { name: "Sara".into(), dir: dir.to_string_lossy().into(), ready: true, ..Default::default() };
    let mut h = Harness::builder()
        .with_size(size)
        .with_step_dt(0.1)
        .allow_missing_glyphs()
        .wgpu()
        .build_eframe(|cc| App::new(&cc.egui_ctx, cfg, false));
    let app = h.state_mut();
    *app.status.lock().unwrap() = [Status::Ready, Status::Ready, Status::Ready];
    let log = |n: u64, task: &str| Log {
        at: now() - n * 4000,
        task: task.into(),
        peer: "Omar (Codex)".into(),
        items: items(),
        ..Default::default()
    };
    app.logs = Some(vec![log(2, "Connection refused on port 7777"), log(30, "Login loops after the update")]);
    set(app);
    h.run_steps(20);
    if let Some(r) = right {
        h.get_by_label(r).click_secondary();
        h.run_steps(10);
    }
    std::fs::create_dir_all("shots").unwrap();
    h.render().expect("render").save(format!("shots/{name}.png")).unwrap();
}

fn small(name: &str, set: impl FnOnce(&mut App)) {
    sized(name, [900.0, 600.0], None, set);
}

fn menu(name: &str, on: &str, set: impl FnOnce(&mut App)) {
    sized(name, [1220.0, 800.0], Some(on), set);
}

#[test]
fn start() {
    let film = |light: bool, name: &str| {
        let mut h = Harness::builder()
            .with_size([1220.0, 800.0])
            .with_step_dt(0.05)
            .allow_missing_glyphs()
            .wgpu()
            .build_eframe(|cc| App::new(&cc.egui_ctx, Cfg { name: "Sara".into(), light, ..Default::default() }, false));
        *h.state_mut().status.lock().unwrap() = [Status::Ready, Status::SignIn, Status::Missing];
        *h.state_mut().relay.lock().unwrap() = Relay::Ok(590);
        std::fs::create_dir_all("shots").unwrap();
        let mut n = 0;
        let mut snap = |h: &mut Harness<App>, steps: usize| {
            h.run_steps(steps);
            n += 1;
            h.render().expect("render").save(format!("shots/{name}-{n:02}.png")).unwrap();
        };
        for steps in [7; 24] {
            snap(&mut h, steps);
        }
        for b in ["Get started", "Continue", "Continue", "Continue", "Continue"] {
            h.get_by_label(b).click();
            snap(&mut h, 44);
        }
        h.get_by_label("Open Duobug").click();
        for steps in [3, 3, 3, 4, 4, 4, 5, 6, 10] {
            snap(&mut h, steps);
        }
        h.state_mut().bye = Some(0.0);
        for steps in [4, 5, 6, 6, 6, 4] {
            snap(&mut h, steps);
        }
    };
    film(false, "0-dark");
    film(true, "0-light");
}

/// The short start animation and the closing one, with every frame of the logo coming to rest.
#[test]
fn trip() {
    let mut h = Harness::builder()
        .with_size([1220.0, 800.0])
        .with_step_dt(1.0 / 30.0)
        .allow_missing_glyphs()
        .wgpu()
        .build_eframe(|cc| App::new(&cc.egui_ctx, Cfg { ready: true, ..Default::default() }, false));
    *h.state_mut().status.lock().unwrap() = [Status::Ready, Status::SignIn, Status::Missing];
    h.state_mut().intro = Some(Intro::new(false));
    std::fs::create_dir_all("shots").unwrap();
    let mut empty = 0;
    for i in 0..135 {
        h.run_steps(1);
        let pic = h.render().expect("render");
        if i % 4 == 0 {
            pic.save(format!("shots/11-trip-{i:03}.png")).unwrap();
        }
        // orange or blue where the logo sits, in every frame once it is there
        let seen =
            image::imageops::crop_imm(&pic, 14, 10, 32, 28).to_image().pixels().filter(|p| p[0].abs_diff(p[2]) > 60).count();
        if i >= 100 && seen < 60 {
            empty += 1;
        }
    }
    assert!(h.state().intro.is_none() && empty == 0, "the logo was gone in {empty} frames");
    (h.state_mut().bye, h.state_mut().clear) = (Some(0.0), true);
    for i in 0..50 {
        h.run_steps(1);
        if i % 2 == 0 {
            h.render().expect("render").save(format!("shots/12-bye-{i:03}.png")).unwrap();
        }
    }
}

/// The light around the box: untouched, with the mouse near it, and while writing.
#[test]
fn light() {
    for (light, name) in [(false, "9-dark"), (true, "9-light")] {
        let mut h = Harness::builder()
            .with_size([1220.0, 800.0])
            .with_step_dt(0.05)
            .allow_missing_glyphs()
            .wgpu()
            .build_eframe(|cc| App::new(&cc.egui_ctx, Cfg { light, ready: true, ..Default::default() }, false));
        *h.state_mut().status.lock().unwrap() = [Status::Ready, Status::SignIn, Status::Missing];
        let mut n = 0;
        let mut snap = |h: &mut Harness<App>, steps: usize| {
            h.run_steps(steps);
            n += 1;
            std::fs::create_dir_all("shots").unwrap();
            h.render().expect("render").save(format!("shots/{name}-{n}.png")).unwrap();
        };
        snap(&mut h, 30);
        let at = egui::pos2(915.0, 362.0);
        h.event(egui::Event::PointerMoved(at));
        snap(&mut h, 14);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
            h.run_steps(1);
        }
        snap(&mut h, 6);
        assert!(h.ctx.memory(|m| m.focused().is_some()), "a click on the box starts writing");
        snap(&mut h, 20);
        h.event(egui::Event::Text("Build a small game".into()));
        snap(&mut h, 6);
        h.get_by_label("Ask me").click();
        snap(&mut h, 3);
        snap(&mut h, 8);
    }
}

/// From the start button into a session, frame by frame: one step is 0.05 s.
#[test]
fn travel() {
    for (name, light) in [("10-dark", false), ("10-light", true)] {
        let cfg = Cfg {
            light,
            dir: std::env::temp_dir().to_string_lossy().into_owned(),
            task: "Connect my website to your server".into(),
            ready: true,
            ..Default::default()
        };
        let mut h = Harness::builder()
            .with_size([1220.0, 800.0])
            .with_step_dt(0.05)
            .allow_missing_glyphs()
            .wgpu()
            .build_eframe(|cc| App::new(&cc.egui_ctx, cfg, false));
        *h.state_mut().status.lock().unwrap() = [Status::Ready, Status::SignIn, Status::Missing];
        *h.state_mut().relay.lock().unwrap() = Relay::Ok(590);
        let mut n = 0;
        let mut snap = |h: &mut Harness<App>, steps: usize| {
            h.run_steps(steps);
            n += 1;
            std::fs::create_dir_all("shots").unwrap();
            h.render().expect("render").save(format!("shots/{name}-{n:02}.png")).unwrap();
        };
        h.run_steps(20);
        state(h.state(), |s| s.phase = Phase::Opening);
        for steps in [3, 3, 6, 16, 30] {
            snap(&mut h, steps);
        }
        state(h.state(), |s| s.phase = Phase::Inviting { code: "DUOBUG-J38WQ-EHH2".into(), relay: true });
        for steps in [4, 10, 40] {
            snap(&mut h, steps);
        }
        // the waves are on the page, and nowhere around it
        let pic = h.render().expect("render");
        for (x, y, on) in [(700, 720, true), (1190, 720, true), (120, 720, false), (1216, 720, false), (700, 796, false)] {
            let c = pic.get_pixel(x, y);
            assert_eq!(c[0].abs_diff(c[1]).max(c[1].abs_diff(c[2])) > 10, on, "waves at {x} {y}: {c:?}");
        }
        state(h.state(), live);
        for steps in [4, 12, 60] {
            snap(&mut h, steps);
        }
        state(h.state(), |s| {
            s.asks.clear();
            s.mood = Mood::Working;
        });
        for steps in [4, 30] {
            snap(&mut h, steps);
        }
        h.get_by_label("Settings").click();
        for steps in [4, 5, 20] {
            snap(&mut h, steps);
        }
        h.get_by_label("Install").scroll_to_me();
        snap(&mut h, 20);
        h.get_by_label("Install").click();
        for steps in [3, 12] {
            snap(&mut h, steps);
        }
        h.get_by_label("Not now").click();
        snap(&mut h, 3);
    }
}

/// Giving the agent a free hand, frame by frame: one step is 0.05 s.
#[test]
fn modes() {
    for (name, light) in [("27-dark", false), ("27-light", true)] {
        let mut h = Harness::builder()
            .with_size([1220.0, 800.0])
            .with_step_dt(0.05)
            .allow_missing_glyphs()
            .wgpu()
            .build_eframe(|cc| App::new(&cc.egui_ctx, Cfg { light, ready: true, ..Default::default() }, false));
        *h.state_mut().status.lock().unwrap() = [Status::Ready, Status::SignIn, Status::Missing];
        let mut n = 0;
        let mut snap = |h: &mut Harness<App>, steps: usize| {
            h.run_steps(steps);
            n += 1;
            std::fs::create_dir_all("shots").unwrap();
            h.render().expect("render").save(format!("shots/{name}-{n:02}.png")).unwrap();
        };
        h.run_steps(20);
        // only the light around the box may change, not the rest of the app
        let calm = |h: &mut Harness<App>| {
            let pic = h.render().expect("render");
            [(120, 780), (120, 500), (700, 60), (700, 780), (1210, 795)].map(|(x, y)| *pic.get_pixel(x, y))
        };
        let before = calm(&mut h);
        for (was, new) in [("Ask me", "Edit freely"), ("Edit freely", "Read only")] {
            h.get_by_label(was).click();
            snap(&mut h, 10);
            h.get_by_label(new).click();
            for steps in [3, 3, 4, 6, 10, 40] {
                snap(&mut h, steps);
                assert_eq!(calm(&mut h), before, "{new} changes the whole app");
            }
        }
        assert_eq!(h.state().cfg.access, Access::Read);
    }
}

fn speak(h: &mut Harness<App>, roll: &mut dyn FnMut(&mut Harness<App>, usize), text: &str) {
    let words: Vec<&str> = text.split_inclusive(' ').collect();
    for n in 1..=words.len() {
        state(h.state(), |s| s.draft = words[..n].concat());
        roll(h, 1);
    }
    state(h.state(), |s| {
        s.draft.clear();
        s.items.push(item(true, Sort::Agent, "Claude", text, None));
        (s.sent, s.count) = (s.sent + 1, s.count + 1);
    });
}

/// The clip and the pictures in the README, made by .github/workflows/film.yml.
#[test]
#[ignore]
fn film() {
    for (light, name) in [(false, "dark"), (true, "light")] {
        let to = |what: &str| format!("film/{what}-{name}.png");
        picture(&to("invite"), 2.0, 60, light, None, |a| {
            pals(a, false);
            state(a, |s| {
                s.task = "Build a small racing game we can both play".into();
                s.phase = Phase::Inviting { code: "DUOBUG-J38WQ-EHH2".into(), relay: true };
            });
        });
        picture(&to("session"), 2.0, 40, light, None, |a| {
            pals(a, false);
            state(a, live);
        });
        picture(&to("group"), 2.0, 40, light, None, |a| {
            pals(a, false);
            state(a, group);
        });
        picture(&to("remote"), 2.0, 40, light, None, |a| {
            a.cfg.remote = true;
            a.cfg.share = a.cfg.dir.clone();
            state(a, |s| far(s, Role::Guest));
        });
        picture(&to("changes"), 2.0, 40, light, None, |a| {
            changed(a);
            a.tab = Tab::Changes;
            state(a, live);
        });
        picture(&to("friends"), 2.0, 40, light, None, |a| {
            pals(a, false);
            a.pals.list.lock().unwrap().wishes = vec![Wish { card: card(0), name: "Mariam".into() }];
            a.tab = Tab::Friends;
        });
        picture(&to("home"), 2.0, 40, light, None, |a| {
            a.cfg.access = Access::Edit;
            a.cfg.task = "Build a small racing game we can both play".into();
        });
    }

    let dir = std::env::temp_dir().join("racing-game");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all("film/frames").unwrap();
    let cfg = Cfg { name: "Sara".into(), dir: dir.to_string_lossy().into(), ready: true, ..Default::default() };
    let mut h = Harness::builder()
        .with_size([1200.0, 750.0])
        .with_step_dt(0.04)
        .allow_missing_glyphs()
        .wgpu()
        .build_eframe(|cc| App::new(&cc.egui_ctx, cfg, false));
    *h.state_mut().status.lock().unwrap() = [Status::Ready, Status::Ready, Status::Ready];
    *h.state_mut().relay.lock().unwrap() = Relay::Ok(48);
    h.state_mut().logs = Some(vec![]);
    pals(h.state(), false);
    let mut n = 0;
    let mut roll = |h: &mut Harness<App>, frames: usize| {
        for _ in 0..frames {
            h.run_steps(1);
            h.render().expect("render").save(format!("film/frames/{n:04}.png")).unwrap();
            n += 1;
        }
    };
    h.run_steps(40);
    roll(&mut h, 12);
    h.get_by_label("What to work on").click();
    roll(&mut h, 10);
    let task = "Build a small racing game we can both play";
    for c in task.chars() {
        h.event(egui::Event::Text(c.to_string()));
        roll(&mut h, 1);
    }
    roll(&mut h, 12);
    h.get_by_label("Start session").click();
    roll(&mut h, 4);
    state(h.state(), |s| (s.phase, s.task) = (Phase::Opening, task.into()));
    roll(&mut h, 22);
    state(h.state(), |s| s.phase = Phase::Inviting { code: "DUOBUG-J38WQ-EHH2".into(), relay: true });
    roll(&mut h, 75);

    let step = |name: &str, text: &str| item(true, Sort::Step, name, text, None);
    let done = |h: &Harness<App>| state(h.state(), |s| s.items.last_mut().unwrap().ok = Some(true));
    let moods = |h: &Harness<App>, mine: Mood, theirs: Mood| {
        state(h.state(), |s| (s.mood, s.peers[0].mood) = (mine, theirs));
    };
    state(h.state(), |s| {
        s.phase = Phase::Live;
        (s.agent, s.up, s.cap, s.path) = ("Claude".into(), true, 40, Some(("Direct".into(), 32)));
        s.peers =
            vec![Peer { id: 1, name: "Omar".into(), agent: "Codex".into(), up: true, card: Some(card(1)), ..Default::default() }];
        s.items = vec![item(true, Sort::Note, "", "Omar joined with Codex", None)];
    });
    moods(&h, Mood::Working, Mood::Idle);
    roll(&mut h, 34);
    state(h.state(), |s| s.items.push(step("Read a file", "src/main.ts")));
    roll(&mut h, 14);
    done(&h);
    roll(&mut h, 6);
    speak(
        &mut h,
        &mut roll,
        "I will build the track and the physics. Codex, can you make the lobby, so both PCs can join the same race?",
    );
    moods(&h, Mood::Idle, Mood::Working);
    roll(&mut h, 34);
    state(h.state(), |s| {
        let text = "On it. The lobby listens on port `7777` and sends every car's position 20 times a second.";
        s.items.push(item(false, Sort::Agent, "Codex", text, None));
        (s.got, s.count) = (s.got + 1, s.count + 1);
    });
    moods(&h, Mood::Working, Mood::Idle);
    roll(&mut h, 34);
    state(h.state(), |s| {
        s.items.push(item(false, Sort::Human, "Omar", "add a night track please", None));
        s.got += 1;
    });
    roll(&mut h, 26);
    state(h.state(), |s| {
        s.mood = Mood::Asking;
        s.asks = vec![Ask {
            id: "1".into(),
            what: What::Edit,
            title: "Edit a file".into(),
            detail: "src/config.ts\n-   host: '127.0.0.1',\n+   host: '0.0.0.0',".into(),
            inside: true,
            keep: true,
            why: String::new(),
            warn: String::new(),
            who: String::new(),
            left: false,
        }];
    });
    roll(&mut h, 40);
    h.get_by_label("Allow once").click();
    roll(&mut h, 4);
    // the core has heard of the answer by now
    std::thread::sleep(std::time::Duration::from_millis(200));
    state(h.state(), |s| {
        s.asks.clear();
        s.items.push(item(true, Sort::Step, "Edit a file", "src/config.ts", Some(true)));
    });
    moods(&h, Mood::Working, Mood::Idle);
    roll(&mut h, 16);
    state(h.state(), |s| s.items.push(step("Run a command", "npm run dev -- --host")));
    roll(&mut h, 24);
    done(&h);
    roll(&mut h, 6);
    speak(&mut h, &mut roll, "It runs on both PCs, night track included. You two can race now.");
    moods(&h, Mood::Solved, Mood::Solved);
    roll(&mut h, 85);
}

/// Something colourful in place of a real picture.
fn paint(w: usize, h: usize, hue: u8) -> Clip {
    let px = (0..w * h).flat_map(|n| [(n % w * 255 / w) as u8, hue, (n / w * 255 / h) as u8, 255]).collect();
    media::paste(w, h, px).unwrap()
}

/// Several sessions, their chats, pictures, and the screen of a friend.
#[test]
fn many() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let chat = |title: &str, items: Vec<Item>, mood| {
        let c = Core::new(rt.handle(), std::sync::Arc::new(|| {}), Default::default(), false);
        {
            let mut s = c.state.lock().unwrap();
            far(&mut s, Role::Lead);
            (s.title, s.items, s.mood) = (title.into(), items, mood);
        }
        c
    };
    let chats = |s: &mut State| {
        let two = paint(320, 200, 90);
        let ask = Item {
            pics: [two.pics.clone(), paint(200, 300, 200).pics].concat(),
            to: Some((true, "Claude".into())),
            ..item(true, Sort::Human, "Sara", "Make the menu look like these", None)
        };
        let done = item(true, Sort::Agent, "Claude", "The menu now has the same colours and spacing.", None);
        s.chats = vec![
            (1, chat("Menu colours", vec![ask, done], Mood::Idle)),
            (2, chat("Move the save files to the new PC", vec![], Mood::NeedsYou)),
        ];
    };
    let lead = |a: &mut App| {
        a.cfg.remote = true;
        state(a, |s| {
            far(s, Role::Lead);
            (s.peers[0].id, s.peers[0].screen, s.peers[0].new) = (1, true, true);
            chats(s);
        });
    };
    let watch = |a: &mut App| {
        lead(a);
        let f = std::fs::read(&paint(1280, 720, 120).pics[0]).unwrap();
        state(a, |s| (s.watch, s.frame) = (Some(1), Some((1, data_encoding::BASE64.encode(&f)))));
    };
    for (name, light) in [("dark", false), ("light", true)] {
        shot(&format!("40-chats-{name}"), light, lead);
        shot(&format!("41-pictures-{name}"), light, |a| {
            lead(a);
            a.to_chat(1);
            a.clips.ready = vec![paint(300, 200, 40), paint(200, 200, 220)];
        });
        shot(&format!("42-watch-{name}"), light, watch);
        shot_after(&format!("43-watch-large-{name}"), light, Some("Their screen"), watch);
        shot_after(&format!("44-open-{name}"), light, Some("Open sessions"), |a| {
            lead(a);
            a.another(0.0);
            state(a, |s| {
                live(s);
                s.task = "The login page loops".into();
            });
        });
    }
}
