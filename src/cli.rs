//! `helm-core script add|list`: lets you (or an agent working for you) save commands for a project
//! from a terminal, through the running daemon. The project is the registered one that contains
//! the current folder.

use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, bail};
use serde_json::{Value, json};

pub const SCRIPT_USAGE: &str = "usage:
  helm-core script list [--project DIR]
  helm-core script add NAME -c COMMAND [-s STOP] [-w SECONDS] [-c COMMAND ...] [--project DIR]

Saves a named set of commands for the Helm Core project that contains DIR (default: this folder).
Commands start in the order given. After each -c: -s is how to stop that command (default Ctrl+C),
-w is how many seconds to wait before the next one starts. Adding a name that exists replaces it.";

struct Add {
    name: String,
    project: Option<PathBuf>,
    steps: Vec<Value>,
}

fn parse_add(args: &[String]) -> anyhow::Result<Add> {
    let mut name = None;
    let mut project = None;
    let mut steps: Vec<Value> = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |what: &str| {
            it.next()
                .cloned()
                .with_context(|| format!("{arg} needs {what}"))
        };
        match arg.as_str() {
            "-c" | "--command" => {
                steps.push(json!({ "command": value("a command")?, "delay_secs": 0 }));
            }
            "-s" | "--stop" => {
                let stop = value("a stop command")?;
                steps.last_mut().context("-s must come after a -c")?["stop"] = stop.into();
            }
            "-w" | "--wait" => {
                let secs: u32 = value("a number of seconds")?
                    .parse()
                    .context("-w needs a whole number of seconds")?;
                steps.last_mut().context("-w must come after a -c")?["delay_secs"] = secs.into();
            }
            "--project" => project = Some(PathBuf::from(value("a folder")?)),
            other if other.starts_with('-') => bail!("unknown option {other}\n{SCRIPT_USAGE}"),
            other if name.is_none() => name = Some(other.to_string()),
            other => bail!("unexpected {other:?}; quote the name if it has spaces"),
        }
    }
    if steps.is_empty() {
        bail!("give at least one command with -c\n{SCRIPT_USAGE}");
    }
    Ok(Add {
        name: name.with_context(|| format!("give the script a name\n{SCRIPT_USAGE}"))?,
        project,
        steps,
    })
}

/// The registered project whose folder contains `dir`; the deepest one if they are nested.
fn project_for<'a>(projects: &'a [Value], dir: &Path) -> Option<&'a Value> {
    projects
        .iter()
        .filter_map(|p| {
            let path = std::fs::canonicalize(p["path"].as_str()?).ok()?;
            dir.starts_with(&path)
                .then_some((path.components().count(), p))
        })
        .max_by_key(|(depth, _)| *depth)
        .map(|(_, p)| p)
}

/// Same name replaces, otherwise appended.
fn with_script(mut scripts: Vec<Value>, name: &str, steps: Vec<Value>) -> Vec<Value> {
    let script = json!({ "name": name, "steps": steps });
    match scripts.iter_mut().find(|s| s["name"] == name) {
        Some(existing) => {
            // Keep the id so the script stays the same one.
            let id = existing["id"].clone();
            *existing = script;
            existing["id"] = id;
        }
        None => scripts.push(script),
    }
    scripts
}

fn request(method: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Value> {
    let config = crate::config::Config::load()?;
    let token = std::fs::read_to_string(config.data_dir.join("token")).with_context(|| {
        format!(
            "cannot read the token in {}; is Helm Core installed and has it run once?",
            config.data_dir.display()
        )
    })?;
    let timeout = Duration::from_secs(5);
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, config.port));
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .with_context(|| format!("Helm Core is not running on port {}", config.port))?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let body = body.map(Value::to_string).unwrap_or_default();
    write!(
        stream,
        "{method} /api{path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        config.port,
        token.trim(),
        body.len()
    )?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw)?;
    let (head, text) = raw.split_once("\r\n\r\n").context("empty answer")?;
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .context("unreadable answer")?;
    let json: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    if status >= 400 {
        bail!(
            "{}",
            json["error"]
                .as_str()
                .map_or_else(|| format!("Helm Core answered {status}"), String::from)
        );
    }
    Ok(json)
}

