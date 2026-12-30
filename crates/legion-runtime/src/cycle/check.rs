use super::files::{self, Sources};
use super::{discovery::Plan, evidence::Check};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::Command,
};

fn excerpt(out: &str) -> String {
    out.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .take(3500)
        .collect()
}

/// Only paths relative to the snapshot survive the preflight lab.
#[derive(Default)]
pub(super) struct Editions(BTreeMap<PathBuf, String>);

impl Editions {
    fn extend(&mut self, root: &Path, metadata: &str) -> Result<()> {
        #[derive(serde::Deserialize)]
        struct Metadata {
            packages: Vec<Package>,
        }
        #[derive(serde::Deserialize)]
        struct Package {
            manifest_path: PathBuf,
            edition: String,
        }
        for pkg in serde_json::from_str::<Metadata>(metadata)?.packages {
            let path = pkg
                .manifest_path
                .strip_prefix(root)
                .context("Paquete fuera del laboratorio")?;
            let dir = path.parent().context("Ruta de paquete inválida")?;
            self.0.insert(dir.to_owned(), pkg.edition);
        }
        Ok(())
    }

    pub(super) fn for_file(&self, path: &str) -> Result<&str> {
        Path::new(path)
            .ancestors()
            .skip(1)
            .find_map(|dir| self.0.get(dir).map(String::as_str))
            .with_context(|| format!("Sin edición de Cargo para {path}"))
    }
}

pub struct Lab {
    _tmp: tempfile::TempDir,
    src: PathBuf,
    cache: PathBuf,
    registry: PathBuf,
    rustup: PathBuf,
}

