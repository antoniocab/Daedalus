//! Runtime bindings are local. Never accept executable paths from a protocol client.
use legion_protocol::{
    ErrorCode as E,
    providers::{Availability, BUILTIN, ModelStatus, Probe, Role, Runtime, validate_model},
};
use std::{
    env,
    path::{Path, PathBuf},
};

pub fn validate_binding(
    id: &str,
    role: Role,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<(), E> {
    let profile = BUILTIN.require(id, role)?;
    if role == Role::Chat {
        profile.check_chat(effort)?;
    } else if effort.is_some() {
        return Err(E::InvalidRequest);
    }
    if let Some(model) = model {
        validate_model(id, role, model)?;
    }
    Ok(())
}

fn binding(
    id: &str,
    role: Role,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<Option<PathBuf>, E> {
    validate_binding(id, role, model, effort)?;
    match id {
        "cabra" | "api" => Ok(None),
        "antigravity" => Ok(locate("agy")),
        "deepseek" => Ok(locate("dsh")),
        "claude" | "codex" | "opencode" => Ok(locate(id)),
        _ => Err(E::UnsupportedRole),
    }
}

pub fn inspect(q: &Probe) -> Result<Availability, E> {
    let path = binding(&q.adapter, q.role, q.model.as_deref(), q.effort.as_deref())?;
    Ok(Availability {
        runtime: if q.adapter == "cabra" {
            Runtime::Builtin
        } else if q.adapter == "api" && crate::api::configured() {
            Runtime::Configured
        } else if path.is_some() {
            Runtime::Located
        } else {
            Runtime::Missing
        },
        model: if q.model.is_some() {
            ModelStatus::Unverified
        } else {
            ModelStatus::NotRequested
        },
    })
}
pub fn resolve(id: &str, role: Role, model: Option<&str>) -> Result<PathBuf, E> {
    binding(id, role, model, None)?.ok_or(E::ProviderUnavailable)
}
pub(crate) fn check(id: &str, role: Role, model: &str) -> Result<(), E> {
    if id == "api" {
        binding(id, role, Some(model), None)?;
        if !crate::api::configured() {
            return Err(E::ProviderUnavailable);
        }
    } else {
        resolve(id, role, Some(model))?;
    }
    Ok(())
}
pub fn check_chat(t: &legion_protocol::chat::Target) -> Result<(), E> {
    t.label()?;
    check(t.provider.adapter_id(), Role::Chat, &t.model)
}
pub fn chat(t: &legion_protocol::chat::Target) -> Result<PathBuf, E> {
    binding(
        t.provider.adapter_id(),
        Role::Chat,
        Some(&t.model),
        t.effort.as_deref(),
    )?
    .ok_or(E::ProviderUnavailable)
}
/// Check both ends before spending a coordinator turn.
pub fn cycle(
    mode: &legion::Mode,
    coordinator: Option<&str>,
    worker: Option<&str>,
    model: Option<&str>,
) -> Result<String, E> {
    let selected = crate::check_cycle_roles(mode, coordinator.is_some(), worker)?;
    match (mode, coordinator, model) {
        (
            legion::Mode::Direct {
                native: Some(roles),
                ..
            },
            None,
            None,
        ) => {
            resolve("claude", Role::CycleCoordinator, Some(&roles.model))?;
            resolve(
                "claude",
                Role::Executor,
                Some(roles.executor.as_ref().unwrap_or(&roles.model)),
            )?;
        }
        (legion::Mode::Team { team }, Some(brain), Some(executor)) => {
            check(
                &team.coordinator.trim().to_ascii_lowercase(),
                Role::CycleCoordinator,
                brain,
            )?;
            check(&selected, Role::Executor, executor)?;
        }
        _ => return Err(E::InvalidRequest),
    }
    Ok(selected)
}
pub fn executable(path: &Path) -> bool {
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

pub fn locate(name: &str) -> Option<PathBuf> {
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
