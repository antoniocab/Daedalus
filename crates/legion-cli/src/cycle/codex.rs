use crate::adapters::invoke;
use anyhow::{Context, Result, ensure};
use legion::NativeRoles;
use std::process::Command;

/// Codex receives the selected text on stdin. Only Legion handles the checkout.
pub(super) fn execute(roles: &NativeRoles, prompt: &str) -> Result<String> {
    roles.validate_models()?;
    let output = tempfile::tempdir()?;
    let answer = output.path().join("answer.json");
    let mut cmd = Command::new(legion_host::adapters::resolve(
        "codex",
        legion_protocol::providers::Role::Executor,
        Some(&roles.model),
    )?);
    cmd.args([
        "exec",
        "--ephemeral",
        "--ignore-user-config",
        "--skip-git-repo-check",
        "--sandbox",
        "read-only",
        "--model",
        &roles.model,
        "-c",
        "features.shell_tool=false",
        "-c",
        "features.multi_agent=false",
        "-c",
        "web_search=\"disabled\"",
        "--output-last-message",
    ])
    .arg(&answer);
    if let Some(level) = roles.effort {
        cmd.arg("-c")
            .arg(format!("model_reasoning_effort=\"{}\"", level.name()));
    }
    cmd.arg("-");
    invoke(cmd, prompt, false).context("Codex CLI")?;
    ensure!(
        answer.metadata()?.len() <= 100_000,
        "Respuesta excesiva de Codex"
    );
    let reply = std::fs::read_to_string(answer)?;
    ensure!(!reply.trim().is_empty(), "Codex no devolvió un parche");
    Ok(reply)
}