impl Lab {
    pub fn new(base: &Sources) -> Result<Self> {
        files::supported()?;
        let tmp = legion::local::scratch()?;
        let root = tmp.path().canonicalize()?;
        let src = root.join("src");
        let cache = root.join("cache");
        fs::create_dir(&cache)?;
        files::materialize(&src, base)?;
        let home = PathBuf::from(env::var_os("HOME").context("Falta HOME")?);
        let cargo = env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".cargo"));
        let registry = cargo
            .join("registry")
            .canonicalize()
            .unwrap_or_else(|_| cache.join("registry"));
        let rustup = env::var_os("RUSTUP_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".rustup"));
        let rustup = rustup.canonicalize().unwrap_or_else(|_| cache.clone());
        fs::create_dir(cache.join("cargo"))?;
        #[cfg(unix)]
        if registry.is_dir() {
            std::os::unix::fs::symlink(&registry, cache.join("cargo/registry"))?;
        }
        Ok(Self {
            _tmp: tmp,
            src,
            cache,
            registry,
            rustup,
        })
    }

    fn exec(&self, dir: &str, tool: &str, args: &[&str], input: &str) -> Result<String> {
        let mut cmd = Command::new("/usr/bin/timeout");
        cmd.env_clear()
            .current_dir(self.src.join(dir))
            .env("HOME", &self.cache)
            .env("TMPDIR", &self.cache)
            .env("CARGO_TARGET_DIR", self.cache.join("target"))
            .env("CARGO_HOME", self.cache.join("cargo"))
            .env("RUSTUP_HOME", &self.rustup)
            .env("PATH", PATH)
            .env("PYTHONPYCACHEPREFIX", self.cache.join("pycache"))
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("GOPROXY", "off")
            .env("GOTOOLCHAIN", "local")
            .env("NO_COLOR", "1")
            .env("npm_config_offline", "true")
            .env("CARGO_NET_OFFLINE", "true")
            .args(["-k", "5", "150", "/usr/bin/sandbox-exec"]);
        let sdk = "/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk";
        if Path::new(sdk).exists() {
            cmd.env("SDKROOT", sdk);
        }
        for (key, value) in [
            ("SOURCE", &self.src),
            ("CACHE", &self.cache),
            ("REGISTRY", &self.registry),
            ("RUSTUP", &self.rustup),
        ] {
            cmd.arg("-D").arg(format!("{key}={}", value.display()));
        }
        cmd.args(["-p", include_str!("check.sb"), tool]).args(args);
        let mut stdin = tempfile::tempfile()?;
        stdin.write_all(input.as_bytes())?;
        stdin.rewind()?;
        let mut stdout = tempfile::tempfile()?;
        let mut stderr = tempfile::tempfile()?;
        let status = cmd
            .stdin(stdin)
            .stdout(stdout.try_clone()?)
            .stderr(stderr.try_clone()?)
            .status()?;
        let read = |file: &mut fs::File| -> Result<String> {
            file.rewind()?;
            let mut buf = Vec::new();
            file.take(512 * 1024).read_to_end(&mut buf)?;
            Ok(String::from_utf8_lossy(&buf).into_owned())
        };
        let raw = read(&mut stdout)?;
        let source = self.src.to_string_lossy();
        let err = read(&mut stderr)?.replace(source.as_ref(), ".");
        if !status.success() {
            let out = raw.replace(source.as_ref(), ".");
            let detail = excerpt(&format!("{err}\n{out}"));
            bail!("{tool} {} ({status}) · {detail}", args.join(" "))
        }
        ensure!(stdout.metadata()?.len() <= 512 * 1024, "Salida excesiva");
        ensure!(
            stderr.metadata()?.len() <= 512 * 1024,
            "Salida de error excesiva"
        );
        if tool == "rustfmt" || (tool == "cargo" && args.first() == Some(&"metadata")) {
            Ok(raw)
        } else {
            let out = raw.replace(source.as_ref(), ".");
            Ok(format!("{out}\n{err}"))
        }
    }

    pub(super) fn preflight(&self, plan: &Plan) -> Result<Editions> {
        let mut editions = Editions::default();
        for c in plan {
            if c.kind == "rust" && c.commands.iter().any(|a| a[0] == "cargo") {
                let metadata = self
                    .exec(
                        &c.dir,
                        "cargo",
                        &[
                            "metadata",
                            "--format-version",
                            "1",
                            "--offline",
                            "--locked",
                            "--no-deps",
                        ],
                        "",
                    )
                    .context("No se pudo iniciar Cargo aislado")?;
                editions
                    .extend(&self.src, &metadata)
                    .with_context(|| format!("Metadatos de Cargo inválidos en {}", c.id))?;
            }
        }
        Ok(editions)
    }

    pub(super) fn format(
        &self,
        files: &mut Sources,
        original: &Sources,
        editions: &Editions,
    ) -> Result<()> {
        for (path, text) in files {
            if original[path] != *text {
                if path.ends_with(".rs") {
                    *text = self.exec(
                        ".",
                        "rustfmt",
                        &[
                            "--edition",
                            editions.for_file(path)?,
                            "--emit",
                            "stdout",
                            "--config",
                            "skip_children=true",
                        ],
                        text,
                    )?;
                }
                fs::write(self.src.join(path), text.as_bytes())?;
            }
        }
        Ok(())
    }
    pub fn verify(&self, plan: &Plan) -> Result<String> {
        let mut evidence = vec![];
        for c in plan {
            let mut passed = 0usize;
            let mut details = Vec::new();
            for (idx, cmd) in c.commands.iter().enumerate() {
                let step = idx + 1;
                let check = *c
                    .checks
                    .get(idx)
                    .context("Falta la clasificación del comando")?;
                let args: Vec<_> = cmd[1..].iter().map(String::as_str).collect();
                let out = self
                    .exec(&c.dir, &cmd[0], &args, "")
                    .with_context(|| format!("Componente {} · comando #{step}", c.id))?;
                if let Some(n) = check.count(&out) {
                    ensure!(
                        n > 0,
                        "{} · comando #{step} · Sin pruebas superadas o resumen no reconocido",
                        c.id
                    );
                    passed = passed
                        .checked_add(n)
                        .context("Recuento de pruebas inválido")?;
                    details.push(format!("#{step} {}={n}", cmd[0]));
                } else if check == Check::Unknown {
                    details.push(format!("#{step} {} · alcance desconocido", cmd[0]));
                } else {
                    details.push(format!("#{step} {} · auxiliar", cmd[0]));
                }
            }
            ensure!(passed > 0, "{} · Sin pruebas verificables", c.id);
            let tests = if passed == 1 {
                "prueba superada"
            } else {
                "pruebas superadas"
            };
            let actions = if c.commands.len() == 1 {
                "comando correcto"
            } else {
                "comandos correctos"
            };
            evidence.push(format!(
                "{} · {passed} {tests} · {} {actions} · {}",
                c.id,
                c.commands.len(),
                details.join(", ")
            ));
        }
        Ok(evidence.join("\n"))
    }
}

