use crate::cycle::Edit;
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::BTreeMap,
    fs,
    io::{Seek, Write},
    path::Path,
    process::{Command, Output},
};

pub type Sources = BTreeMap<String, String>;

fn input_command(cmd: &mut Command, bytes: &[u8]) -> Result<Output> {
    let mut input = tempfile::tempfile()?;
    input.write_all(bytes)?;
    input.rewind()?;
    Ok(cmd.stdin(input).output()?)
}

pub fn digest(bytes: &[u8]) -> Result<String> {
    use sha2::{Digest, Sha256};
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

pub fn language(path: &str) -> Option<&'static str> {
    match path.rsplit_once('.')?.1 {
        "rs" => Some("rust"),
        "swift" => Some("swift"),
        "py" => Some("python"),
        "js" | "cjs" | "mjs" | "ts" | "tsx" | "jsx" => Some("node"),
        "go" => Some("go"),
        _ => None,
    }
}
pub fn kind(name: &str) -> Option<&'static str> {
    Some(match name {
        "Cargo.toml" => "rust",
        "package.json" => "node",
        "pyproject.toml" | "requirements.txt" | "setup.py" | "setup.cfg" => "python",
        "go.mod" => "go",
        "pom.xml" | "build.gradle" | "build.gradle.kts" => "java",
        "Package.swift" | "legion-swift.json" => "swift",
        "CMakeLists.txt" => "cmake",
        "composer.json" => "php",
        _ if name.ends_with(".csproj") => "dotnet",
        _ => return None,
    })
}
pub fn manifest(name: &str) -> bool {
    kind(name).is_some()
}
pub fn snapshot(root: &Path) -> Result<Sources> {
    Ok(snapshot_report(root)?.0)
}
pub fn snapshot_report(root: &Path) -> Result<(Sources, usize)> {
    let mut result = Sources::new();
    let mut omitted = 0;
    collect(
        root,
        root,
        &mut result,
        &mut (16 * 1024 * 1024),
        &mut omitted,
    )?;
    Ok((result, omitted))
}
fn collect(
    root: &Path,
    dir: &Path,
    result: &mut Sources,
    left: &mut u64,
    omitted: &mut usize,
) -> Result<()> {
    ensure!(
        dir.strip_prefix(root)?.components().count() <= 64,
        "Árbol demasiado profundo"
    );
    for item in fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        let name = item.file_name();
        let name = name.to_str().context("Nombre no UTF-8")?;
        if (name.starts_with('.') && !(dir == root && name == ".daedalus"))
            || (dir == root.join(".daedalus") && name != "legion.json")
            || matches!(
                name.to_ascii_lowercase().as_str(),
                "__pycache__" | "venv" | "target" | "node_modules" | "vendor" | "dist"
            )
        {
            continue;
        }
        let kind = item.file_type()?;
        if kind.is_dir() {
            collect(root, &path, result, left, omitted)?;
            continue;
        }
        let relevant = manifest(name)
            || name == ".daedalus"
            || matches!(
                name,
                "Cargo.lock" | "go.sum" | "package-lock.json" | "tsconfig.json"
            )
            || path == root.join(".daedalus/legion.json")
            || matches!(
                path.extension().and_then(|s| s.to_str()),
                Some(
                    "rs" | "py"
                        | "js"
                        | "cjs"
                        | "jsx"
                        | "tsx"
                        | "ts"
                        | "go"
                        | "sql"
                        | "mjs"
                        | "css"
                        | "swift"
                        | "sb"
                )
            );
        if kind.is_symlink() {
            ensure!(
                !relevant,
                "Enlace en una fuente o configuración · {}",
                path.strip_prefix(root)?.display()
            );
            *omitted += 1;
            continue;
        }
        if !kind.is_file() || !relevant {
            continue;
        }
        let rel = path.strip_prefix(root)?.to_str().context("Ruta no UTF-8")?;
        let size = item.metadata()?.len();
        ensure!(
            result.len() < 2048 && size <= *left,
            "Instantánea limitada a 2048 archivos y 16 MiB · se supera en {rel}"
        );
        *left -= size;
        let content =
            fs::read_to_string(&path).with_context(|| format!("Se requiere UTF-8 en {rel}"))?;
        result.insert(rel.into(), content);
    }
    Ok(())
}

