//! `helm-core hook` and `helm-core notify`: tiny commands a launched agent runs to tell the daemon
//! what is happening. They must never slow down or break the agent, so every failure is silent and
//! only the few fields needed are forwarded (never prompts or replies).

use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(2);

fn post(body: serde_json::Value) -> Option<()> {
    let session = std::env::var("HELM_CORE_SESSION").ok()?;
    let port: u16 = std::env::var("HELM_CORE_PORT").ok()?.parse().ok()?;
    let data_dir = std::env::var("HELM_CORE_DATA_DIR").ok()?;
    let token = std::fs::read_to_string(std::path::Path::new(&data_dir).join("token")).ok()?;

    let mut body = body;
    body["session"] = session.into();
    let body = body.to_string();
    let mut stream =
        TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), TIMEOUT).ok()?;
    stream.set_read_timeout(Some(TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(TIMEOUT)).ok()?;
    let request = format!(
        "POST /api/hook HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        token.trim(),
        body.len()
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut sink = Vec::new();
    stream.read_to_end(&mut sink).ok()?;
    Some(())
}

/// Maps a Claude Code hook name to the daemon's event vocabulary.
fn claude_event(name: &str) -> Option<&'static str> {
    Some(match name {
        "UserPromptSubmit" => "prompt_submitted",
        "Notification" => "needs_input",
        "PostToolUse" => "tool_finished",
        "Stop" => "turn_complete",
        "SubagentStart" => "subagent_start",
        "SubagentStop" => "subagent_stop",
        _ => return None,
    })
}

/// Claude Code hook: the event arrives as JSON on stdin.
pub fn run_hook() {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let Ok(payload) = serde_json::from_str::<serde_json::Value>(&input) else {
        return;
    };
    let Some(event) = payload["hook_event_name"].as_str().and_then(claude_event) else {
        return;
    };
    post(serde_json::json!({
        "event": event,
        "agent_id": payload["agent_id"].as_str(),
        "agent_type": payload["agent_type"].as_str(),
        "conversation": payload["session_id"].as_str(),
    }));
}

/// Codex `notify` command: the event arrives as the last argument.
pub fn run_notify(args: &[String]) {
    let Some(Ok(payload)) = args
        .last()
        .map(|raw| serde_json::from_str::<serde_json::Value>(raw))
    else {
        return;
    };
    if payload["type"].as_str() == Some("agent-turn-complete") {
        post(
            serde_json::json!({ "event": "turn_complete", "conversation": payload["thread-id"].as_str() }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_claude_hooks_are_forwarded() {
        assert_eq!(claude_event("Stop"), Some("turn_complete"));
        assert_eq!(claude_event("Notification"), Some("needs_input"));
        assert_eq!(claude_event("PreCompact"), None);
    }
}
