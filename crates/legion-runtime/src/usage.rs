//! Explicit, read-only provider probes. Never return raw errors over IPC.
use anyhow::{Context, Result, ensure};
use legion_protocol::usage::{Snapshot, Source, Window};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}
fn number(v: &Value) -> Result<Option<u64>> {
    if v.is_null() {
        Ok(None)
    } else {
        Ok(Some(v.as_u64().filter(|n| *n > 0).context("invalid time")?))
    }
}
fn window(
    group: &str,
    name: &str,
    minutes: Option<u64>,
    used: &Value,
    reset_at: Option<u64>,
    blocked: Option<bool>,
) -> Result<Window> {
    let used = used
        .as_f64()
        .filter(|v| (0.0..=100.0).contains(v))
        .context("invalid percentage")?;
    ensure!(
        (1..=64).contains(&group.len())
            && group
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "invalid group"
    );
    Ok(Window {
        group: group.into(),
        name: name.into(),
        minutes,
        used_percent: used,
        remaining_percent: ((100. - used) * 10000.).round() / 10000.,
        reset_at,
        blocked,
    })
}
fn codex(v: &Value) -> Result<Vec<Window>> {
    let mut windows = Vec::new();
    let mut add = |id: &str, b: &Value| -> Result<()> {
        for name in ["primary", "secondary"] {
            let w = &b[name];
            if !w.is_null() {
                windows.push(window(
                    id,
                    name,
                    number(&w["windowDurationMins"])?,
                    &w["usedPercent"],
                    number(&w["resetsAt"])?,
                    b["spendControlReached"].as_bool().filter(|x| *x),
                )?);
            }
        }
        Ok(())
    };
    if let Some(groups) = v["rateLimitsByLimitId"]
        .as_object()
        .filter(|m| !m.is_empty())
    {
        for (id, b) in groups {
            add(id, b)?;
        }
    } else {
        let b = &v["rateLimits"];
        add(b["limitId"].as_str().unwrap_or("codex"), b)?;
    }
    Ok(windows)
}
fn go(v: &Value) -> Result<Vec<Window>> {
    let clock = rusqlite::Connection::open_in_memory()?;
    let mut windows = Vec::new();
    for (name, minutes) in [
        ("rolling", Some(300)),
        ("weekly", Some(10080)),
        ("monthly", None),
    ] {
        let w = &v["usage"][name];
        let time = w["resetsAt"].as_str().context("missing reset")?;
        ensure!(time.ends_with('Z') && time.contains('T'), "expected UTC");
        let reset = clock.query_row("SELECT unixepoch(?)", [time], |r| r.get::<_, u64>(0))?;
        let blocked = match w["status"].as_str() {
            Some("ok") => false,
            Some("rate-limited") => true,
            _ => anyhow::bail!("unknown status"),
        };
        windows.push(window(
            "go",
            name,
            minutes,
            &w["percent"],
            Some(reset),
            Some(blocked),
        )?);
    }
    Ok(windows)
}
fn claude(v: &Value) -> Result<Vec<Window>> {
    let mut windows = Vec::new();
    for (name, minutes) in [
        ("five_hour", Some(300)),
        ("seven_day", Some(10080)),
        ("spend_limit", None),
    ] {
        let w = &v["rate_limits"][name];
        if !w.is_null() {
            windows.push(window(
                "claude",
                name,
                minutes,
                &w["used_percentage"],
                number(&w["resets_at"])?,
                None,
            )?);
        }
    }
    Ok(windows)
}
fn normalized(source: Source, v: &Value, observed_at: u64) -> Result<Snapshot> {
    let windows = match source {
        Source::Codex => codex(v)?,
        Source::Opencode => go(v)?,
        Source::Claude => claude(v)?,
    };
    ensure!((1..=24).contains(&windows.len()), "no usable windows");
    Ok(Snapshot {
        source,
        observed_at,
        windows,
        ordinary_usage_allowed: if source == Source::Codex {
            v["ordinaryUsageAllowed"].as_bool()
        } else {
            None
        },
    })
}