fn find_project(project: Option<PathBuf>) -> anyhow::Result<Value> {
    let dir = match project {
        Some(dir) => dir,
        None => std::env::current_dir()?,
    };
    let dir =
        std::fs::canonicalize(&dir).with_context(|| format!("no folder {}", dir.display()))?;
    let overview = request("GET", "/overview", None)?;
    let projects = overview["projects"].as_array().cloned().unwrap_or_default();
    project_for(&projects, &dir).cloned().with_context(|| {
        format!(
            "{} is not inside a Helm Core project; add the project in Setup first",
            dir.display()
        )
    })
}

pub fn run_script(args: &[String]) -> anyhow::Result<()> {
    match args.first().map(String::as_str) {
        Some("add") => {
            let add = parse_add(&args[1..])?;
            let project = find_project(add.project)?;
            let existing = project["scripts"].as_array().cloned().unwrap_or_default();
            let scripts = with_script(existing, &add.name, add.steps);
            let id = project["id"].as_str().unwrap_or_default();
            request(
                "PUT",
                &format!("/projects/{id}/scripts"),
                Some(&json!(scripts)),
            )?;
            println!(
                "Saved “{}” for {}. Start it from the Projects tab.",
                add.name,
                project["name"].as_str().unwrap_or("the project")
            );
        }
        Some("list") => {
            let project = find_project(match args.get(1).map(String::as_str) {
                Some("--project") => args.get(2).map(PathBuf::from),
                _ => None,
            })?;
            for script in project["scripts"].as_array().into_iter().flatten() {
                println!("{}", script["name"].as_str().unwrap_or(""));
                for step in script["steps"].as_array().into_iter().flatten() {
                    println!("  {}", step["command"].as_str().unwrap_or(""));
                }
            }
        }
        _ => bail!("{SCRIPT_USAGE}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn options_belong_to_the_command_before_them() {
        let add = parse_add(&args(&[
            "Backend",
            "-c",
            "npm run db",
            "-s",
            "docker stop db",
            "-w",
            "3",
            "-c",
            "npm start",
        ]))
        .unwrap();
        assert_eq!(add.name, "Backend");
        assert_eq!(add.steps[0]["stop"], "docker stop db");
        assert_eq!(add.steps[0]["delay_secs"], 3);
        assert_eq!(add.steps[1]["delay_secs"], 0);
        assert!(parse_add(&args(&["x"])).is_err(), "needs a command");
        assert!(parse_add(&args(&["-c", "a"])).is_err(), "needs a name");
        assert!(parse_add(&args(&["x", "-s", "a", "-c", "b"])).is_err());
    }

    #[test]
    fn the_deepest_containing_project_wins_and_same_name_replaces() {
        let root = std::env::temp_dir().join(format!("helm-core-cli-{}", std::process::id()));
        let inner = root.join("apps/web");
        std::fs::create_dir_all(&inner).unwrap();
        let projects = vec![
            json!({ "id": "a", "path": root }),
            json!({ "id": "b", "path": inner }),
        ];
        let found = project_for(&projects, &std::fs::canonicalize(inner.join(".")).unwrap());
        assert_eq!(found.unwrap()["id"], "b");
        assert!(project_for(&projects, Path::new("/nowhere")).is_none());
        let scripts = vec![json!({ "id": "s1", "name": "dev", "steps": [] })];
        let next = with_script(scripts, "dev", vec![json!({ "command": "x" })]);
        assert_eq!((next.len(), next[0]["id"].clone()), (1, json!("s1")));
        assert_eq!(next[0]["steps"][0]["command"], "x");
    }
}
