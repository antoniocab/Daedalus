use super::{Blob, MAX, check_path, read_file};
use anyhow::{Context, Result, ensure};
use legion::local::scratch as tempdir;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Code {
    bundle: Option<Blob>,
    branch: Option<String>,
    staged: Blob,
    unstaged: Blob,
    files: BTreeMap<String, Blob>,
}
impl Code {
    pub fn inventory(&self) -> serde_json::Value {
        serde_json::json!({"git":self.bundle.is_some(),"branch":self.branch,
            "staged_bytes":self.staged.bytes,"unstaged_bytes":self.unstaged.bytes,"files":self.files.keys().collect::<Vec<_>>()})
    }
}
fn git(root: &Path) -> Command {
    let mut c = Command::new("git");
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    c.current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", null)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.autocrlf=false",
            "-c",
            "gc.auto=0",
        ]);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_")
            && k != "GIT_CONFIG_NOSYSTEM"
            && k != "GIT_CONFIG_GLOBAL"
            && k != "GIT_TERMINAL_PROMPT"
            && k != "GIT_OPTIONAL_LOCKS"
        {
            c.env_remove(k);
        }
    }
    c
}
fn output(cmd: &mut Command) -> Result<Vec<u8>> {
    let o = cmd.output()?;
    ensure!(
        o.status.success(),
        "Git falló en {}. Comprueba el estado y la integridad del repositorio",
        cmd.get_args().nth(8).unwrap_or_default().to_string_lossy()
    );
    ensure!(o.stdout.len() <= MAX, "Salida de Git demasiado grande");
    Ok(o.stdout)
}
pub fn head(root: &Path) -> Result<Option<String>> {
    if !root.join(".git").try_exists()? {
        return Ok(None);
    }
    let o = git(root)
        .args(["rev-parse", "--verify", "--quiet", "HEAD"])
        .output()?;
    if o.status.code() == Some(1) {
        return Ok(None);
    }
    ensure!(o.status.success(), "No se pudo identificar HEAD");
    Ok(Some(String::from_utf8(o.stdout)?.trim().into()))
}

// No repository-supplied scanner settings or ignore files.
pub fn scan(args: &[&str], root: &Path, input: Option<&[u8]>) -> Result<()> {
    let dir = tempdir()?;
    #[cfg(target_os = "macos")]
    let mut c = {
        let mut cmd = Command::new("/usr/bin/timeout");
        cmd.args(["-k", "5", "120", "gitleaks"]);
        cmd
    };
    #[cfg(not(target_os = "macos"))]
    let mut c = Command::new("gitleaks");
    let config = dir.path().join("rules.toml");
    fs::write(&config, "[extend]\nuseDefault = true\n")?;
    let ignore = dir.path().join("ignore");
    fs::write(&ignore, "")?;
    c.current_dir(dir.path())
        .args(args)
        .args([
            "--no-banner",
            "--redact",
            "--ignore-gitleaks-allow",
            "--config",
        ])
        .arg(config)
        .arg("--gitleaks-ignore-path")
        .arg(ignore)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(data) = input {
        let mut child = c
            .stdin(Stdio::piped())
            .spawn()
            .context("Instala Gitleaks para comprobar la copia")?;
        let write = child.stdin.take().context("Falta stdin")?.write_all(data);
        let status = child.wait()?;
        write?;
        ensure!(
            status.success(),
            "Gitleaks detectó posibles secretos o no pudo revisar la memoria"
        )
    } else {
        ensure!(
            c.arg(root).status()?.success(),
            "Gitleaks detectó posibles secretos o no pudo verificar el código"
        )
    }
    Ok(())
}

pub fn capture(
    work: &Path,
    root: &Path,
    extras: &[String],
    revision: &Option<String>,
) -> Result<Code> {
    let mut data = Code {
        bundle: None,
        branch: None,
        staged: Blob::new(&[]),
        unstaged: Blob::new(&[]),
        files: BTreeMap::new(),
    };
    if root.join(".git").exists() {
        ensure!(
            revision.is_some(),
            "El repositorio necesita al menos un commit para incluir su historial"
        );
        let branch = git(root).args(["symbolic-ref", "-q", "HEAD"]).output()?;
        if branch.status.success() {
            data.branch = Some(String::from_utf8(branch.stdout)?.trim().into());
        }
        let status =
            || output(git(root).args(["status", "--porcelain=v1", "-z", "--untracked-files=no"]));
        let before = status()?;
        ensure!(
            output(git(root).args(["ls-files", "-u"]))?.is_empty(),
            "Hay conflictos sin resolver"
        );
        let index = String::from_utf8(output(git(root).args(["ls-files", "--stage", "-z"]))?)?;
        for entry in index.split_terminator('\0') {
            ensure!(
                entry.starts_with("100644 ") || entry.starts_with("100755 "),
                "Enlaces o submódulos no admitidos"
            );
            check_path(entry.split_once('\t').context("Índice inválido")?.1)?;
        }
        let bundle_bytes =
            output(git(root).args(["bundle", "create", "-", "HEAD", "--branches", "--tags"]))?;
        data.bundle = Some(Blob::new(&bundle_bytes));
        drop(bundle_bytes);
        let diff = |staged: bool| -> Result<Blob> {
            let mut c = git(root);
            c.args([
                "diff",
                "--binary",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--full-index",
                "--no-renames",
            ]);
            if staged {
                c.arg("--cached");
            }
            Ok(Blob::new(&output(&mut c)?))
        };
        data.staged = diff(true)?;
        data.unstaged = diff(false)?;
        ensure!(
            &head(root)? == revision
                && status()? == before
                && diff(true)?.hash == data.staged.hash
                && diff(false)?.hash == data.unstaged.hash,
            "Git cambió durante la copia"
        );
    } else {
        ensure!(
            !extras.is_empty(),
            "Sin Git, indica los archivos a incluir con --extra"
        );
    }
    let mut total = 0;
    for name in extras {
        check_path(name)?;
        let file = root.join(name);
        ensure!(file.canonicalize()? == file, "Los enlaces no son portables");
        if data.bundle.is_some() {
            ensure!(
                output(git(root).args([
                    "--literal-pathspecs",
                    "ls-files",
                    "--others",
                    "--exclude-standard",
                    "-z",
                    "--",
                    name
                ]))? == format!("{name}\0").as_bytes(),
                "Solo se admiten archivos nuevos no ignorados"
            );
        }
        let bytes = read_file(&file, MAX - total)?;
        total += bytes.len();
        ensure!(
            data.files.insert(name.clone(), Blob::new(&bytes)).is_none(),
            "Archivo repetido"
        );
    }
    let test = tempfile::tempdir_in(work)?;
    unpack(work, &data, revision, test.path())?;
    if data.bundle.is_some() {
        scan(&["git", "--log-opts=--all"], test.path(), None)?;
        scan(&["git", "--pre-commit", "--staged"], test.path(), None)?;
    }
    scan(&["dir"], test.path(), None)?;
    Ok(data)
}
fn apply(dir: &Path, root: &Path, blob: &Blob, staged: bool) -> Result<()> {
    let data = blob.decode()?;
    if data.is_empty() {
        return Ok(());
    }
    let patch = dir.join("change.diff");
    fs::write(&patch, data)?;
    let mut c = git(root);
    c.args(["apply", "--binary", "--whitespace=nowarn"]);
    if staged {
        c.arg("--index");
    }
    output(c.arg(&patch))?;
    Ok(())
}

