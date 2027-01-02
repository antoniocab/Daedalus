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

const OUTPUT_LIMIT: usize = 512 * 1024;

fn read_output(file: &mut fs::File) -> Result<String> {
    let len = file.metadata()?.len();
    file.rewind()?;
    let mut buf = Vec::new();
    if len > OUTPUT_LIMIT as u64 {
        // Preserve the tail even when the real error is beyond the read limit.
        file.take(8192).read_to_end(&mut buf)?;
        buf.extend_from_slice("\n…\n".as_bytes());
        file.seek(std::io::SeekFrom::End(-((OUTPUT_LIMIT - buf.len()) as i64)))?;
    }
    file.take((OUTPUT_LIMIT - buf.len()) as u64)
        .read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn excerpt(err: &str, out: &str) -> String {
    fn shorten(s: &str, limit: usize) -> String {
        if s.chars().count() <= limit {
            return s.to_owned();
        }
        let head = limit / 5;
        let tail = s.char_indices().rev().nth(limit - head - 4).unwrap().0;
        format!(
            "{}\n…\n{}",
            &s[..s.char_indices().nth(head).unwrap().0],
            &s[tail..]
        )
    }
    let (err, out) = (super::clean(err), super::clean(out));
    let err_limit = 1750.max(3499usize.saturating_sub(out.chars().count()));
    let err = shorten(&err, err_limit);
    let out = shorten(&out, 3499 - err.chars().count());
    format!("{err}\n{out}")
}

#[test]
fn diagnostic_retains_both_streams_beyond_read_limit() -> Result<()> {
    let mut f = tempfile::tempfile()?;
    write!(f, "inicio {} error[E0308]", "🐐".repeat(OUTPUT_LIMIT / 4))?;
    let detail = excerpt(
        &read_output(&mut f)?,
        &format!("{} \nquota --- FAILED\núltimo error", "x".repeat(9000)),
    );
    assert!(detail.chars().count() <= 3500 && detail.starts_with("inicio"));
    assert!(detail.contains("error[E0308]") && detail.ends_with("quota --- FAILED\núltimo error"));
    Ok(())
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
            .or_else(|| {
                let first = self.0.values().next()?;
                self.0
                    .values()
                    .all(|v| v == first)
                    .then_some(first.as_str())
            })
            .with_context(|| format!("Sin edición de Cargo para {path}"))
    }
}

