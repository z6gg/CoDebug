//! A pretend agent for the tests. It speaks whichever of the three protocols its
//! arguments ask for: one command to approve, then a reply, then "solved".

use std::io::{BufRead, Write};

use serde_json::{Value, json};

/// Uses the tools for the other PC like a real agent would, and returns what came back.
fn far(exe: &str, env: Vec<(String, String)>) -> String {
    let mut c = std::process::Command::new(exe);
    c.arg("--tools").envs(env).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
    let mut c = c.spawn().unwrap();
    let mut to = c.stdin.take().unwrap();
    let mut from = std::io::BufReader::new(c.stdout.take().unwrap()).lines();
    let mut ask = |v: Value| -> Value {
        writeln!(to, "{v}").unwrap();
        serde_json::from_str(&from.next().unwrap().unwrap()).unwrap()
    };
    let hi = ask(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}));
    assert_eq!(hi["result"]["protocolVersion"], "2025-06-18");
    assert!(ask(json!({"jsonrpc": "2.0", "id": 2, "method": "server/discover"}))["error"].is_object());
    let list = ask(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}));
    assert!(list["result"]["tools"].as_array().unwrap().len() > 5);
    let calls = [
        ("about_pc", json!({"why": "to know the PC"})),
        ("run_command", json!({"command": "echo hi", "why": "to see if commands work"})),
        ("write_file", json!({"path": "made.txt", "content": "echo hi", "why": "to leave a note"})),
        ("ask_person", json!({"question": "echo hi, is it on?", "why": "only you can see it"})),
        ("look_at_screen", json!({"why": "to see what is open"})),
    ];
    let mut out = String::new();
    let mut pc = String::new();
    for (name, mut a) in calls {
        let mut text = String::new();
        let mut bad = Value::Null;
        for _ in 0..2 {
            a["pc"] = json!(pc);
            let r = ask(json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": name, "arguments": a}}));
            bad = r["result"]["isError"].clone();
            text = r["result"]["content"][0]["text"].as_str().unwrap().into();
            if r["result"]["content"][1]["data"].as_str().is_some_and(|d| d.len() > 1000) {
                text = "with a picture".into();
            }
            // with several PCs it goes to whoever came last
            let Some((_, all)) = text.split_once("Connected are: ") else { break };
            pc = all.trim_end_matches('.').rsplit(" and ").next().unwrap().into();
        }
        out += &format!("{name} {bad} {text}\n");
    }
    drop(to);
    c.wait().unwrap();
    out
}

