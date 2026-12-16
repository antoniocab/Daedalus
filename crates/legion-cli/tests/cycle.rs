#![cfg(target_os = "macos")]
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

const FAKE: &str = r####"#!/usr/bin/python3
import json,sys,pathlib
root=pathlib.Path(__file__).parent
msg=sys.stdin.read()
def emit(x): print(json.dumps(x))
def assistant(model,blocks,parent=None):
 emit(dict(type='assistant',parent_tool_use_id=parent,message=dict(model=model,content=blocks)))
def answer(reply):
 assistant('claude-opus-5-5',[dict(type='text',text=reply)])
 emit(dict(type='result',is_error=False,subtype='success',result=reply))
def count(name):
 p=root/name
 i=int(p.read_text())+1 if p.exists() else 1
 p.write_text(str(i))
 return i
if '--agents' in sys.argv:
 n=count('drafts')
 assert sys.argv[sys.argv.index('--effort')+1]=='high'
 assert json.loads(sys.argv[sys.argv.index('--agents')+1])['legion-executor']['effort']=='medium'
 if n==2: assert 'Validación fallida' in msg
 if n==3: assert 'Mejora los nombres' in msg
 assistant('claude-opus-5-5',[dict(type='tool_use',id='route',name='Agent',input=dict(subagent_type='legion-executor'))])
 expr="variable_ausente" if n==1 else 'format!("{m:02}:{s:02}",m=segundos/60,s=segundos%60)'
 if n>=2:
  expr='let horas=segundos/3600; let m=segundos/60%60; let s=segundos%60; if horas>0{format!("{horas:02}:{m:02}:{s:02}")}else{format!("{m:02}:{s:02}")}'
 if n>=3: expr=expr.replace("horas","hours")
 edits=[dict(file="src/lib.rs",before="Tiempo: ",after="Duración · "),dict(file="src/reloj.rs",before='format!("{}:{}", segundos / 60, segundos % 60)',after=expr)]
 assistant('claude-sonnet-5-5',[dict(type='text',text=json.dumps(edits))],'route')
 answer('Plan de prueba')
else:
 assert 'pruebas superadas' in msg
 n=count('reviews')
 answer(json.dumps(dict(approved=n>1,review='Mejora los nombres' if n==1 else 'Conforme')))
"####;

fn cli(dir: &Path, args: &[&str], ok: bool) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_legion"))
        .env("PATH", dir)
        .arg("--project")
        .arg(dir)
        .arg("--db")
        .arg(dir.join("test.sqlite3"))
        .args(args)
        .output()
        .unwrap();
    let result = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.success(), ok, "{args:?}\n{result}");
    result
}

#[test]
#[ignore = "requiere poder crear el sandbox de macOS, Python 3, Cargo y Git. Sin red ni modelos"]
fn autonomous_retry_review_and_approval() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    // Keep an independent broken fixture even after the demo patch is approved.
    fs::create_dir(root.join("src")).unwrap();
    fs::create_dir(root.join("tests")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        include_str!("../../../piloto/ciclo/Cargo.toml"),
    )
    .unwrap();
    fs::write(
        root.join("Cargo.lock"),
        include_str!("../../../piloto/ciclo/Cargo.lock"),
    )
    .unwrap();
    fs::write(
        root.join("tests/reloj.rs"),
        include_str!("../../../piloto/ciclo/tests/reloj.rs"),
    )
    .unwrap();
    fs::write(
        root.join("src/reloj.rs"),
        r#"pub fn duracion(segundos: u64) -> String {
    format!("{}:{}", segundos / 60, segundos % 60)
}
"#,
    )
    .unwrap();
    fs::write(
        root.join("src/lib.rs"),
        r#"mod reloj;

pub fn resumen(segundos: u64) -> String {
    format!("Tiempo: {}", reloj::duracion(segundos))
}
"#,
    )
    .unwrap();
    fs::write(root.join("claude"), FAKE).unwrap();
    fs::set_permissions(root.join("claude"), fs::Permissions::from_mode(0o700)).unwrap();
    cli(
        root,
        &[
            "mode",
            "direct",
            "claude",
            "--model",
            "opus",
            "--executor",
            "sonnet",
        ],
        true,
    );
    cli(
        root,
        &["effort", "auto", "--executor-levels", "low,low,medium"],
        true,
    );
    let args = [
        "cycle",
        "run",
        "Analiza el error, corrige el reloj y verifica las pruebas",
        "--key",
        "case1",
        "--file",
        "src/lib.rs",
        "--file",
        "src/reloj.rs",
        "--context",
        "tests/reloj.rs",
    ];
    let result = cli(root, &args, true);
    assert!(result.contains("intento 3"), "{result}");
    let show = cli(root, &["cycle", "show", "1"], true);
    let token = show
        .split("cycle approve 1 ")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap();
    let apply = ["cycle", "approve", "1", token];
    assert!(cli(root, &args, true).contains("sin repetir"));
    assert_eq!(fs::read_to_string(root.join("drafts")).unwrap(), "3");
    assert_eq!(fs::read_to_string(root.join("reviews")).unwrap(), "2");
    let file = root.join("src/lib.rs");
    let original = fs::read_to_string(&file).unwrap();
    assert!(original.contains("Tiempo: "));
    cli(root, &["cycle", "approve", "1", "wrong"], false);
    fs::write(&file, format!("{original}\n")).unwrap();
    assert!(cli(root, &apply, false).contains("base cambió"));
    fs::write(&file, original).unwrap();
    cli(root, &apply, true);
    assert!(fs::read_to_string(file).unwrap().contains("Duración · "));
    assert!(
        fs::read_to_string(root.join("src/reloj.rs"))
            .unwrap()
            .contains("hours")
    );
    cli(root, &apply, false);
    cli(root, &["cycle", "reject", "1"], false);
}

