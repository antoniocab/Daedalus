use anyhow::{Context, Result, ensure};
use legion::Mode;
use legion_runtime::native::configure_claude;
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

use legion_runtime::adapters::{executable, locate};
pub fn doctor() {
    println!(
        "Legion {} · {} / {}",
        env!("CARGO_PKG_VERSION"),
        env::consts::OS,
        env::consts::ARCH
    );
    for name in [
        "git", "node", "cargo", "rustc", "codex", "claude", "agy", "dsh", "opencode", "ollama",
    ] {
        let found =
            locate(name).map_or_else(|| "sin localizar".into(), |p| p.display().to_string());
        println!("{name:10} {found}");
    }
}

/// Preserve the terminal and the agent's own authentication and permission prompts.
pub fn launch(
    root: &Path,
    mode: &Mode,
    explicit: Option<PathBuf>,
    check: bool,
    task: Option<&str>,
    selected: Option<legion::effort::Levels>,
) -> Result<()> {
    mode.validate()?;
    let agent = mode.direct_agent()?;
    let name = agent.executable();
    let adapter = agent.adapter_id();
    legion_protocol::providers::BUILTIN
        .require(adapter, legion_protocol::providers::Role::Direct)?;
    let path = explicit.or_else(|| locate(name)).with_context(|| {
        format!("No se encontró {name}. Instala la CLI o indica chat --bin /ruta/absoluta")
    })?;
    ensure!(
        executable(&path),
        "Usa una ruta absoluta a un ejecutable de confianza"
    );
    let mut command = Command::new(&path);
    if agent == legion::Agent::DeepSeek && !check {
        use std::{io::Write, process::Stdio};
        let text = task.context("Usa chat --task con DeepSeek Harness")?;
        let mut child = command
            .current_dir(root)
            .args(["--profile", "headless", "--approval-policy", "never", "-"])
            .stdin(Stdio::piped())
            .spawn()?;
        let sent = child
            .stdin
            .take()
            .context("stdin de dsh")?
            .write_all(text.as_bytes());
        let status = child.wait()?;
        sent?;
        ensure!(status.success(), "dsh terminó con {status}");
        return Ok(());
    }
    if let Mode::Direct {
        native: Some(roles),
        ..
    } = mode
    {
        let mut roles = roles.clone();
        if let Some(levels) = selected {
            roles.effort = levels.effort;
            roles.executor_effort = levels.executor_effort;
        }
        configure_claude(&mut command, &roles, false);
    } else if let Some(level) = selected.and_then(|v| v.effort) {
        command
            .env_remove("CLAUDE_CODE_EFFORT_LEVEL")
            .arg("--effort")
            .arg(level.name());
    }
    if let Some(task) = task {
        command.arg("--").arg(task);
    }
    if check {
        command.arg("--version");
    }
    let status = command
        .current_dir(root)
        .status()
        .with_context(|| format!("No se pudo abrir {}", path.display()))?;
    ensure!(status.success(), "{name} terminó con {status}");
    Ok(())
}
