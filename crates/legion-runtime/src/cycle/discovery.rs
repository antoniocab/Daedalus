use super::{
    check::Lab,
    evidence::Check,
    files::{self, Sources},
};
use crate::inference::OpenCode;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    #[default]
    Auto,
    Manual,
    Assisted,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Options {
    /// Modo de verificación del proyecto
    pub(super) verification: Method,
    /// Modelo OpenCode explícito para proponer verificaciones adicionales
    advisor: Option<String>,
}
impl TryFrom<&legion_protocol::cycle::Options> for Options {
    type Error = anyhow::Error;
    fn try_from(value: &legion_protocol::cycle::Options) -> Result<Self> {
        let verification = match value.verification.as_str() {
            "auto" => Method::Auto,
            "manual" => Method::Manual,
            "assisted" => Method::Assisted,
            _ => anyhow::bail!("Modo de verificación desconocido"),
        };
        Ok(Self {
            verification,
            advisor: value.advisor.clone(),
        })
    }
}
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Settings {
    #[serde(default)]
    verification: BTreeMap<String, Manual>,
    #[serde(default)]
    depends: BTreeMap<String, Vec<String>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manual {
    commands: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Component {
    pub(super) id: String,
    pub(super) dir: String,
    pub(super) kind: String,
    pub(super) commands: Vec<Vec<String>>,
    pub(super) checks: Vec<Check>,
    warnings: Vec<String>,
    problems: Vec<String>,
}
pub type Plan = Vec<Component>;

use legion::patch::{kind, language};
fn join(dir: &str, name: &str) -> String {
    if dir == "." {
        name.into()
    } else {
        format!("{dir}/{name}")
    }
}
fn contains(dir: &str, path: &str) -> bool {
    dir == "." || path.strip_prefix(dir).is_some_and(|s| s.starts_with('/'))
}
fn argv(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}
fn commands(lines: &[&str]) -> Vec<Vec<String>> {
    lines.iter().map(|l| argv(l)).collect()
}

/// A non-SwiftPM app declares source groups, never shell commands.
/// Every Swift file must be covered by at least one group.
fn swift_commands(dir: &str, base: &Sources) -> Result<Vec<Vec<String>>> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Layout {
        targets: Vec<Vec<String>>,
        tests: Vec<String>,
    }
    let layout: Layout = serde_json::from_str(&base[&join(dir, "legion-swift.json")])?;
    ensure!(
        !layout.tests.is_empty() && layout.targets.len() < 16,
        "Faltan pruebas Swift o hay demasiados destinos"
    );
    let mut remaining: BTreeSet<_> = base
        .keys()
        .filter(|k| contains(dir, k) && k.ends_with(".swift"))
        .map(|k| k.strip_prefix(&format!("{dir}/")).unwrap_or(k).to_string())
        .collect();
    let paths = remaining.clone();
    let mut cmds = Vec::new();
    for (group, check) in layout
        .targets
        .iter()
        .map(|g| (g, false))
        .chain(std::iter::once((&layout.tests, true)))
    {
        let mut cmd = argv(if check {
            "swiftc -parse-as-library"
        } else {
            "swiftc -typecheck"
        });
        for entry in group {
            let mut found = false;
            for file in &paths {
                if file == entry || file.strip_prefix(entry).is_some_and(|s| s.starts_with('/')) {
                    cmd.push(format!("./{file}"));
                    remaining.remove(file);
                    found = true;
                }
            }
            ensure!(found, "Grupo Swift vacío · {entry}");
        }
        ensure!(cmd.len() > 2, "Destino Swift vacío");
        cmds.push(cmd);
    }
    ensure!(
        remaining.is_empty(),
        "Archivos fuera de los destinos Swift · {remaining:?}"
    );
    Ok(cmds)
}

fn automatic(c: &mut Component, base: &Sources) -> Result<()> {
    let dir = &c.dir;
    let has = |file: &str| base.contains_key(&join(dir, file));
    c.commands = match c.kind.as_str() {
        "rust" => {
            if !has("Cargo.lock") {
                c.problems.push("Falta Cargo.lock".into());
            }
            commands(&[
                "cargo build --offline --locked --workspace --quiet",
                "cargo test --offline --locked --workspace --quiet",
                "cargo clippy --offline --locked --workspace --all-targets --no-deps -- -D warnings",
                "cargo fmt --all --check",
            ])
        }
        "python" => {
            let pytest = base.iter().any(|(path, text)| {
                contains(dir, path)
                    && (path.ends_with(".py")
                        && text.lines().any(|l| {
                            l.starts_with("import pytest") || l.starts_with("from pytest ")
                        })
                        || path == &join(dir, "pyproject.toml") && text.contains("[tool.pytest"))
            });
            if pytest {
                commands(&["pytest -q -p no:cacheprovider"])
            } else if base.keys().any(|p| p.starts_with(&join(dir, "tests/"))) {
                commands(&["python3 -B -m unittest discover -s tests"])
            } else {
                commands(&["python3 -B -m unittest discover"])
            }
        }
        "node" => {
            let json: serde_json::Value = serde_json::from_str(&base[&join(dir, "package.json")])
                .context("package.json inválido")?;
            let script = json.pointer("/scripts/test").and_then(|v| v.as_str());
            let mut cmds = Vec::new();
            let typescript = has("tsconfig.json")
                && (json["scripts"]["check"] == "tsc --noEmit"
                    || ["dependencies", "devDependencies"]
                        .iter()
                        .any(|key| json[*key]["typescript"].is_string()));
            if typescript {
                if !has("package-lock.json") {
                    c.problems.push("Falta package-lock.json".into());
                }
                cmds.push(argv("node node_modules/typescript/bin/tsc --noEmit"));
            }
            for name in ["build", "lint"] {
                if json["scripts"][name].is_string() {
                    cmds.push(argv(&format!("npm --offline --ignore-scripts run {name}")));
                }
            }
            cmds.push(if script.is_none() || script == Some("node --test") {
                argv("node --test --test-reporter=tap")
            } else {
                argv("npm --offline --ignore-scripts run test")
            });
            cmds
        }
        "swift" if has("legion-swift.json") => swift_commands(dir, base)?,
        "go" => commands(&["go test -count=1 -v ./...", "go vet ./..."]),
        _ => {
            c.problems
                .push("Tecnología detectada sin verificador automático".into());
            vec![]
        }
    };
    Ok(())
}

pub fn plan(
    base: &Sources,
    paths: &[String],
    opt: &Options,
    session: Option<(&Path, Option<&OpenCode>)>,
) -> Result<Plan> {
    ensure!(
        opt.verification == Method::Assisted || opt.advisor.is_none(),
        "--advisor requiere --verification assisted"
    );
    let settings: Settings = base
        .get(".daedalus/legion.json")
        .map(|v| serde_json::from_str(v))
        .transpose()
        .context("Configuración de verificación inválida")?
        .unwrap_or_default();
    let mut components = BTreeMap::new();
    for path in base.keys() {
        let (dir, name) = path.rsplit_once('/').unwrap_or((".", path));
        let Some(lang) = kind(name) else { continue };
        if lang == "rust"
            && dir != "."
            && !base.contains_key(&join(dir, "Cargo.lock"))
            && Path::new(dir)
                .ancestors()
                .skip(1)
                .any(|p| base.contains_key(&p.join("Cargo.toml").to_string_lossy().to_string()))
        {
            continue;
        }
        let id = format!("{lang}:{dir}");
        components.insert(
            id.clone(),
            Component {
                id,
                dir: dir.into(),
                kind: lang.into(),
                commands: vec![],
                checks: vec![],
                warnings: vec![],
                problems: vec![],
            },
        );
    }
    ensure!(
        !components.is_empty(),
        "Sin manifiestos compatibles. Proyecto sin verificar"
    );
    let mut selected = BTreeSet::new();
    for path in paths {
        ensure!(base.contains_key(path), "Archivo desconocido · {path}");
        let c = components
            .values()
            .filter(|c| {
                (language(path) == Some(c.kind.as_str())
                    || kind(path.rsplit('/').next().unwrap()) == Some(c.kind.as_str()))
                    && contains(&c.dir, path)
            })
            .max_by_key(|c| if c.dir == "." { 0 } else { c.dir.len() })
            .with_context(|| format!("Sin componente para {path}"))?;
        selected.insert(c.id.clone());
    }
    for (id, deps) in &settings.depends {
        ensure!(
            components.contains_key(id) && deps.iter().all(|d| components.contains_key(d)),
            "Dependencias desconocidas en {id}"
        );
    }
    loop {
        let n = selected.len();
        for (id, deps) in &settings.depends {
            if deps.iter().any(|d| selected.contains(d)) {
                selected.insert(id.clone());
            }
        }
        if n == selected.len() {
            break;
        }
    }
    let mut plan: Plan = components
        .into_values()
        .filter(|c| paths.is_empty() || selected.contains(&c.id))
        .collect();
    ensure!(
        plan.len() <= 64,
        "Demasiados componentes, selecciona archivos"
    );
    for c in &mut plan {
        if opt.verification == Method::Manual {
            let spec = settings
                .verification
                .get(&c.id)
                .with_context(|| format!("Falta {} en .daedalus/legion.json", c.id))?;
            ensure!(
                (1..=16).contains(&spec.commands.len()),
                "Se requieren entre 1 y 16 comandos"
            );
            c.commands = spec.commands.clone();
        } else {
            automatic(c, base)?
        }
        for cmd in &c.commands {
            let tool = cmd.first().context("Comando vacío")?;
            ensure!(
                cmd.len() <= 64
                    && cmd
                        .iter()
                        .all(|s| s.len() <= 1024 && !s.chars().any(char::is_control))
                    && !tool.is_empty()
                    && tool
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
                    && ((tool == "swiftc"
                        && c.kind == "swift"
                        && opt.verification != Method::Manual)
                        || matches!(
                            tool.as_str(),
                            "cargo"
                                | "rustfmt"
                                | "python3"
                                | "pytest"
                                | "node"
                                | "npm"
                                | "go"
                                | "pnpm"
                                | "yarn"
                                | "bun"
                                | "deno"
                                | "mvn"
                                | "gradle"
                                | "dotnet"
                                | "make"
                                | "cmake"
                                | "ctest"
                                | "swift"
                                | "ruff"
                                | "uv"
                                | "vitest"
                                | "jest"
                                | "tsc"
                        )),
                "Comando no permitido"
            );
            if !super::check::available(tool) {
                c.problems.push(format!("Herramienta ausente · {tool}"));
            }
        }
    }
    if opt.verification == Method::Assisted && plan.iter().all(|c| c.problems.is_empty()) {
        // An assisted plan spends quota even before the first worker runs.
        let (root, brain) = session.context("Falta la raíz del proyecto")?;
        Lab::for_plan(base, root, &plan)?.preflight(&plan)?;
        let own = opt
            .advisor
            .as_deref()
            .map(|s| OpenCode::new(s, None))
            .transpose()?;
        let model = own
            .as_ref()
            .or(brain)
            .context("Falta --advisor proveedor/modelo de OpenCode")?;
        advise(&mut plan, base, |prompt| model.ask(prompt))?;
    }
    for c in &mut plan {
        for (i, cmd) in c.commands.iter().enumerate() {
            let check = Check::identify(&c.kind, cmd);
            c.checks.push(check);
            if opt.verification == Method::Manual && check == Check::Unknown {
                c.warnings.push(format!(
                    "Comando #{} · {} · alcance desconocido. No acredita pruebas.",
                    i + 1,
                    cmd[0]
                ));
            }
        }
        if opt.verification == Method::Manual
            && c.checks
                .iter()
                .all(|k| matches!(k, Check::Auxiliary | Check::Unknown))
        {
            c.problems
                .push("Sin pruebas verificables en los comandos manuales".into());
        }
    }
    Ok(plan)
}

pub(super) type Choices = Vec<(usize, Vec<String>)>;
pub(super) fn choices(plan: &Plan, base: &Sources) -> Result<Choices> {
    let mut choices = Vec::new();
    for (idx, c) in plan.iter().enumerate() {
        let extra = match c.kind.as_str() {
            "rust" => argv("cargo check --offline --locked --workspace --all-targets"),
            "python" => argv("python3 -B -W error -m compileall -q ."),
            "node" => {
                let Some(path) = base
                    .keys()
                    .find(|p| contains(&c.dir, p) && p.contains("src/") && p.ends_with(".js"))
                else {
                    continue;
                };
                vec![
                    "node".into(),
                    "--check".into(),
                    format!(
                        "./{}",
                        path.strip_prefix(&format!("{}/", c.dir)).unwrap_or(path)
                    ),
                ]
            }
            "go" => argv("go test -count=1 -v -shuffle=on ./..."),
            _ => continue,
        };
        if super::check::available(&extra[0]) {
            choices.push((idx, extra));
        }
    }
    ensure!(
        !choices.is_empty(),
        "No hay comprobaciones adicionales admisibles"
    );
    Ok(choices)
}
pub(super) fn menu<'a>(
    plan: &'a Plan,
    choices: &'a Choices,
) -> Vec<(usize, &'a String, &'a [String])> {
    choices
        .iter()
        .enumerate()
        .map(|(i, (idx, args))| (i, &plan[*idx].kind, &args[..args.len().min(2)]))
        .collect()
}
fn advise(plan: &mut Plan, base: &Sources, ask: impl FnOnce(&str) -> Result<String>) -> Result<()> {
    let choices = choices(plan, base)?;
    let menu = menu(plan, &choices);
    let reply = ask(&format!(
        "Elige comprobaciones adicionales útiles para un proyecto por componente. Ya se ejecutan pruebas obligatorias. Python compileall con advertencias como errores, Node comprueba sintaxis, Rust comprueba todos los targets y Go baraja las pruebas. Devuelve únicamente un array JSON de índices enteros de este menú (vacío si ninguna aplica). Sin herramientas. {}",
        serde_json::to_string(&menu)?
    ))?;
    let ids: Vec<usize> = super::decode(&reply)?;
    append_checks(plan, &choices, &ids)
}
pub(super) fn append_checks(plan: &mut Plan, choices: &Choices, ids: &[usize]) -> Result<()> {
    ensure!(ids.len() <= choices.len(), "Demasiadas comprobaciones");
    let mut seen = BTreeSet::new();
    for &id in ids {
        let (idx, args) = choices.get(id).context("Propuesta fuera del catálogo")?;
        ensure!(seen.insert(id), "Comprobación duplicada");
        let c = &mut plan[*idx];
        c.commands.push(args.clone());
    }
    Ok(())
}

