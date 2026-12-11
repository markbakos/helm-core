//! Desktop notifications through the platform's own tool. Arguments are passed directly, never via a
//! shell, and failures are ignored: a missing notifier must not affect a session.

use std::process::{Command, Stdio};

pub fn send(title: &str, body: &str) {
    let mut command = platform_command(title, body);
    if let Some(command) = command.as_mut() {
        let _ = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|mut child| {
                // Reap the notifier without blocking the caller.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            });
    }
}

#[cfg(target_os = "linux")]
fn platform_command(title: &str, body: &str) -> Option<Command> {
    let mut command = Command::new("notify-send");
    command.args(["--app-name=Helm Core", "--", title, body]);
    Some(command)
}

#[cfg(target_os = "macos")]
fn platform_command(title: &str, body: &str) -> Option<Command> {
    let quote = |text: &str| format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""));
    let mut command = Command::new("osascript");
    command.args([
        "-e",
        &format!(
            "display notification {} with title {}",
            quote(body),
            quote(title)
        ),
    ]);
    Some(command)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn platform_command(_title: &str, _body: &str) -> Option<Command> {
    None
}
