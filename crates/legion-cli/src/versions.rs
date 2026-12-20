//! Passive inventory by default. Executing a provider even with --version is opt-in.
use legion::Agent;
use legion_protocol::providers::{BUILTIN, Role};
use serde::Serialize;
use std::{
    io::{Read, Seek},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Serialize)]
pub struct Installation {
    id: &'static str,
    path: Option<PathBuf>,
    pub(crate) version: Option<String>,
    roles: Vec<Role>,
}

fn parse(line: &str) -> Option<&str> {
    let s = line.lines().next()?.trim();
    let raw = s.split_ascii_whitespace().next()?;
    let token = if matches!(
        raw,
        "codex-cli" | "opencode" | "dsh" | "agy" | "claude" | "Antigravity"
    ) {
        s.split_ascii_whitespace().nth(1)?
    } else {
        raw
    };
    let v = token.strip_prefix('v').unwrap_or(token);
    let base = v.split(['-', '+']).next()?;
    (v.len() <= 64
        && v.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-+".contains(&c))
        && base.split('.').count() == 3
        && base.split('.').all(|n| n.parse::<u32>().is_ok()))
    .then_some(v)
}

fn read_version(path: &Path) -> Option<String> {
    let dir = tempfile::tempdir().ok()?;
    let mut output = tempfile::tempfile().ok()?;
    let mut child = Command::new(path)
        .arg("--version")
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(output.try_clone().ok()?)
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None)
                if start.elapsed() < Duration::from_secs(5)
                    && output.metadata().is_ok_and(|m| m.len() <= 4096) =>
            {
                std::thread::sleep(Duration::from_millis(30))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    output.rewind().ok()?;
    let mut text = String::new();
    output.take(4097).read_to_string(&mut text).ok()?;
    if text.len() > 4096 {
        return None;
    }
    parse(&text).map(str::to_owned)
}

pub fn inspect(agent: Agent, probe: bool) -> Installation {
    let id = agent.adapter_id();
    let path = legion_host::adapters::locate(agent.executable());
    let version = if probe {
        path.as_deref().and_then(read_version)
    } else {
        None
    };
    let roles = [
        Role::Direct,
        Role::Chat,
        Role::CycleCoordinator,
        Role::Executor,
        Role::Reviewer,
        Role::ToolCoordinator,
    ]
    .into_iter()
    .filter(|&role| BUILTIN.require(id, role).is_ok())
    .collect();
    Installation {
        id,
        path,
        version,
        roles,
    }
}

pub fn inventory(probe: bool) -> Vec<Installation> {
    [
        Agent::OpenCode,
        Agent::Codex,
        Agent::Claude,
        Agent::DeepSeek,
        Agent::Antigravity,
    ]
    .into_iter()
    .map(|a| inspect(a, probe))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_version_is_exposed() {
        assert_eq!(parse("opencode v2.5.1"), Some("2.5.1"));
        assert_eq!(
            parse("codex-cli 0.179.0-alpha.5.1"),
            Some("0.179.0-alpha.5.1")
        );
        assert_eq!(parse("2.1.353 (Claude Code)\nprivate"), Some("2.1.353"));
        for bad in [
            "warning 1.2.3",
            "1.2",
            "x.y.z",
            "token=123",
            "1.2.3/path",
            "\u{1b}[0m2.3.4",
        ] {
            assert_eq!(parse(bad), None);
        }
    }
}
