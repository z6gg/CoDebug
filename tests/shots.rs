//! Draws every screen to shots/*.png, so a change to the UI can be looked at from CI.

use code_debug::agent::{Ask, Status, What};
use code_debug::core::{Item, Mood, Peer, Phase, Sort, State};
use code_debug::store::{Cfg, Log, now};
use code_debug::ui::{App, Relay, Tab};
use egui_kittest::Harness;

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
        ..Default::default()
    };
    let mut h = Harness::builder()
        .with_size([1180.0, 780.0])
        .with_step_dt(0.1)
        .allow_missing_glyphs()
        .wgpu()
        .build_eframe(|cc| App::new(&cc.egui_ctx, cfg, false));
    let app = h.state_mut();
    *app.status.lock().unwrap() = [Status::Ready, Status::SignIn, Status::Missing];
    *app.relay.lock().unwrap() = Relay::Ok(590);
    app.ways = vec![("Radmin VPN", "26.136.162.196".parse().unwrap()), ("Tailscale", "100.71.122.33".parse().unwrap())];
    set(app);
    h.run_steps(12);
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
        let s = code_debug::snap::Snap::take(&d);
        std::fs::write(d.join("config.ts"), "export const config = {\n  port: 7777,\n  host: '0.0.0.0',\n  tickrate: 30,\n};\n")
            .unwrap();
        std::fs::write(d.join("notes.md"), "The server has to listen on every address.\n").unwrap();
        *a.changes.lock().unwrap() = s.changes();
        std::fs::remove_dir_all(d).unwrap();
        a.tab = Tab::Changes;
        state(a, live);
    });
    shot("5-run", false, |a| a.tab = Tab::Run);
    shot("6-files", false, |a| {
        a.files.show_file(std::env::temp_dir().join("game-server").join("src").join("config.ts"));
        a.tab = Tab::Files;
    });
    shot("7-history", false, |a| {
        a.logs = Some(vec![Log {
            at: now() - 7300,
            task: "Connection refused on port 7777".into(),
            peer: "Omar (Codex)".into(),
            solved: true,
            items: items(),
        }]);
        a.tab = Tab::History;
    });
    shot("8-settings", false, |a| a.tab = Tab::Settings);
    shot("8-settings-light", true, |a| a.tab = Tab::Settings);
}