fn validate_source(name: &str) -> Result<()> {
    ensure!(
        language(name).is_some()
            && name.len() <= 512
            && name.split('/').all(|s| !s.is_empty()
                && !s.starts_with(['.', '-'])
                && s.len() <= 255
                && !matches!(
                    s.to_ascii_lowercase().as_str(),
                    "node_modules" | "target" | "vendor" | "dist" | "venv" | "__pycache__"
                )
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_.- []()@+".contains(&c))),
        "Ruta no admitida · {name} · usa fuentes Rust, Swift, Python, JS/TS o Go y rutas relativas"
    );
    Ok(())
}

pub fn scope(base: &Sources, paths: &[String], writable: bool) -> Result<Sources> {
    let mut files = Sources::new();
    let mut bytes = 0;
    for raw in paths {
        // Prefixes are interpreted only at the user boundary, never on a worker path.
        let create = writable && raw.starts_with('+');
        let test = writable && raw.starts_with("test:");
        let name = if create {
            &raw[1..]
        } else if test {
            &raw[5..]
        } else {
            raw
        };
        validate_source(name)?;
        if writable {
            let lower = name.to_ascii_lowercase();
            let is_test = lower.split('/').any(|s| {
                matches!(s, "tests" | "test" | "__tests__" | "checks.swift")
                    || s.starts_with("test_")
                    || s.contains(".test.")
                    || s.contains(".spec.")
                    || s.contains("_test.")
                    || s.ends_with("tests.swift")
            });
            ensure!(
                !manifest(name.rsplit('/').next().unwrap())
                    && !lower.split('/').any(|s| matches!(
                        s,
                        "setup.py" | "build.rs" | "conftest.py" | "package.swift"
                    ) || s.contains(".config.")),
                "No se admiten cambios en manifiestos ni scripts de configuración · {name}"
            );
            ensure!(
                create || test == is_test,
                "Indica test: antes de una prueba existente · {name}"
            );
            ensure!(
                !lower.ends_with(".rs") || is_test || lower.split('/').any(|s| s == "src"),
                "Fuente Rust fuera de src · {name}"
            );
        }
        let text = if create {
            ensure!(
                !base.keys().any(|k| k.eq_ignore_ascii_case(name)),
                "El destino ya existe · {name}"
            );
            String::new()
        } else {
            base.get(name)
                .with_context(|| format!("Archivo fuera de la copia · {name}"))?
                .clone()
        };
        bytes += text.len();
        ensure!(
            bytes <= 128 * 1024 && files.len() < 32,
            "Máximo 32 archivos y 128 KiB por selección"
        );
        ensure!(
            !files.keys().any(|k: &String| k.eq_ignore_ascii_case(name)),
            "Archivo repetido"
        );
        files.insert(name.to_owned(), text);
    }
    Ok(files)
}

/// New files are limited to existing directories in the checkout. Refuse aliases
/// and entries absent from the source snapshot (including ignored directories).
pub fn editable(root: &Path, base: &Sources, paths: &[String]) -> Result<Sources> {
    let files = scope(base, paths, true)?;
    for name in files.keys().filter(|k| !base.contains_key(*k)) {
        let path = root.join(name);
        let parent = path.parent().context("Falta directorio")?;
        ensure!(
            parent.canonicalize()? == root.canonicalize()?.join(Path::new(name).parent().unwrap())
                && path
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
            "Destino nuevo no disponible · {name}"
        );
    }
    Ok(files)
}

#[derive(Debug)]
pub struct FragmentMismatch(String);
impl std::fmt::Display for FragmentMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "El fragmento no coincide una sola vez en {}", self.0)
    }
}
impl std::error::Error for FragmentMismatch {}

pub fn edit(base: &Sources, edits: &[Edit]) -> Result<Sources> {
    ensure!(
        (1..=64).contains(&edits.len()),
        "Se esperan de 1 a 64 sustituciones"
    );
    let mut result = base.clone();
    for change in edits {
        let text = result
            .get_mut(&change.file)
            .context("Edición fuera del alcance")?;
        ensure!(
            (change.before.is_empty() && text.is_empty() && !change.after.trim().is_empty())
                || (!change.before.is_empty() && text.matches(&change.before).count() == 1),
            FragmentMismatch(change.file.clone())
        );
        ensure!(
            !change
                .after
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')),
            "Caracteres de control en la propuesta"
        );
        *text = text.replacen(&change.before, &change.after, 1);
        ensure!(text.len() <= 256 * 1024, "Propuesta excesiva");
    }
    ensure!(&result != base, "No hay cambios");
    Ok(result)
}

pub fn materialize(root: &Path, files: &Sources) -> Result<()> {
    fs::create_dir_all(root)?;
    for (name, text) in files {
        ensure!(
            !name.is_empty()
                && Path::new(name)
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_))),
            "Ruta inválida"
        );
        let path = root.join(name);
        fs::create_dir_all(path.parent().context("Falta directorio")?)?;
        fs::File::create_new(path)?.write_all(text.as_bytes())?;
    }
    Ok(())
}

fn git(root: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/git");
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CEILING_DIRECTORIES", root.parent().unwrap_or(root))
        .current_dir(root);
    cmd
}