fn exchange(input: impl Read, mut output: impl Write) -> Result<Value> {
    let mut lines = BufReader::new(input.take(1_048_576)).lines();
    let mut read = |id: u64| -> Result<Value> {
        for line in lines.by_ref().take(64) {
            let mut v: Value = serde_json::from_str(&line?)?;
            if v["id"].as_u64() == Some(id) && v.get("method").is_none() {
                ensure!(v["result"].is_object(), "provider rejected request");
                return Ok(v["result"].take());
            }
        }
        anyhow::bail!("missing response")
    };
    writeln!(
        output,
        "{}",
        json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"legion","title":"Daedalus","version":env!("CARGO_PKG_VERSION")},"capabilities":null}})
    )?;
    output.flush()?;
    read(1)?;
    writeln!(output, "{}", json!({"method":"initialized"}))?;
    writeln!(
        output,
        "{}",
        json!({"id":2,"method":"account/rateLimits/read","params":{"excludeResetCreditDetails":true}})
    )?;
    output.flush()?;
    read(2)
}
fn read_codex() -> Result<Value> {
    let exe = crate::adapters::locate("codex")
        .context("missing codex")?
        .canonicalize()?;
    let tmp = legion::local::scratch()?;
    let mut command = Command::new(exe);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .current_dir(tmp.path())
        .args([
            "app-server",
            "--listen",
            "stdio://",
            "-c",
            "analytics.enabled=false",
        ])
        .env_remove("LEGION_GO_KEY_FILE")
        .env_remove("LEGION_CLAUDE_USAGE_FILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let input = child.stdout.take().unwrap();
    let output = child.stdin.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new().spawn(move || {
        let _ = tx.send(exchange(input, output));
    });
    let result = rx.recv_timeout(Duration::from_secs(15));
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal, kill_process_group};
        if let Ok(id) = i32::try_from(child.id())
            && let Some(group) = Pid::from_raw(id)
        {
            let _ = kill_process_group(group, Signal::KILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    started?;
    result?
}
fn private_input(variable: &str) -> Result<(Vec<u8>, u64)> {
    let path = std::path::PathBuf::from(std::env::var_os(variable).context("not configured")?);
    ensure!(
        path.is_absolute() && path.symlink_metadata()?.is_file(),
        "expected local file"
    );
    let file = legion::local::private(&path)?;
    let meta = file.metadata()?;
    ensure!(meta.len() <= 65536, "invalid file");
    let at = meta.modified()?.duration_since(UNIX_EPOCH)?.as_secs();
    let mut data = Vec::new();
    file.take(65537).read_to_end(&mut data)?;
    ensure!(data.len() <= 65536, "oversized data");
    Ok((data, at))
}
fn read_go() -> Result<Value> {
    let (data, _) = private_input("LEGION_GO_KEY_FILE")?;
    let key = std::str::from_utf8(&data)?.trim();
    ensure!(
        !key.is_empty() && key.len() <= 8192 && key.bytes().all(|c| c.is_ascii_graphic()),
        "invalid key"
    );
    let mut response = crate::api::agent(12)
        .get("https://opencode.ai/inference/go/v1/usage")
        .header("Authorization", format!("Bearer {key}"))
        .call()?;
    ensure!(response.status().as_u16() == 200, "usage unavailable");
    Ok(serde_json::from_slice(
        &response
            .body_mut()
            .with_config()
            .limit(65536)
            .read_to_vec()?,
    )?)
}
/// The provider ID is optional. Do not expose it through snapshots, IPC or logs.
#[cfg(unix)]
pub fn codex_account(salt: &[u8]) -> Result<(String, String)> {
    use sha2::{Digest, Sha256};
    let raw = read_codex()?;
    let id = raw["accountId"]
        .as_str()
        .filter(|v| !v.trim().is_empty() && v.len() <= 512 && v.trim() == *v)
        .context("unknown account")?;
    let key = Sha256::new()
        .chain_update(b"legion/account/codex/v1")
        .chain_update(salt)
        .chain_update(id.as_bytes())
        .finalize();
    let data = normalized(Source::Codex, &raw, now()?)?;
    Ok((format!("{key:x}"), serde_json::to_string(&data)?))
}
pub fn read(source: Source) -> Result<Snapshot> {
    match source {
        Source::Codex => normalized(source, &read_codex()?, now()?),
        Source::Opencode => normalized(source, &read_go()?, now()?),
        Source::Claude => {
            let (data, at) = private_input("LEGION_CLAUDE_USAGE_FILE")?;
            ensure!(at <= now()?, "future timestamp");
            normalized(source, &serde_json::from_slice(&data)?, at)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codex_uses_only_read_rpc_and_deduplicates_views() {
        let data = json!({"accountId":"private","ordinaryUsageAllowed":false,"rateLimits":{"primary":{"usedPercent":11}},"rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":24,"windowDurationMins":300,"resetsAt":55000},"secondary":{"usedPercent":77}},"extra":{"primary":{"usedPercent":33}}}});
        let wire = format!(
            "{}\n{}\n{}\n",
            json!({"id":1,"result":{}}),
            json!({"method":"notice"}),
            json!({"id":2,"result":data})
        );
        let mut out = Vec::new();
        let data = exchange(wire.as_bytes(), &mut out).unwrap();
        let calls: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[2]["method"], "account/rateLimits/read");
        let s = normalized(Source::Codex, &data, 1).unwrap();
        assert_eq!(s.windows.len(), 3);
        assert_eq!(s.ordinary_usage_allowed, Some(false));
        assert_eq!(s.windows[0].remaining_percent, 76.);
        assert!(!serde_json::to_string(&s).unwrap().contains("private"));
    }
    #[test]
    fn go_windows_keep_calendar_month_and_server_blocks() {
        let meter = json!({"status":"ok","percent":12,"resetsAt":"2026-01-01T00:00:00.000Z"});
        let mut data = json!({"usage":{"rolling":meter,"weekly":meter,"monthly":meter}});
        data["usage"]["weekly"]["status"] = json!("rate-limited");
        let s = normalized(Source::Opencode, &data, 1).unwrap();
        assert_eq!(s.windows[0].reset_at, Some(1767225600));
        assert_eq!(s.windows[1].blocked, Some(true));
        assert_eq!(s.windows[2].minutes, None);
        data["usage"]["rolling"]["percent"] = json!(101);
        assert!(normalized(Source::Opencode, &data, 1).is_err());
    }
    #[test]
    fn reject_empty_and_context_usage() {
        for src in [Source::Opencode, Source::Codex, Source::Claude] {
            assert!(normalized(src, &json!({"context_window":{"used_percentage":37}}), 1).is_err());
        }
        let s = normalized(
            Source::Claude,
            &json!({"rate_limits":{"seven_day":{"used_percentage":41.2,"resets_at":600}}}),
            1,
        )
        .unwrap();
        assert_eq!(s.windows[0].remaining_percent, 58.8);
    }
}
