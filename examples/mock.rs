//! A pretend agent for the tests. It speaks whichever of the three protocols its
//! arguments ask for: one command to approve, then a reply, then "solved".

use std::io::{BufRead, Write};

use serde_json::{Value, json};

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
            _ => format!("{who} is happy\n[[solved]]"),
        }
    };
    if has("-p") {
        while let Some(v) = lines.next() {
            if v["type"] != "user" {
                continue;
            }
            assert!(v["message"]["content"].as_str().unwrap().len() > 10);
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
        while let Some(v) = lines.next() {
            match v["method"].as_str() {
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
        while let Some(v) = lines.next() {
            let done = |r: Value| out(json!({"jsonrpc": "2.0", "id": v["id"], "result": r}));
            match v["method"].as_str() {
                Some("initialize") => done(json!({"protocolVersion": 1})),
                Some("session/new") => done(json!({"sessionId": "s"})),
                Some("session/set_mode") => done(json!({})),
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
