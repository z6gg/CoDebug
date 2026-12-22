//! Draws every screen to shots/*.png, so a change to the UI can be looked at from CI.

use codebug::agent::{Ask, Kind, Status, What};
use codebug::core::{Item, Mood, Peer, Phase, Sort, State};
use codebug::store::{Cfg, Log, now};
use codebug::ui::{App, Intro, Relay, Tab};
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn item(mine: bool, sort: Sort, name: &str, text: &str, ok: Option<bool>) -> Item {
    Item { mine, sort, name: name.into(), text: text.into(), id: String::new(), ok }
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
            "The server only listens on `127.0.0.1:7777`, so it refuses anything from outside this PC.\n\nCan you run this and send me the full output?\n```powershell\nTest-NetConnection 26.136.162.196 -Port 7777\n```",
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
    s.peer = Some(Peer { name: "Omar".into(), agent: "Codex".into(), mood: Mood::Working, note: String::new() });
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
    }];
}

fn shot(name: &str, light: bool, set: impl FnOnce(&mut App)) {
    shot_after(name, light, None, set);
}

fn shot_after(name: &str, light: bool, click: Option<&str>, set: impl FnOnce(&mut App)) {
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
        .allow_missing_glyphs()
        .wgpu()
        .build_eframe(|cc| App::new(&cc.egui_ctx, cfg, false));
    let app = h.state_mut();
    *app.status.lock().unwrap() = [Status::Ready, Status::SignIn, Status::Missing];
    *app.relay.lock().unwrap() = Relay::Ok(590);
    app.ways = vec![("Radmin VPN", "26.136.162.196".parse().unwrap()), ("Tailscale", "100.71.122.33".parse().unwrap())];
    let old = |h: u64, task: &str| Log {
        at: now() - h * 3700,
        task: task.into(),
        peer: "Omar (Codex)".into(),
        solved: true,
        items: items(),
    };
    app.logs = Some(vec![
        old(2, "Connection refused on port 7777"),
        old(30, "Login loops after the update"),
        old(75, "الصور مش بتظهر عند صاحبي"),
    ]);
    set(app);
    h.run_steps(12);
    if let Some(c) = click {
        h.get_by_label(c).click();
        h.run_steps(12);
    }
    let img = h.render().expect("render");
    std::fs::create_dir_all("shots").unwrap();
    img.save(format!("shots/{name}.png")).unwrap();
}

fn state(app: &App, f: impl FnOnce(&mut State)) {
    f(&mut app.core.state.lock().unwrap());
}

#[test]
fn screens() {
    shot("1-start", false, |_| {});
    shot("2-invite", false, |a| {
        state(a, |s| s.phase = Phase::Inviting { code: "cd1-".to_owned() + &"IL5k9QzXw7Rr2TnVb8Yp".repeat(9), relay: true })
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
        let d = std::env::temp_dir().join("cd-shot");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("config.ts"),
            "export const config = {\n  port: 7777,\n  host: '127.0.0.1',\n  tickrate: 30,\n};\n",
        )
        .unwrap();
        let s = codebug::snap::Snap::take(&d);
        std::fs::write(d.join("config.ts"), "export const config = {\n  port: 7777,\n  host: '0.0.0.0',\n  tickrate: 30,\n};\n")
            .unwrap();
        std::fs::write(d.join("notes.md"), "The server has to listen on every address.\n").unwrap();
        *a.changes.lock().unwrap() = s.changes();
        std::fs::remove_dir_all(d).unwrap();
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
    shot("8-settings", false, |a| a.tab = Tab::Settings);
    shot("8-settings-light", true, |a| a.tab = Tab::Settings);
}

/// The start animation and the setup, frame by frame: one step here is 0.05 s of animation.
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
        for steps in [7, 3, 4, 8, 6, 12, 36] {
            snap(&mut h, steps);
        }
        for b in ["Get started", "Continue", "Continue", "Continue", "Continue"] {
            h.get_by_label(b).click();
            snap(&mut h, 44);
        }
        h.get_by_label("Open CoDebug").click();
        for steps in [7, 5, 5, 6, 16] {
            snap(&mut h, steps);
        }
        h.state_mut().bye = Some(0.0);
        for steps in [4, 4, 6, 6, 6, 5] {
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
    h.state_mut().bye = Some(0.0);
    for i in 0..50 {
        h.run_steps(1);
        if i % 4 == 0 {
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
        let at = egui::pos2(800.0, 362.0);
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
        state(h.state(), |s| {
            s.phase = Phase::Inviting { code: "cd1-".to_owned() + &"IL5k9QzXw7Rr2TnVb8Yp".repeat(9), relay: true }
        });
        for steps in [4, 10, 40] {
            snap(&mut h, steps);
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
