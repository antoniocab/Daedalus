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
    match path.rsplit('.').next()? {
        "rs" => Some("rust"),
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
        "Package.swift" => "swift",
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
    let mut result = Sources::new();
    collect(root, root, &mut result, &mut (16 * 1024 * 1024))?;
    Ok(result)
}
fn collect(root: &Path, dir: &Path, result: &mut Sources, left: &mut u64) -> Result<()> {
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
        ensure!(
            !kind.is_symlink(),
            "Enlace no admitido en la copia · {}",
            path.display()
        );
        if kind.is_dir() {
            collect(root, &path, result, left)?;
            continue;
        }
        if !kind.is_file()
            || !(manifest(name)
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
                            | "sb"
                    )
                ))
        {
            continue;
        }
        let rel = path.strip_prefix(root)?.to_str().context("Ruta no UTF-8")?;
        let size = item.metadata()?.len();
        ensure!(
            result.len() < 2048 && size <= *left,
            "Proyecto demasiado grande para el ciclo local"
        );
        *left -= size;
        let content =
            fs::read_to_string(&path).with_context(|| format!("Se requiere UTF-8 en {rel}"))?;
        result.insert(rel.into(), content);
    }
    Ok(())
}

pub fn scope(base: &Sources, paths: &[String], writable: bool) -> Result<Sources> {
    let mut files = Sources::new();
    let mut bytes = 0;
    for name in paths {
        ensure!(
            language(name).is_some()
                && name.split('/').all(|s| !s.is_empty()
                    && !s.starts_with('.')
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))),
            "Ruta de fuente no válida · {name}"
        );
        if writable {
            let name = name.to_ascii_lowercase();
            ensure!(
                (name.split('/').any(|s| s == "src") || !name.ends_with(".rs"))
                    && !name.split('/').any(|s| matches!(
                        s,
                        "tests" | "test" | "__tests__" | "conftest.py" | "setup.py" | "build.rs"
                    ) || s.starts_with("test_")
                        || s.contains(".test.")
                        || s.contains(".spec.")
                        || s.contains("_test.")
                        || s.contains(".config.")),
                "Solo se editan fuentes existentes fuera de las pruebas · {name}"
            );
        }
        let text = base
            .get(name)
            .with_context(|| format!("Archivo fuera de la copia · {name}"))?;
        bytes += text.len();
        ensure!(
            bytes <= 128 * 1024 && files.len() < 32,
            "Reduce los archivos del encargo"
        );
        ensure!(
            files.insert(name.clone(), text.clone()).is_none(),
            "Archivo repetido"
        );
    }
    Ok(files)
}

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
            !change.before.is_empty() && text.matches(&change.before).count() == 1,
            "El fragmento no coincide una sola vez en {}",
            change.file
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
    let tmp = crate::local::scratch()?;
    materialize(tmp.path(), &before)?;
    apply_diff(tmp.path(), &receipt.result.diff)?;
    let after = snapshot(tmp.path())?;
    ensure!(
        before.keys().eq(after.keys()),
        "Cambio estructural no admitido"
    );
    let names: Vec<_> = after
        .keys()
        .filter(|k| before[*k] != after[*k])
        .cloned()
        .collect();
    let old = scope(&before, &names, true)?;
    let new = scope(&after, &names, true)?;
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