pub fn unpack(work: &Path, code: &Code, revision: &Option<String>, root: &Path) -> Result<()> {
    if let Some(blob) = &code.bundle {
        let head = revision.as_deref().context("Falta HEAD")?;
        ensure!(
            [40, 64].contains(&head.len()) && head.bytes().all(|b| b.is_ascii_hexdigit()),
            "HEAD inválido"
        );
        let tmp = tempfile::tempdir_in(work)?;
        let bundle = tmp.path().join("history.bundle");
        fs::write(&bundle, blob.decode()?)?;
        output(git(root).args(["init", "-q", "--template="]))?;
        let refs = String::from_utf8(output(git(root).args(["bundle", "unbundle"]).arg(&bundle))?)?;
        let mut matched = false;
        for line in refs.lines() {
            let (oid, name) = line.split_once(' ').context("Ref inválida")?;
            ensure!(
                oid.len() == head.len() && oid.bytes().all(|b| b.is_ascii_hexdigit()),
                "Objeto inválido"
            );
            if name == "HEAD" {
                ensure!(oid == head, "HEAD distinto");
                matched = true;
                continue;
            }
            ensure!(
                name.starts_with("refs/heads/") || name.starts_with("refs/tags/"),
                "Referencia no admitida"
            );
            output(git(root).args(["update-ref", name, oid]))?;
        }
        ensure!(matched, "Falta HEAD en el paquete");
        if let Some(branch) = &code.branch {
            ensure!(branch.starts_with("refs/heads/"), "Rama no válida");
            output(git(root).args(["symbolic-ref", "HEAD", branch]))?;
        } else {
            output(git(root).args(["update-ref", "--no-deref", "HEAD", head]))?;
        }
        ensure!(
            self::head(root)? == *revision,
            "La revisión de Git no coincide"
        );
        output(git(root).args(["fsck", "--strict", "--no-reflogs"]))?;
        output(git(root).args(["read-tree", "HEAD"]))?;
        let tree = String::from_utf8(output(git(root).args(["ls-files", "--stage", "-z"]))?)?;
        for entry in tree.split_terminator('\0') {
            ensure!(
                entry.starts_with("100644 ") || entry.starts_with("100755 "),
                "Enlaces o submódulos no admitidos"
            );
            check_path(entry.split_once('\t').context("Índice inválido")?.1)?;
        }
        output(git(root).args(["checkout-index", "-a", "-u"]))?;
        fn check_tree(root: &Path, dir: &Path) -> Result<()> {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if dir == root && entry.file_name() == ".git" {
                    continue;
                }
                let kind = entry.file_type()?;
                ensure!(kind.is_file() || kind.is_dir(), "Enlace rechazado");
                let path = entry.path();
                check_path(
                    &path
                        .strip_prefix(root)?
                        .to_str()
                        .context("Ruta inválida")?
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                )?;
                if kind.is_dir() {
                    check_tree(root, &path)?;
                }
            }
            Ok(())
        }
        apply(tmp.path(), root, &code.staged, true)?;
        check_tree(root, root)?;
        apply(tmp.path(), root, &code.unstaged, false)?;
        check_tree(root, root)?;
    }
    for (path, blob) in &code.files {
        check_path(path)?;
        let path = root.join(path);
        let parent = path.parent().context("Ruta inválida")?;
        fs::create_dir_all(parent)?;
        ensure!(
            parent.canonicalize()? == root.canonicalize()?.join(parent.strip_prefix(root)?),
            "Enlace rechazado"
        );
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?
            .write_all(&blob.decode()?)?;
    }
    Ok(())
}
impl Code {
    pub fn validate(&self) -> Result<()> {
        if let Some(bundle) = &self.bundle {
            bundle.decode()?;
        }
        self.staged.decode()?;
        self.unstaged.decode()?;
        for (path, blob) in &self.files {
            check_path(path)?;
            blob.decode()?;
        }
        Ok(())
    }
}