#[test]
#[ignore = "Sandbox macOS y Python 3, con ambas CLI simuladas"]
fn mixed_cycle_uses_opencode_twice_and_sonnet_once() {
    mixed("claude", "sonnet", false);
}

#[test]
#[ignore = "Sandbox macOS y Python 3, con ambas CLI simuladas"]
fn mixed_cycle_uses_opencode_twice_and_codex_once() {
    mixed("codex", "gpt-6-luna", false);
}

#[test]
#[ignore = "Sandbox macOS y Python 3, con ambas CLI simuladas"]
fn codex_stops_before_review_on_clippy_warning() {
    mixed("codex", "gpt-6-luna", true);
}

fn mixed(worker: &str, model: &str, lint: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        include_str!("../../../piloto/ciclo/Cargo.toml"),
    )
    .unwrap();
    fs::write(
        root.join("Cargo.lock"),
        include_str!("../../../piloto/ciclo/Cargo.lock"),
    )
    .unwrap();
    let source = "pub fn value() -> u8 { 1 }\n#[test] fn check() { assert_eq!(value(), 2); }\n";
    fs::write(root.join("src/lib.rs"), source).unwrap();
    if lint {
        fs::write(root.join("lint"), "").unwrap();
    }
    for name in [worker, "opencode"] {
        let path = root.join(name);
        fs::write(&path,r###"#!/usr/bin/python3
import sys,json,pathlib
exe=pathlib.Path(__file__)
msg=sys.stdin.read()
assert ("memoria_sintetica" in msg) == (exe.parent/"codex").exists()
model=sys.argv[sys.argv.index('--model')+1]
with (exe.parent/'calls').open('a') as log: print(model,file=log)
if exe.name=='opencode':
 assert model=='opencode/test-free'
 if 'revisor final' in msg:
  assert 'prueba superada' in msg and 'diff --git' in msg
  data=dict(approved=True,review='Correcto')
 else:
  data=dict(worker='codex' if (exe.parent/'codex').exists() else 'claude',task='Cambia el valor al esperado')
 print(json.dumps(dict(type='text',part=dict(text=json.dumps(data)))))
elif exe.name=='codex':
 assert model=='gpt-6-luna' and 'Cambia el valor al esperado' in msg
 assert '--ephemeral' in sys.argv and '--ignore-user-config' in sys.argv
 assert sys.argv[sys.argv.index('--sandbox')+1]=='read-only'
 assert 'model_reasoning_effort="low"' in sys.argv
 assert '-D warnings' in msg
 change='{ 2 + 0 }' if (exe.parent/'lint').exists() else '{ 2 }'
 pathlib.Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text(json.dumps([dict(file='src/lib.rs',before='{ 1 }',after=change)]))
else:
 assert model=='sonnet' and 'Cambia el valor al esperado' in msg and '--agents' not in sys.argv
 reply=json.dumps([dict(file='src/lib.rs',before='{ 1 }',after='{ 2 }')])
 print(json.dumps(dict(type='assistant',message=dict(model='claude-sonnet-5-5',content=[dict(type='text',text=reply)]))))
 print(json.dumps(dict(type='result',is_error=False,subtype='success',result=reply)))
"###).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    cli(
        root,
        &["effort", "manual", "--executor-effort", "low"],
        true,
    );
    let mut args = vec![
        "cycle",
        "run",
        "Corrige el valor",
        "--key",
        "mixed",
        "--file",
        "src/lib.rs",
        "--coordinator-model",
        "opencode/test-free",
        "--worker-model",
        model,
        "--attempts",
        "1",
    ];
    cli(
        root,
        &["remember", "demo", "decision", "memoria_sintetica"],
        true,
    );
    if worker == "codex" {
        args.extend(["--worker", worker, "--recall", "demo"]);
    }
    cli(
        root,
        &[
            "mode",
            "team",
            "--coordinator",
            "opencode",
            "--worker",
            "antigravity",
        ],
        true,
    );
    cli(root, &args, false);
    assert!(!root.join("calls").exists());
    cli(
        root,
        &[
            "mode",
            "team",
            "--coordinator",
            "opencode",
            "--worker",
            worker,
        ],
        true,
    );
    if lint {
        let result = cli(root, &args, false);
        assert!(
            result.contains("cargo clippy") && !result.contains("cycle approve"),
            "{result}"
        );
        assert_eq!(
            fs::read_to_string(root.join("calls")).unwrap(),
            format!("opencode/test-free\n{model}\n")
        );
        assert_eq!(fs::read_to_string(root.join("src/lib.rs")).unwrap(), source);
        return;
    }
    assert!(cli(root, &args, true).contains("cycle approve"));
    assert!(cli(root, &args, true).contains("sin repetir"));
    assert_eq!(
        fs::read_to_string(root.join("calls")).unwrap(),
        format!("opencode/test-free\n{model}\nopencode/test-free\n")
    );
    assert_eq!(fs::read_to_string(root.join("src/lib.rs")).unwrap(), source);
}