/// Also bind proposals to the branch and commit when the chosen root is a repository.
pub fn base_digest(root: &Path, sources: &Sources) -> Result<String> {
    let git_path = root.join(".git");
    if let Ok(meta) = git_path.symlink_metadata() {
        ensure!(!meta.is_symlink(), "Metadatos Git enlazados");
    }
    if !git_path.try_exists()? {
        return digest(&serde_json::to_vec(sources)?);
    }
    let head = git(root)
        .args(["rev-parse", "--verify", "--quiet", "HEAD"])
        .output()?;
    let branch = git(root).args(["symbolic-ref", "-q", "HEAD"]).output()?;
    ensure!(
        head.status.success() || branch.status.success(),
        "No se pudo identificar la revisión de Git"
    );
    digest(&serde_json::to_vec(&(sources, head.stdout, branch.stdout))?)
}

pub fn diff(before: &Sources, after: &Sources) -> Result<String> {
    let tmp = crate::local::scratch()?;
    materialize(&tmp.path().join("a"), before)?;
    materialize(&tmp.path().join("b"), after)?;
    let out = git(tmp.path())
        .args([
            "diff",
            "--no-index",
            "--no-prefix",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--",
            "a",
            "b",
        ])
        .output()?;
    ensure!(
        out.status.code() == Some(1) && !out.stdout.is_empty() && out.stdout.len() < 100_000,
        "Diff vacío, erróneo o demasiado grande"
    );
    Ok(String::from_utf8(out.stdout)?)
}

pub fn apply(root: &Path, patch: &str, base_hash: &str) -> Result<()> {
    ensure!(
        base_digest(root, &snapshot(root)?)? == base_hash,
        "La base cambió desde la revisión. Genera un ciclo nuevo"
    );
    apply_diff(root, patch)
}

