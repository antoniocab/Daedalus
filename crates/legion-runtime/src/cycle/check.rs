use super::discovery::Plan;
use super::files::{self, Sources};
use anyhow::{Context, Result, bail, ensure};
use std::{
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
            Ok(String::from_utf8_lossy(&buf).replace(&self.src.to_string_lossy()[..], "."))
        };
        let out = read(&mut stdout)?;
        let err = read(&mut stderr)?;
        if !status.success() {
            let detail = excerpt(&format!("{err}\n{out}"));
            bail!("{tool} {} ({status}) · {detail}", args.join(" "))
        }
        ensure!(stdout.metadata()?.len() <= 512 * 1024, "Salida excesiva");
        ensure!(
            stderr.metadata()?.len() <= 512 * 1024,
            "Salida de error excesiva"
        );
        if tool == "rustfmt" {
            Ok(out)
        } else {
            Ok(format!("{out}\n{err}"))
        }
    }

    pub fn preflight(&self, plan: &Plan) -> Result<()> {
        for c in plan {
            if c.kind == "rust" && c.commands.iter().any(|a| a[0] == "cargo") {
                self.exec(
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
            }
        }
        Ok(())
    }

    pub fn format(&self, files: &mut Sources, original: &Sources) -> Result<()> {
        for (path, text) in files {
            if original[path] != *text {
                if path.ends_with(".rs") {
                    *text = self.exec(
                        ".",
                        "rustfmt",
                        &[
                            "--edition",
                            "2024",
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
            for cmd in &c.commands {
                let args: Vec<_> = cmd[1..].iter().map(String::as_str).collect();
                let out = self
                    .exec(&c.dir, &cmd[0], &args, "")
                    .with_context(|| format!("Componente {}", c.id))?;
                if let Some(n) = count(&cmd[0], &args, &out) {
                    ensure!(
                        n > 0,
                        "{} · Sin pruebas superadas o resumen no reconocido",
                        c.id
                    );
                    passed = passed
                        .checked_add(n)
                        .context("Recuento de pruebas inválido")?;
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
                "{} · {passed} {tests} · {} {actions}",
                c.id,
                c.commands.len()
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
fn count(tool: &str, args: &[&str], out: &str) -> Option<usize> {
    let number = |s: &str| s.split_whitespace().next()?.parse::<usize>().ok();
    let test = args.contains(&"test");
    Some(match tool {
        "cargo" if test => out
            .lines()
            .filter_map(|s| number(s.strip_prefix("test result: ok. ")?))
            .sum(),
        "python3" if args.contains(&"unittest") => {
            let ran = out
                .lines()
                .find_map(|s| number(s.strip_prefix("Ran ")?))
                .unwrap_or(0);
            let skipped = out
                .split_once("skipped=")
                .and_then(|(_, v)| v.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
                .unwrap_or(0);
            if out.lines().any(|s| s == "OK" || s.starts_with("OK (")) {
                ran.saturating_sub(skipped)
            } else {
                0
            }
        }
        "pytest" | "python3" if tool == "pytest" || args.contains(&"pytest") => out
            .lines()
            .rev()
            .find_map(|l| {
                l.split_once(" passed")
                    .and_then(|(p, _)| p.split_whitespace().last()?.parse().ok())
            })
            .unwrap_or(0),
        "go" if test => out.lines().filter(|s| s.starts_with("--- PASS:")).count(),
        "node" if args.contains(&"--test") => node_count(out),
        "npm" if test => node_count(out),
        _ => return None,
    })
}
fn node_count(out: &str) -> usize {
    out.lines()
        .rev()
        .find_map(|s| {
            let s = s.trim();
            if let Some(n) = s
                .strip_prefix("# pass ")
                .or_else(|| s.strip_prefix("ℹ pass "))
            {
                return n.trim().parse().ok();
            }
            if s.starts_with("Tests:") || s.starts_with("Tests ") {
                return s
                    .split_once(" passed")?
                    .0
                    .split_whitespace()
                    .last()?
                    .parse()
                    .ok();
            }
            None
        })
        .unwrap_or(0)
}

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
fn rejects_empty_skipped_and_ambiguous_test_summaries() {
    assert_eq!(
        count("node", &["--test"], "# tests 2\n# pass 0\n# skipped 2"),
        Some(0)
    );
    assert_eq!(
        count(
            "python3",
            &["unittest"],
            "Ran 3 tests in 0s\nOK (skipped=3)"
        ),
        Some(0)
    );
    assert_eq!(
        count("cargo", &["test"], "test result: ok. 0 passed; 1 ignored"),
        Some(0)
    );
    assert_eq!(count("go", &["test"], "? project [no test files]"), Some(0));
    assert_eq!(count("npm", &["test"], "done"), Some(0));
}