pub struct Lab {
    _tmp: tempfile::TempDir,
    src: PathBuf,
    cache: PathBuf,
    registry: PathBuf,
    rustup: PathBuf,
    modules: BTreeMap<String, PathBuf>,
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
            modules: BTreeMap::new(),
        })
    }

    pub(super) fn for_plan(base: &Sources, project: &Path, plan: &Plan) -> Result<Self> {
        let mut lab = Self::new(base)?;
        for component in plan {
            if component.kind != "node" {
                continue;
            }
            let dir = &component.dir;
            let manifest: serde_json::Value =
                serde_json::from_slice(&fs::read(lab.src.join(dir).join("package.json"))?)?;
            let typescript = component.commands.iter().any(|cmd| {
                cmd.get(1)
                    .is_some_and(|s| s == "node_modules/typescript/bin/tsc")
            });
            let required: Vec<_> = ["dependencies", "devDependencies"]
                .into_iter()
                .filter_map(|key| manifest[key].as_object())
                .flat_map(|deps| deps.keys())
                .collect();
            if !typescript && required.is_empty() {
                continue;
            }
            let lock_path = lab.src.join(dir).join("package-lock.json");
            ensure!(
                lock_path.is_file(),
                "Falta package-lock.json · {dir} · se requiere una instalación npm aislable"
            );
            let root = project.canonicalize()?;
            let modules = if dir == "." { root } else { root.join(dir) }.join("node_modules");
            ensure!(
                modules.canonicalize().ok().as_ref() == Some(&modules) && modules.is_dir(),
                "Faltan dependencias locales o node_modules está enlazado · {dir} · ejecuta npm ci"
            );
            let lock: serde_json::Value = serde_json::from_slice(&fs::read(lock_path)?)?;
            for group in ["dependencies", "devDependencies"] {
                if let Some(deps) = manifest[group].as_object() {
                    ensure!(
                        deps.iter().all(|(name, spec)| spec.is_string()
                            && lock["packages"][""][group][name] == *spec),
                        "package-lock.json no coincide con package.json · {dir} · {group}"
                    );
                }
            }
            let index = modules.join(".package-lock.json");
            let meta = index
                .symlink_metadata()
                .context("Falta el índice de npm · ejecuta npm ci")?;
            ensure!(
                meta.is_file() && meta.len() <= 8 * 1024 * 1024,
                "Índice de npm no válido"
            );
            let installed: serde_json::Value = serde_json::from_slice(&fs::read(index)?)?;
            for (name, pkg) in installed["packages"]
                .as_object()
                .context("Instalación npm incompleta")?
            {
                ensure!(
                    pkg["version"].is_string()
                        && pkg["version"] == lock["packages"][name]["version"]
                        && pkg["integrity"] == lock["packages"][name]["integrity"],
                    "Dependencias npm desactualizadas · {name}"
                );
            }
            for name in required {
                let key = format!("node_modules/{name}");
                ensure!(
                    name.split('/').all(|part| !part.is_empty()
                        && !part.starts_with('.')
                        && part
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"-_.@".contains(&c)))
                        && (if name.starts_with('@') {
                            name.matches('/').count() == 1
                        } else {
                            !name.contains('/')
                        })
                        && installed["packages"][&key]["version"].is_string()
                        && modules.join(name).canonicalize().ok() == Some(modules.join(name))
                        && modules
                            .join(name)
                            .join("package.json")
                            .symlink_metadata()
                            .is_ok_and(|m| m.is_file()),
                    "Dependencia ausente o enlazada · {dir} · {name} · ejecuta npm ci"
                );
            }
            if typescript {
                ensure!(
                    modules.join("typescript/bin/tsc").is_file()
                        && installed["packages"]["node_modules/typescript"]["version"].is_string(),
                    "Falta TypeScript · {dir}"
                );
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(&modules, lab.src.join(dir).join("node_modules"))?;
            lab.modules.insert(dir.clone(), modules);
        }
        if !lab.modules.is_empty() {
            fs::create_dir_all(lab.cache.join("target"))?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(lab.cache.join("target"), lab.src.join("target"))?;
        }
        Ok(lab)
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
            .env("PATH", tool_path())
            .env("CLANG_MODULE_CACHE_PATH", self.cache.join("clang"))
            .env("SWIFT_MODULECACHE_PATH", self.cache.join("swift"))
            .env("PYTHONPYCACHEPREFIX", self.cache.join("pycache"))
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("GOPROXY", "off")
            .env("GOTOOLCHAIN", "local")
            .env("NO_COLOR", "1")
            .env("npm_config_offline", "true")
            .env("CARGO_NET_OFFLINE", "true")
            .args(["-k", "5", "150", "/usr/bin/sandbox-exec"]);
        if self.modules.contains_key(dir) {
            cmd.env("NODE_PATH", self.src.join(dir).join("node_modules"));
        }
        let sdk = "/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk";
        if Path::new(sdk).exists() {
            cmd.env("SDKROOT", sdk);
        }
        let bin = cargo_bin().unwrap_or_else(|| self.cache.clone());
        for (key, value) in [
            ("CARGO_BIN", &bin),
            ("MODULES", self.modules.get(dir).unwrap_or(&self.cache)),
            ("SOURCE", &self.src),
            ("CACHE", &self.cache),
            ("REGISTRY", &self.registry),
            ("RUSTUP", &self.rustup),
        ] {
            cmd.arg("-D").arg(format!("{key}={}", value.display()));
        }
        cmd.args(["-p", include_str!("check.sb"), tool]).args(args);
        let swift_test = tool == "swiftc" && args.first() == Some(&"-parse-as-library");
        let binary = self.cache.join("swift-check");
        if swift_test {
            cmd.arg("-o").arg(&binary);
        }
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
        let raw = read_output(&mut stdout)?;
        let source = self.src.to_string_lossy();
        let err = read_output(&mut stderr)?.replace(source.as_ref(), ".");
        if !status.success() {
            let out = raw.replace(source.as_ref(), ".");
            let detail = excerpt(&err, &out);
            bail!("{tool} {} ({status}) · {detail}", args.join(" "))
        }
        ensure!(
            stdout.metadata()?.len() <= OUTPUT_LIMIT as u64,
            "Salida excesiva"
        );
        ensure!(
            stderr.metadata()?.len() <= OUTPUT_LIMIT as u64,
            "Salida de error excesiva"
        );
        if swift_test {
            return self.exec(
                dir,
                binary.to_str().context("Ruta Swift no válida")?,
                &[],
                "",
            );
        }
        if tool == "pytest" || (tool == "python3" && args.windows(2).any(|p| p == ["-m", "pytest"]))
        {
            return Ok(raw.replace(source.as_ref(), "."));
        }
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
                let dest = self.src.join(path);
                fs::create_dir_all(dest.parent().context("Falta directorio de trabajo")?)?;
                fs::write(dest, text.as_bytes())?;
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
    tool_path().split(':').any(|p| {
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
fn cargo_bin() -> Option<PathBuf> {
    let home = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo")))?;
    let bin = home.join("bin").canonicalize().ok()?;
    (bin.is_absolute()
        && bin.ends_with("bin")
        && !bin.to_str()?.contains(':')
        && bin.join("cargo").is_file())
    .then_some(bin)
}
fn tool_path() -> String {
    cargo_bin().map_or_else(|| PATH.into(), |bin| format!("{PATH}:{}", bin.display()))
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
    let build = || {
        let start = std::time::Instant::now();
        lab.exec(
            ".",
            "cargo",
            &["build", "--offline", "--locked", "--workspace", "--quiet"],
            "",
        )
        .unwrap();
        start.elapsed()
    };
    let cold = build();
    let warm = build();
    eprintln!("Cargo build · laboratorio nuevo {cold:?} · repetición local {warm:?}");
    let other = Lab::new(&Sources::new()).unwrap();
    assert_ne!(other.cache, lab.cache);
    assert!(!other.cache.join("target").exists());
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

#[test]
#[cfg(target_os = "macos")]
#[ignore = "Node in isolated macOS lab"]
fn verification_node_dependencies_without_literal_script() -> Result<()> {
    let dir = legion::local::scratch()?;
    let root = dir.path();
    let modules = root.join("node_modules");
    fs::create_dir_all(modules.join("demo"))?;
    fs::write(
        root.join("package.json"),
        r#"{"dependencies":{"demo":"1.0.0"}}"#,
    )?;
    let lock = r#"{"packages":{"":{"dependencies":{"demo":"1.0.0"}},"node_modules/demo":{"version":"1.0.0"}}}"#;
    fs::write(root.join("package-lock.json"), lock)?;
    fs::write(
        modules.join(".package-lock.json"),
        r#"{"packages":{"node_modules/demo":{"version":"1.0.0"}}}"#,
    )?;
    fs::write(
        modules.join("demo/package.json"),
        r#"{"name":"demo","version":"1.0.0"}"#,
    )?;
    fs::write(modules.join("demo/index.js"), "module.exports=42")?;
    fs::write(
        root.join("demo.test.js"),
        r#"const assert=require('node:assert');
require('node:test')('dependency',()=>{
 assert.equal(require('demo'),42);
 assert.throws(()=>require('fs').writeFileSync(require.resolve('demo'),'changed'));
});"#,
    )?;
    fs::create_dir(root.join("docs"))?;
    std::os::unix::fs::symlink("../README.md", root.join("docs/readme-link.md"))?;
    let run = || super::discovery::inspect(root, &[], &Default::default(), true);
    let (plan, result) = run()?;
    assert!(result.unwrap()?.contains("prueba superada"));
    assert!(serde_json::to_string(&plan)?.contains("omitidos"));
    fs::write(modules.join(".package-lock.json"), r#"{"packages":{}}"#)?;
    assert!(run()?.1.unwrap().is_err());
    Ok(())
}