fn apply_diff(root: &Path, patch: &str) -> Result<()> {
    for check in [true, false] {
        let mut cmd = git(root);
        cmd.args(["apply", "--no-index", "--whitespace=nowarn"]);
        if check {
            cmd.arg("--check");
        }
        let out = input_command(&mut cmd, patch.as_bytes())?;
        ensure!(
            out.status.success(),
            "Git no pudo aplicar el parche · {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(())
}

pub fn supported() -> Result<()> {
    if !cfg!(target_os = "macos") || !Path::new("/usr/bin/sandbox-exec").is_file() {
        bail!("El verificador aislado requiere macOS")
    }
    Ok(())
}

#[test]
fn rejects_ambiguous_edits_and_out_of_scope_paths() {
    let base = Sources::from([
        ("src/lib.rs".into(), "fn f(){} fn g(){}".into()),
        ("tests/ok.rs".into(), "test".into()),
    ]);
    for name in [
        "../src/lib.rs",
        "tests/ok.rs",
        "src/../src/lib.rs",
        "/src/lib.rs",
        "src/build.rs",
    ] {
        assert!(scope(&base, &[name.into()], true).is_err());
    }
    let allowed = scope(&base, &["src/lib.rs".into()], true).unwrap();
    for (name, old) in [
        ("src/lib.rs", "fn"),
        ("tests/ok.rs", "test"),
        ("src/lib.rs", "absent"),
    ] {
        assert!(
            edit(
                &allowed,
                &[Edit {
                    file: name.into(),
                    before: old.into(),
                    after: "x".into()
                }]
            )
            .is_err()
        );
    }
}

#[cfg(unix)]
#[test]
fn symlink_cannot_replace_a_source() {
    let dir = crate::local::scratch().unwrap();
    let path = "app/@team/(group)/[id]/page 1.tsx";
    let base = Sources::from([(path.into(), "old".into())]);
    assert!(scope(&base, &[path.into()], true).is_ok());
    std::os::unix::fs::symlink("missing", dir.path().join("docs")).unwrap();
    let (empty, count) = snapshot_report(dir.path()).unwrap();
    assert_eq!(count, 1);
    assert!(scope(&empty, &["docs/secret.ts".into()], false).is_err());
    assert!(editable(dir.path(), &empty, &["+docs/file.ts".into()]).is_err());
    let d = crate::local::scratch().unwrap();
    let root = d.path();
    for name in ["Cargo.toml", "Cargo.lock"] {
        fs::write(root.join(name), "").unwrap();
    }
    std::os::unix::fs::symlink(root.join("Cargo.lock"), root.join("link.rs")).unwrap();
    assert!(snapshot(root).is_err());
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Receipt {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scope: Vec<String>,
    pub base: String,
    pub task: String,
    pub result: crate::cycle::Proposal,
}

pub fn token(id: i64, detail: &str, salt: &str) -> Result<String> {
    Ok(digest(format!("{salt}{id}\n{detail}").as_bytes())?[..20].into())
}

/// Simulate the exact patch away from the checkout. Bind both snapshots to
/// the same branch and refuse structural or out-of-scope changes.
pub fn expected(root: &Path, receipt: &Receipt) -> Result<String> {
    let before = snapshot(root)?;
    ensure!(
        base_digest(root, &before)? == receipt.base,
        "La base cambió desde la revisión. Genera un ciclo nuevo"
    );
    let allowed = editable(root, &before, &receipt.scope)?;
    let tmp = crate::local::scratch()?;
    materialize(tmp.path(), &before)?;
    apply_diff(tmp.path(), &receipt.result.diff)?;
    let after = snapshot(tmp.path())?;
    ensure!(
        before.keys().all(|k| after.contains_key(k)),
        "No se admite eliminar archivos"
    );
    let names: Vec<_> = after
        .keys()
        .filter(|k| before.get(*k) != after.get(*k))
        .cloned()
        .collect();
    if receipt.scope.is_empty() {
        // Legacy receipts only support existing, non-test sources.
        scope(&before, &names, true)?;
    } else {
        ensure!(
            names.iter().all(|k| allowed.contains_key(k)),
            "Diff fuera del alcance autorizado"
        );
    }
    let old = names
        .iter()
        .filter_map(|k| before.get(k).map(|v| (k.clone(), v.clone())))
        .collect();
    let new = scope(&after, &names, false)?;
    ensure!(
        diff(&old, &new)? == receipt.result.diff,
        "Diff fuera del alcance revisado"
    );
    base_digest(root, &after)
}

#[test]
fn mixed_case_tests_and_ambiguous_destinations_are_rejected() -> Result<()> {
    let name = "src/Tests/fixture.rs".to_owned();
    let files = Sources::from([(name.clone(), "fn fixture(){}".to_owned())]);
    assert!(scope(&files, &[name], true).is_err());
    let dir = crate::local::scratch()?;
    materialize(dir.path(), &files)?;
    assert!(materialize(dir.path(), &files).is_err());
    assert!(
        materialize(
            dir.path(),
            &Sources::from([("../bad".into(), String::new())])
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn explicit_test_and_creation_scope_roundtrip() -> Result<()> {
    let dir = crate::local::scratch()?;
    let root = dir.path();
    let existing = "tests/case.rs".to_string();
    let new = "tests/new.rs".to_string();
    let base = Sources::from([(existing.clone(), "#[test] fn old() {}\n".into())]);
    materialize(root, &base)?;
    let permissions = vec![format!("test:{existing}"), format!("+{new}")];
    for rejected in [
        "tests/case.rs",
        "+tests/case.rs",
        "+missing/path.rs",
        "+tests/../bad.rs",
        "+tests/build.rs",
        "+tests/node_modules/a.ts",
        "+tests/Package.swift",
        "tests/new.rs",
    ] {
        assert!(
            editable(root, &base, &[rejected.into()]).is_err(),
            "{rejected}"
        );
    }
    let scope = editable(root, &base, &permissions)?;
    let changes = vec![
        Edit {
            file: existing.clone(),
            before: "old".into(),
            after: "renamed".into(),
        },
        Edit {
            file: new.clone(),
            before: String::new(),
            after: "#[test] fn extra() {}\n".into(),
        },
    ];
    assert!(edit(&base, &changes).is_err());
    let after = edit(&scope, &changes)?;
    let mut receipt = Receipt {
        scope: permissions,
        base: base_digest(root, &base)?,
        task: "add".into(),
        result: crate::cycle::Proposal {
            plan: "".into(),
            review: "ok".into(),
            evidence: "".into(),
            attempt: 1,
            diff: diff(&base, &after)?,
        },
    };
    assert!(receipt.result.diff.contains("--- /dev/null"));
    let want = expected(root, &receipt)?;
    assert!(!root.join(&new).exists());
    let allowed = receipt.scope.pop().unwrap();
    assert!(expected(root, &receipt).is_err());
    receipt.scope.push(allowed);
    fs::write(root.join(&new), "user change")?;
    assert!(apply(root, &receipt.result.diff, &receipt.base).is_err());
    assert_eq!(fs::read_to_string(root.join(&new))?, "user change");
    fs::remove_file(root.join(&new))?;
    apply(root, &receipt.result.diff, &receipt.base)?;
    assert_eq!(want, base_digest(root, &snapshot(root)?)?);
    Ok(())
}

#[test]
fn creation_only_diff_starts_from_an_empty_directory() -> Result<()> {
    let after = Sources::from([("src/brand.ts".into(), "export const id=1;\n".into())]);
    let patch = diff(&Sources::new(), &after)?;
    let dir = crate::local::scratch()?;
    fs::create_dir(dir.path().join("src"))?;
    apply_diff(dir.path(), &patch)?;
    assert_eq!(snapshot(dir.path())?, after);
    Ok(())
}