pub fn ready(plan: &Plan) -> Result<()> {
    for c in plan {
        ensure!(
            c.problems.is_empty(),
            "{} sin verificar · {}",
            c.id,
            c.problems.join(", ")
        );
    }
    Ok(())
}

pub fn inspect(
    root: &Path,
    files: &[String],
    options: &legion_protocol::cycle::Options,
    execute: bool,
) -> Result<(Plan, Option<Result<String>>)> {
    let (base, omitted) = files::snapshot_report(root)?;
    let mut plan = plan(
        &base,
        files,
        &Options::try_from(options)?,
        Some((root, None)),
    )?;
    if omitted > 0
        && let Some(first) = plan.first_mut()
    {
        first
            .warnings
            .push(format!("Enlaces fuera de la copia omitidos · {omitted}"));
    }
    let result = execute.then(|| {
        ready(&plan)?;
        let lab = Lab::for_plan(&base, root, &plan)?;
        lab.preflight(&plan)?;
        lab.verify(&plan)
    });
    Ok((plan, result))
}
#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Sources {
        Sources::from([
            ("backend/pyproject.toml".into(), String::new()),
            ("backend/src/code.py".into(), "private_text".into()),
            ("client/package.json".into(), "{}".into()),
            ("client/src/index.js".into(), "secret_text".into()),
            ("core/Cargo.toml".into(), String::new()),
            ("core/Cargo.lock".into(), String::new()),
            ("core/src/lib.rs".into(), String::new()),
            (
                ".daedalus/legion.json".into(),
                r#"{"depends":{"node:client":["python:backend"],"python:backend":["rust:core"]}}"#
                    .into(),
            ),
        ])
    }
    #[test]
    fn transitive_selection_and_unowned_sources() {
        let mut base = sample();
        for (name, n) in [
            ("client/src/index.js", 1),
            ("backend/src/code.py", 2),
            ("core/src/lib.rs", 3),
        ] {
            assert_eq!(
                plan(&base, &[name.into()], &Options::default(), None)
                    .unwrap()
                    .len(),
                n
            );
        }
        base.insert("unowned.py".into(), String::new());
        assert!(plan(&base, &["unowned.py".into()], &Options::default(), None).is_err());
    }
    #[test]
    fn assistant_cannot_supply_commands_or_drop_tests() {
        let base = sample();
        let mut p = plan(&base, &[], &Options::default(), None).unwrap();
        let before = p.clone();
        for answer in ["[99]", "[\"sh\"]", "[-1]", "{}"] {
            assert!(advise(&mut p, &base, |_| Ok(answer.into())).is_err());
        }
        advise(&mut p, &base, |prompt| {
            assert!(
                !prompt.contains("backend")
                    && !prompt.contains("private_text")
                    && !prompt.contains("client/")
            );
            Ok("[0,1,2]".into())
        })
        .unwrap();
        for (old, new) in before.iter().zip(p) {
            assert!(new.commands.starts_with(&old.commands));
            assert_eq!(new.commands.len(), old.commands.len() + 1);
        }
    }
    #[test]
    fn manual_commands_are_classified_within_their_component() {
        let mut base = sample();
        let options = Options {
            verification: Method::Manual,
            advisor: None,
        };
        base.insert(".daedalus/legion.json".into(),serde_json::json!({"verification":{
            "python:backend":{"commands":[["python3","-B","-m","unittest","discover"],["python3","other.py","unittest"],["node","--test"]]},
            "node:client":{"commands":[["node","--check","src/index.js"],["node","--test"]]},
            "rust:core":{"commands":[["cargo","build","--bin","test"],["cargo","test","--workspace"]]}
        }}).to_string());
        let plan = plan(&base, &[], &options, None).unwrap();
        let by_id = |id: &str| plan.iter().find(|c| c.id == id).unwrap();
        assert_eq!(
            by_id("python:backend").checks,
            [Check::Unittest, Check::Unknown, Check::Unknown]
        );
        assert_eq!(by_id("python:backend").warnings.len(), 2);
        assert!(by_id("python:backend").warnings[0].contains("#2"));
        assert_eq!(
            by_id("node:client").checks,
            [Check::Auxiliary, Check::NodeTest]
        );
        assert_eq!(
            by_id("rust:core").checks,
            [Check::Auxiliary, Check::CargoTest]
        );
    }

    #[test]
    fn unidentified_and_missing_tools_do_not_pass() {
        let mut base = sample();
        base.insert("app/pom.xml".into(), String::new());
        assert!(ready(&plan(&base, &[], &Options::default(), None).unwrap()).is_err());
        let opt = Options {
            verification: Method::Manual,
            advisor: None,
        };
        for tool in ["definitely-absent-legion-090", "sh", "../node"] {
            base.insert(
                ".daedalus/legion.json".into(),
                serde_json::json!({"verification":{"node:client":{"commands":[[tool,"test"]]}}})
                    .to_string(),
            );
            assert!(
                plan(&base, &["client/src/index.js".into()], &opt, None)
                    .and_then(|p| ready(&p))
                    .is_err()
            );
        }
    }
    #[test]
    fn node_keeps_configured_steps_with_native_tests() {
        let mut base = sample();
        base.insert(
            "client/package.json".into(),
            r#"{"scripts":{"build":"tsc","lint":"eslint .","test":"node --test"}}"#.into(),
        );
        let plan = plan(
            &base,
            &["client/src/index.js".into()],
            &Options::default(),
            None,
        )
        .unwrap();
        assert_eq!(
            plan[0].commands,
            commands(&[
                "npm --offline --ignore-scripts run build",
                "npm --offline --ignore-scripts run lint",
                "node --test --test-reporter=tap"
            ])
        );
    }
    #[test]
    fn swift_layout_requires_complete_coverage() {
        let mut base = Sources::from([
            (
                "app/legion-swift.json".into(),
                r#"{"targets":[["App"]],"tests":["Tests"]}"#.into(),
            ),
            ("app/App/main.swift".into(), String::new()),
            ("app/Tests/Check.swift".into(), String::new()),
        ]);
        assert_eq!(
            swift_commands("app", &base).unwrap(),
            commands(&[
                "swiftc -typecheck ./App/main.swift",
                "swiftc -parse-as-library ./Tests/Check.swift",
            ])
        );
        base.insert("app/uncovered.swift".into(), String::new());
        assert!(swift_commands("app", &base).is_err());
    }
    #[test]
    fn typescript_needs_a_lock_and_real_test_evidence() {
        let base = Sources::from([
            (
                "package.json".into(),
                r#"{"scripts":{"check":"tsc --noEmit"}}"#.into(),
            ),
            ("tsconfig.json".into(), "{}".into()),
            ("src/app.ts".into(), String::new()),
        ]);
        let steps = plan(&base, &[], &Options::default(), None).unwrap();
        assert!(steps[0].problems.iter().any(|s| s.contains("package-lock")));
        assert!(matches!(steps[0].checks[0], Check::Auxiliary));
        assert!(ready(&steps).is_err());
    }
    #[test]
    fn protects_tests_and_manifests() {
        for name in [
            "ui/src/foo.test.ts",
            "app/test_main.py",
            "app/tests/x.py",
            "x/main_test.go",
            "x/package.json",
            "src/../file.js",
        ] {
            let base = Sources::from([(name.into(), String::new())]);
            assert!(files::scope(&base, &[name.into()], true).is_err());
        }
    }
}
