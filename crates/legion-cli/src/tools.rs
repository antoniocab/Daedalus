use anyhow::{Context, Result, ensure};
use legion::{Mode, Role};
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

fn executable(path: &Path) -> bool {
    if !path.is_absolute() || !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub(crate) fn locate(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    let path = env::var_os("PATH").unwrap_or_default();
    if let Some(p) = env::split_paths(&path)
        .map(|p| p.join(&file))
        .find(|p| executable(p))
    {
        return Some(p);
    }
    #[cfg(target_os = "macos")]
    {
        let p = PathBuf::from(match name {
            "claude" => return claude_extension(),
            "opencode" => "/Applications/OpenCode.app/Contents/Resources/opencode-cli",
            "codex" => {
                "/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex"
            }
            _ => return None,
        });
        if executable(&p) {
            return Some(p);
        }
    }
    None
}

pub fn doctor() {
    println!(
        "Legion {} · {} / {}",
        env!("CARGO_PKG_VERSION"),
        env::consts::OS,
        env::consts::ARCH
    );
    for name in [
        "git", "node", "cargo", "rustc", "codex", "claude", "agy", "opencode", "ollama",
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
    let adapter = if agent == legion::Agent::Antigravity {
        "antigravity"
    } else {
        name
    };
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

#[cfg(target_os = "macos")]
fn claude_extension() -> Option<PathBuf> {
    let dir = PathBuf::from(env::var_os("HOME")?).join(".vscode/extensions");
    let arch = match env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        _ => return None,
    };
    let suffix = format!("-darwin-{arch}");
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let version = name
                .strip_prefix("anthropic.claude-code-")?
                .strip_suffix(&suffix)?;
            let version: [u32; 3] = version
                .split('.')
                .map(str::parse)
                .collect::<Result<Vec<_>, _>>()
                .ok()?
                .try_into()
                .ok()?;
            let path = entry.path().join("resources/native-binary/claude");
            executable(&path).then_some((version, path))
        })
        .max_by_key(|(v, _)| *v)
        .map(|(_, path)| path)
}

pub fn configure_claude(command: &mut Command, roles: &legion::NativeRoles, test: bool) {
    command.arg("--model").arg(&roles.model);
    if roles.effort.is_some() || roles.executor_effort.is_some() {
        command.env_remove("CLAUDE_CODE_EFFORT_LEVEL");
    }
    if let Some(level) = roles.effort {
        command.arg("--effort").arg(level.name());
    }
    if let Some(executor) = &roles.executor {
        let mut agents = serde_json::json!({"legion-executor":{
            "description":"Realiza las tareas de implementación y pruebas delegadas por el modelo principal.",
            "prompt":"Ejecuta solo la tarea asignada. Respeta los permisos y el alcance del proyecto. Informa de cambios, pruebas y límites.",
            "model":executor
        }});
        if let Some(level) = roles.executor_effort {
            agents["legion-executor"]["effort"] = level.name().into();
        }
        if test {
            agents["legion-executor"]["tools"] = serde_json::json!([]);
        }
        let instruction = match roles.role {
            Role::CoordinateOnly => {
                "Para encargos de implementación, planifica, delega los cambios y las pruebas al subagente legion-executor y revisa el resultado. No implementes por tu cuenta. Si no está disponible, avisa al usuario. Responde directamente a preguntas normales."
            }
            Role::Participate => {
                "Para encargos de implementación, reparte el trabajo con el subagente legion-executor. Puedes implementar también. Evita cambios concurrentes en los mismos archivos. Responde directamente a preguntas normales."
            }
        };
        command
            .arg("--agents")
            .arg(agents.to_string())
            .arg("--append-system-prompt")
            .arg(instruction);
    } else if !test {
        command.args(["--disallowedTools", "Agent"]);
    }
}
