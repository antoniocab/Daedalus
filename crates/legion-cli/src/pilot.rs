use anyhow::{Context, Result, ensure};
use legion::{Edge, TextWorker};
use std::{fs, path::Path, process::Command};

pub const OBJECTIVE: &str = "D-001 · Mostrar 01:05 para 65 segundos sin romper 01:15";
const SOURCE: &str = include_str!("../../../piloto/src/duracion.mjs");
const TESTS: &str = include_str!("../../../piloto/test/duracion.test.mjs");

pub(super) struct Cabra;
impl TextWorker for Cabra {
    fn id(&self) -> &str {
        "cabra"
    }
    fn propose(&self, objective: &str, source: &str) -> Result<String> {
        ensure!(
            objective == OBJECTIVE && source == SOURCE,
            "Cabra solo acepta el caso D-001"
        );
        Ok(source.replace("+ String(resto)", "+ String(resto).padStart(2, '0')"))
    }
}

fn verify(dir: &Path, fixed: bool) -> Result<()> {
    let output = Command::new("node")
        .current_dir(dir)
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .env_remove("NODE_TEST_CONTEXT")
        .args(["--test", "--test-reporter=tap", "test/duracion.test.mjs"])
        .output()
        .context("No se pudo iniciar Node para las pruebas")?;
    let tap = String::from_utf8_lossy(&output.stdout);
    let line = |s: &str| tap.lines().any(|l| l == s);
    let valid = if fixed {
        output.status.success() && line("# pass 2") && line("# fail 0")
    } else {
        !output.status.success()
            && line("# pass 1")
            && line("# fail 1")
            && tap.contains("'01:5'")
            && tap.contains("'01:05'")
    };
    ensure!(
        valid,
        "Resultado inesperado de Node (corregido={fixed})\n{tap}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

pub fn run() -> Result<(String, Vec<Edge>)> {
    run_with(&Cabra)
}
pub fn run_with(worker: &dyn TextWorker) -> Result<(String, Vec<Edge>)> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    for dir in ["base/src", "src", "test"] {
        fs::create_dir_all(root.join(dir))?;
    }
    let file = "src/duracion.mjs";
    fs::write(root.join("base/src/duracion.mjs"), SOURCE)?;
    fs::write(root.join(file), SOURCE)?;
    fs::write(root.join("test/duracion.test.mjs"), TESTS)?;
    verify(root, false)?;
    let proposal = worker.propose(OBJECTIVE, SOURCE)?;
    fs::write(root.join(file), proposal)?;
    verify(root, true)?;
    let diff = Command::new("git")
        .current_dir(root)
        .args([
            "diff",
            "--no-index",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--",
            "base/src/duracion.mjs",
            file,
        ])
        .output()
        .context("No se pudo iniciar Git")?;
    ensure!(
        diff.status.code() == Some(1) && !diff.stdout.is_empty(),
        "Error al generar el parche: {}",
        String::from_utf8_lossy(&diff.stderr)
    );
    let patch =
        String::from_utf8(diff.stdout)?.replace("a/base/src/duracion.mjs", "a/src/duracion.mjs");
    let detail = format!(
        "D-001 · {} · Node: 1/2 → 2/2 · propuesta pendiente de revisión\n{patch}",
        worker.id()
    );
    Ok((
        detail,
        vec![
            Edge::new("D-001", "delegada_a", worker.id()),
            Edge::new("D-001", "reproduce", "65 s → 01:5"),
            Edge::new("D-001", "propone", "P1"),
            Edge::new("P1", "modifica", file),
            Edge::new("P1", "verificado_por", "Node · 2/2"),
            Edge::new("Node · 2/2", "comprueba", "65 s → 01:05"),
        ],
    ))
}