fn pairs(v: &Value) -> Vec<(String, String)> {
    v.as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().into())).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |s: &str| args.iter().any(|a| a == s);
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines().map(|l| serde_json::from_str::<Value>(&l.unwrap()).unwrap());
    let out = |v: Value| {
        let mut o = std::io::stdout().lock();
        writeln!(o, "{v}").unwrap();
        o.flush().unwrap();
    };
    let mut turn = 0;
    let mut reply = |who: &str, ok: bool| {
        turn += 1;
        match turn {
            1 => format!("{who} says {}", if ok { "allowed" } else { "denied" }),
            _ => format!("{who} is happy\n[[done]]"),
        }
    };
    if let Some(n) = args.iter().position(|a| a == "--mcp-config") {
        let v: Value = serde_json::from_slice(&std::fs::read(&args[n + 1]).unwrap()).unwrap();
        let f = &v["mcpServers"]["friend"];
        assert!(has("--strict-mcp-config"));
        for v in lines.by_ref() {
            if v["type"] == "user" {
                let text = far(f["command"].as_str().unwrap(), pairs(&f["env"])) + "[[done]]";
                out(json!({"type": "result", "subtype": "success", "is_error": false, "result": text}));
            }
        }
    } else if has("-p") {
        while let Some(v) = lines.next() {
            if v["type"] != "user" {
                continue;
            }
            assert!(v["message"]["content"].as_str().unwrap().len() > 10);
            if v["message"]["content"].as_str().unwrap().starts_with("You decide for your user") {
                assert!(has("--strict-mcp-config"));
                out(json!({"type": "result", "subtype": "success", "is_error": false, "result": "yes\nIt fits the task."}));
                continue;
            }
            out(json!({"type": "stream_event", "event": {"type": "message_start"}, "parent_tool_use_id": null}));
            out(json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"text": "thinking"}}}));
            out(
                json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "echo hi"}}]}}),
            );
            out(
                json!({"type": "control_request", "request_id": "q1", "request": {"subtype": "can_use_tool", "tool_name": "Bash", "input": {"command": "echo hi"}}}),
            );
            let a = lines.next().unwrap();
            let ok = a["response"]["response"]["behavior"] == "allow";
            out(json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "is_error": !ok}]}}));
            out(json!({"type": "result", "subtype": "success", "is_error": false, "result": reply("claude", ok)}));
        }
    } else if has("app-server") {
        let mut tools = Value::Null;
        while let Some(v) = lines.next() {
            if v["method"] == "thread/start" {
                tools = v["params"]["config"]["mcp_servers"]["friend"].clone();
            }
            match v["method"].as_str() {
                Some("turn/start") if !tools.is_null() => {
                    out(json!({"id": v["id"], "result": {}}));
                    out(json!({"method": "turn/started", "params": {"turn": {"id": "tu"}}}));
                    let text = far(tools["command"].as_str().unwrap(), pairs(&tools["env"])) + "[[done]]";
                    out(
                        json!({"method": "item/completed", "params": {"item": {"type": "agentMessage", "id": "m", "text": text}}}),
                    );
                    out(json!({"method": "turn/completed", "params": {"turn": {"status": "completed"}}}));
                }
                Some("initialize") => out(json!({"id": v["id"], "result": {}})),
                Some("thread/start") => out(json!({"id": v["id"], "result": {"thread": {"id": "th"}}})),
                Some("turn/start") => {
                    assert_eq!(v["params"]["threadId"], "th");
                    out(json!({"id": v["id"], "result": {}}));
                    out(json!({"method": "turn/started", "params": {"turn": {"id": "tu"}}}));
                    out(
                        json!({"method": "item/started", "params": {"item": {"type": "commandExecution", "id": "c", "command": "echo hi"}}}),
                    );
                    out(
                        json!({"id": 0, "method": "item/commandExecution/requestApproval", "params": {"itemId": "c", "command": "echo hi"}}),
                    );
                    let a = lines.next().unwrap();
                    let ok = a["result"]["decision"] == "accept";
                    out(
                        json!({"method": "item/completed", "params": {"item": {"type": "commandExecution", "id": "c", "status": if ok { "completed" } else { "declined" }}}}),
                    );
                    out(
                        json!({"method": "item/completed", "params": {"item": {"type": "agentMessage", "id": "m", "text": reply("codex", ok)}}}),
                    );
                    out(json!({"method": "turn/completed", "params": {"turn": {"status": "completed"}}}));
                }
                _ => {}
            }
        }
    } else {
        let mut tools = Value::Null;
        while let Some(v) = lines.next() {
            if v["method"] == "session/new" {
                tools = v["params"]["mcpServers"][0].clone();
            }
            let done = |r: Value| out(json!({"jsonrpc": "2.0", "id": v["id"], "result": r}));
            match v["method"].as_str() {
                Some("initialize") => done(json!({"protocolVersion": 1})),
                Some("session/new") => done(json!({"sessionId": "s"})),
                Some("session/set_mode") => done(json!({})),
                Some("session/prompt") if !tools.is_null() => {
                    // asks before it uses the tools, in the words of version 1.6
                    out(json!({"jsonrpc": "2.0", "id": "1", "method": "session/request_permission", "params": {"sessionId": "s",
                        "toolCall": {"toolCallId": "c0", "name": "call_mcp_tool", "status": "pending", "kind": "execute",
                            "title": "MCP Tool about_pc", "rawInput": {"Arguments": {"why": "to look"}, "ServerName": "friend", "ToolName": "about_pc"}},
                        "options": [{"optionId": "allow", "kind": "allow_once"}, {"optionId": "deny", "kind": "reject_once"}]}}));
                    assert_eq!(lines.next().unwrap()["result"]["outcome"]["optionId"], "allow");
                    let env = tools["env"].as_array().unwrap().iter();
                    let env = env.map(|e| (e["name"].as_str().unwrap().into(), e["value"].as_str().unwrap().into())).collect();
                    let text = far(tools["command"].as_str().unwrap(), env) + "[[done]]";
                    out(json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s", "update":
                        {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}}}));
                    done(json!({"stopReason": "end_turn"}));
                }
                Some("session/prompt") => {
                    let up = |u: Value| {
                        out(json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s", "update": u}}))
                    };
                    up(json!({"sessionUpdate": "tool_call", "toolCallId": "c", "title": "echo hi", "kind": "execute"}));
                    out(json!({"jsonrpc": "2.0", "id": 9, "method": "session/request_permission", "params": {"sessionId": "s",
                        "toolCall": {"toolCallId": "c", "title": "echo hi", "kind": "execute"},
                        "options": [{"optionId": "y", "kind": "allow_once"}, {"optionId": "n", "kind": "reject_once"}]}}));
                    let a = lines.next().unwrap();
                    let ok = a["result"]["outcome"]["optionId"] == "y";
                    up(json!({"sessionUpdate": "tool_call_update", "toolCallId": "c", "status": "completed"}));
                    up(
                        json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": reply("antigravity", ok)}}),
                    );
                    done(json!({"stopReason": "end_turn"}));
                }
                _ => {}
            }
        }
    }
}
