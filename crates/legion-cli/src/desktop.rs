use anyhow::{Result, bail, ensure};
use legion_client::unix::Live;
use legion_protocol::{Command, Reply, capabilities::DesktopCapability as Cap, desktop::*};
use serde_json::json;
use std::{os::unix::fs::MetadataExt, path::Path};

#[derive(clap::ValueEnum, Clone, Copy)]
pub enum Demo {
    Clock,
    BrokenClock,
    Temporary24h,
    LostFocus,
    Credentials,
    Unreadable,
}
impl From<Demo> for Scenario {
    fn from(value: Demo) -> Self {
        match value {
            Demo::Clock => Self::Clock,
            Demo::BrokenClock => Self::BrokenClock,
            Demo::Temporary24h => Self::Temporary24h,
            Demo::LostFocus => Self::LostFocus,
            Demo::Credentials => Self::Credentials,
            Demo::Unreadable => Self::Unreadable,
        }
    }
}
#[derive(clap::Subcommand)]
pub enum Cmd {
    /// Abre un documento en su aplicación predeterminada
    Open {
        path: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Muestra un elemento en el gestor de archivos
    Reveal {
        path: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Simula Reloj en memoria. Sin --allow se deniega la sesión
    Simulate {
        #[arg(value_enum)]
        scenario: Demo,
        #[arg(long)]
        allow: bool,
        #[arg(long, default_value_t = 20)]
        limit: u8,
        #[arg(long, default_value_t = 120)]
        seconds: u16,
    },
}
impl Cmd {
    pub fn capability(&self) -> Cap {
        match self {
            Self::Open { .. } => Cap::OpenExternal,
            Self::Reveal { .. } => Cap::Reveal,
            Self::Simulate { .. } => Cap::ComputerUse,
        }
    }
}

#[cfg(target_os = "macos")]
fn local_command(cap: Cap, path: &Path) -> Result<std::process::Command> {
    ensure!(path.is_absolute(), "Se requiere una ruta local absoluta");
    let mut open = std::process::Command::new("/usr/bin/open");
    match cap {
        Cap::Reveal => {
            open.arg("-R");
        }
        Cap::OpenExternal => {}
        Cap::ComputerUse => bail!("El simulador no tiene acceso al escritorio"),
    }
    open.arg(path);
    Ok(open)
}

fn dispatch(cap: Cap, path: &Path) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        ensure!(
            local_command(cap, path)?.status()?.success(),
            "macOS no pudo completar la acción. Comprueba la aplicación asociada."
        );
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (cap, path);
        bail!("Adaptador local no disponible en este sistema")
    }
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn desktop_uses_literal_arguments_and_never_dispatches_simulation() {
    let path = Path::new("/project/-R una prueba 🐐.md");
    let open = local_command(Cap::OpenExternal, path).unwrap();
    assert_eq!(open.get_program(), "/usr/bin/open");
    assert_eq!(open.get_args().collect::<Vec<_>>(), [path.as_os_str()]);
    let reveal = local_command(Cap::Reveal, path).unwrap();
    assert_eq!(
        reveal.get_args().collect::<Vec<_>>(),
        [std::ffi::OsStr::new("-R"), path.as_os_str()]
    );
    assert!(local_command(Cap::ComputerUse, path).is_err());
}

pub fn run(mut client: Live, root: &Path, cmd: Cmd) -> Result<()> {
    use DesktopOp::*;
    let project = client.project();
    let mut call = |operation| client.call(Command::Desktop { project, operation });
    let cap = cmd.capability();
    match cmd {
        Cmd::Open { path, dry_run } | Cmd::Reveal { path, dry_run } => {
            let base = root.canonicalize()?;
            let reply = call(if cap == Cap::Reveal {
                Reveal { path: path.clone() }
            } else {
                OpenExternal { path: path.clone() }
            })?;
            let Reply::DesktopTarget {
                project: p,
                capability,
                path: relative,
                device,
                inode,
            } = reply
            else {
                bail!("Respuesta de escritorio incompatible")
            };
            ensure!(
                project == p && capability == cap && path == relative,
                "Destino distinto al solicitado"
            );
            let absolute = base.join(&relative);
            let meta = absolute.symlink_metadata()?;
            ensure!(
                absolute.starts_with(&base)
                    && absolute.canonicalize()? == absolute
                    && !meta.is_symlink()
                    && meta.dev() == device
                    && meta.ino() == inode,
                "La ruta cambió antes de abrirla"
            );
            if !dry_run {
                dispatch(cap, &absolute)?;
            }
            crate::show(
                &json!({"project":project,"capability":cap,"path":relative,"dry_run":dry_run}),
            )
        }
        Cmd::Simulate {
            scenario,
            allow,
            limit,
            seconds,
        } => {
            let mut step = |op| match call(op)? {
                Reply::SimulatedDesktop { project: p, report } if p == project => Ok(report),
                _ => bail!("Respuesta simulada incompatible"),
            };
            let scenario = scenario.into();
            let pending = step(Request {
                scenario,
                limit,
                seconds,
            })?;
            ensure!(
                pending.scenario == scenario && pending.state == State::Pending,
                "Escenario no solicitado"
            );
            let id = pending.id;
            let mut report = step(Control {
                id,
                command: if allow {
                    legion_protocol::desktop::Control::Allow
                } else {
                    legion_protocol::desktop::Control::Deny
                },
            })?;
            for _ in 0..=limit {
                ensure!(
                    report.id == id && report.scenario == scenario,
                    "Sesión distinta a la solicitada"
                );
                if report.state != State::Active {
                    return crate::show(
                        &json!({"project":project,"simulated":true,"report":report}),
                    );
                }
                ensure!(allow, "Sesión denegada");
                report = step(Control {
                    id,
                    command: legion_protocol::desktop::Control::Next,
                })?;
            }
            bail!("Límite del simulador excedido")
        }
    }
}