pub(super) fn available(tool: &str) -> bool {
    PATH.split(':').any(|p| {
        let file = Path::new(p).join(tool);
        if !file.is_file() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.metadata()
                .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
        }
        #[cfg(not(unix))]
        {
            true
        }
    })
}
const PATH: &str = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin";
#[test]
#[cfg(target_os = "macos")]
#[ignore = "ejecuta Cargo en una copia de Daedalus dentro del sandbox de macOS"]
fn rust_workspace_with_cached_dependencies() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let files = files::snapshot(root).unwrap();
    let lab = Lab::new(&files).unwrap();
    let plan = super::discovery::plan(
        &files,
        &["crates/legion/src/lib.rs".into()],
        &Default::default(),
        None,
    )
    .unwrap();
    lab.preflight(&plan).unwrap();
    assert!(lab.verify(&plan).unwrap().contains("superadas"));
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "Cargo and rustfmt in disposable macOS labs"]
fn rustfmt_uses_the_package_edition_across_labs() -> Result<()> {
    let base = Sources::from([
        (
            "Cargo.toml".into(),
            r#"[workspace]
members = ["old","new"]
resolver = "2"
[workspace.package]
edition = "2021"
"#
            .into(),
        ),
        (
            "Cargo.lock".into(),
            r#"version = 4
[[package]]
name = "old"
version = "0.1.0"
[[package]]
name = "new"
version = "0.1.0"
"#
            .into(),
        ),
        (
            "old/Cargo.toml".into(),
            r#"[package]
name = "old"
version = "0.1.0"
edition.workspace = true
"#
            .into(),
        ),
        (
            "new/Cargo.toml".into(),
            r#"[package]
name = "new"
version = "0.1.0"
edition = "2024"
"#
            .into(),
        ),
        ("old/src/lib.rs".into(), String::new()),
        ("new/src/lib.rs".into(), String::new()),
    ]);
    let plan = super::discovery::plan(&base, &[], &Default::default(), None)?;
    let editions = Lab::new(&base)?.preflight(&plan)?;
    assert_eq!(editions.for_file("old/src/lib.rs")?, "2021");
    assert_eq!(editions.for_file("new/src/lib.rs")?, "2024");
    assert!(editions.for_file("other/src/lib.rs").is_err());
    let lab = Lab::new(&base)?;
    let mut edits = Sources::from([
        (
            "old/src/lib.rs".into(),
            "pub fn gen()->u32{1} #[test] fn check(){assert_eq!(gen(),1);}".into(),
        ),
        (
            "new/src/lib.rs".into(),
            "pub fn value()->u32{2} #[test] fn check(){assert_eq!(value(),2);}".into(),
        ),
    ]);
    lab.format(&mut edits, &base, &editions)?;
    assert!(edits["old/src/lib.rs"].contains("fn gen() -> u32"));
    assert!(lab.verify(&plan)?.contains("2 pruebas superadas"));
    Ok(())
}
