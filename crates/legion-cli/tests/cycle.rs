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
    fixture(root);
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
        if lint {
            args.extend(["--worker", worker]);
        }
        args.extend(["--recall", "demo"]);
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

fn fixture(root: &Path) {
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
}

mod hosted {
    mod budget;
    mod comparison;
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Child, Stdio},
        thread,
        time::{Duration, Instant},
    };

    #[derive(PartialEq)]
    enum Scenario {
        RetryChild,
        TwoCauses,
        ChildTimeout,
        GoalTimeout,
        Cancel,
        Resume,
        MemoryResume,
        MemoryChanged,
        ClockExhausted,
        Auto,
        Budget,
    }
    fn branching(case: Scenario) {
        let timed = matches!(case, Scenario::ChildTimeout | Scenario::GoalTimeout);
        let cancel = case == Scenario::Cancel;
        let memory = matches!(case, Scenario::MemoryResume | Scenario::MemoryChanged);
        let resume = memory || matches!(case, Scenario::Resume | Scenario::ClockExhausted);
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let root = dir.path();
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
        let original = if case == Scenario::TwoCauses {
            fs::write(root.join("causes"), "").unwrap();
            "mod b; pub fn value()->u8 { b::value() + 1 }\n#[test] fn check(){ assert_eq!(value()-b::value(),4,\"first cause\"); assert_eq!(b::value(),5,\"second cause\"); }\n"
        } else {
            "mod b; pub fn value()->u8 { b::value() + 1 }\n#[test] fn check(){ assert_eq!(value(),7); }\n"
        };
        if case == Scenario::RetryChild {
            fs::write(root.join("retry-child"), "").unwrap();
        }
        fs::write(root.join("src/lib.rs"), original).unwrap();
        fs::write(root.join("src/b.rs"), "pub fn value()->u8 { 1 }\n").unwrap();
        for name in ["opencode", "codex", "claude"] {
            let path = root.join(name);
            fs::write(&path,r###"#!/usr/bin/python3
import sys,pathlib,json,time,os
exe=pathlib.Path(__file__)
root=exe.parent
msg=sys.stdin.read()
def record(label):
 with (root/'calls').open('a') as f:print(label,file=f)
if exe.name=='opencode':
 if (root/'expect-memory').exists():assert 'memoria_sintetica' in msg
 if 'Planifica sin herramientas' in msg:
  record('plan')
  if (root/'slow-plan').exists():time.sleep(1.3)
  reply=dict(reason='independientes',tasks=[
   dict(task='one',files=['src/lib.rs'],after=[],slot=0),
   dict(task='two',files=['src/b.rs'],after=[],slot=1),
   dict(task='three',files=['src/lib.rs'],after=[0,1],slot=0)])
 elif 'Diagnostica el fallo' in msg:
  assert (root/'causes').exists()
  assert 'ONLY_CONTEXT' in msg and 'memoria_sintetica' in msg
  record('diagnose')
  reply=dict(task_id=2 if 'first cause' in json.loads(msg.splitlines()[-1])['diagnostico'] else 1,instruction='fix')
 else:
  assert 'diff --git' in msg and 'prueba superada' in msg
  record('review')
  reply=dict(approved=True,review='ok')
 print(json.dumps(dict(type='text',part=dict(text=json.dumps(reply)))))
else:
 data=json.loads(msg.split('\n',1)[1])
 name=data['encargo']
 record(name)
 if (root/'causes').exists():
  inputs=data.pop('solo_lectura')
  assert 'memoria_sintetica' in str(inputs['antecedentes_sin_autoridad'])
  assert 'ONLY_CONTEXT' in inputs['contexto']['src/context.rs']
  deps=inputs['dependencias']
  if name=='three':assert list(deps)==['src/b.rs'] and '{ 4 }' in deps['src/b.rs']
  else:assert not deps
 else:assert 'memoria_sintetica' not in msg
 assert len(data['editables'])==1 and set(data)-{'correccion'}=={'editables','encargo'}
 if name!='three':
  if (root/'descendants').exists():
   import subprocess
   child=subprocess.Popen(['/bin/sleep','30'])
   (root/(name+'-child')).write_text(str(child.pid))
  (root/name).write_text(str(os.getpid()))
  for i in range(300):
   if (root/'one').exists() and (root/'two').exists() and (root/'go').exists():break
   time.sleep(.04)
  else:raise Exception('not parallel')
 if name=='three' and 'correccion' not in data:assert '+ 2' in data['editables']['src/lib.rs']
 a,b={'one':('+ 1','+ 2'),'two':('{ 1 }','{ 4 }'),'three':('+ 2','+ 3')}[name]
 if 'correccion' in data:
  a,b={'three':('+ 3','+ 4'),'two':('{ 4 }','{ 5 }')}[name]
 if name=='one' and (root/'retry-child').exists():
  if 'Repite solo' not in msg:a='missing fragment'
 answer=json.dumps([dict(file=next(iter(data['editables'])),before=a,after=b)])
 if exe.name=='codex':
  pathlib.Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text(answer)
 else:
  print(json.dumps(dict(type='assistant',message=dict(model='claude-sonnet-5-5',content=[dict(type='text',text=answer)]))))
  print(json.dumps(dict(type='result',is_error=False,subtype='success',result=answer)))
"###).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        cli(
            root,
            &[
                "mode",
                "team",
                "--coordinator",
                "opencode",
                "--worker",
                "codex",
                "--worker",
                "claude",
            ],
            true,
        );
        let mut args = vec![
            if matches!(
                case,
                Scenario::GoalTimeout | Scenario::RetryChild | Scenario::TwoCauses
            ) {
                "/goal"
            } else {
                "run"
            },
            "Corrige ambas funciones",
            "--file",
            "src/lib.rs",
            "--file",
            "src/b.rs",
            "--key",
            "branches",
            "--coordinator-model",
            "opencode-go/test",
            "--worker",
            "codex",
            "--worker-model",
            "test",
            "--agent",
            "claude/sonnet",
            "--call-budget",
            match case {
                Scenario::Budget => "4",
                Scenario::RetryChild => "6",
                Scenario::TwoCauses => "9",
                _ => "5",
            },
        ];
        if case == Scenario::TwoCauses {
            fs::write(root.join("src/context.rs"), "// ONLY_CONTEXT").unwrap();
            args.extend(["--context", "src/context.rs", "--share-inputs"]);
        }
        if memory || case == Scenario::TwoCauses {
            cli(
                root,
                &["remember", "legiontest", "decision", "memoria_sintetica"],
                true,
            );
            fs::write(root.join("expect-memory"), "").unwrap();
            cli(root, &["remember", "beta", "decision", "otro"], true);
            args.extend(["--recall", "legiontest beta"]);
        }
        if case == Scenario::ChildTimeout {
            args.extend(["--time-budget", "15", "--subtask-timeout", "1"]);
        }
        if case == Scenario::GoalTimeout {
            fs::write(root.join("slow-plan"), "").unwrap();
            args.extend(["--time-budget", "4"]);
        }
        if cancel || timed {
            fs::write(root.join("descendants"), "").unwrap();
        }
        let h = host(root, &["run"; 7]);
        if !matches!(
            case,
            Scenario::GoalTimeout | Scenario::RetryChild | Scenario::TwoCauses
        ) {
            call(root, &h.1[0], &args, false);
        }
        assert!(!root.join("calls").exists());
        call(
            root,
            &h.1[1],
            &[
                "policy",
                if resume || case == Scenario::GoalTimeout {
                    "propose"
                } else {
                    "auto"
                },
            ],
            true,
        );
        call(root, &h.1[2], &args, true);
        if case == Scenario::Budget {
            wait(|| history(root).as_array().unwrap().last().unwrap()["state"] == "failed");
            assert!(history(root).to_string().contains("Presupuesto"));
            assert_eq!(fs::read_to_string(root.join("calls")).unwrap(), "plan\n");
            return;
        }
        let paused = || {
            wait(|| {
                let ev = history(root);
                let state = &ev.as_array().unwrap().last().unwrap()["state"];
                assert_ne!(state, "failed", "{ev}");
                state == "paused"
            })
        };
        let h = if case == Scenario::GoalTimeout {
            paused();
            drop(h);
            // More than the entire budget passes offline. Only the running
            // segment must count on restart.
            thread::sleep(Duration::from_millis(4100));
            let h = host(root, &["run"; 7]);
            call(root, &h.1[0], &["/goal", "resume", "1"], true);
            h
        } else {
            h
        };
        if resume {
            paused();
            assert_eq!(fs::read_to_string(root.join("calls")).unwrap(), "plan\n");
            if matches!(case, Scenario::MemoryChanged | Scenario::ClockExhausted) {
                drop(h);
                let mut store = legion::Store::open(&root.join("test.sqlite3"), root).unwrap();
                if memory {
                    store
                        .remember("legiontest", "additional", "newfact")
                        .unwrap();
                } else {
                    store.set_cycle_charge(1, 3_600_000).unwrap();
                }
                drop(store);
                let h = host(root, &["run"]);
                let reply = call(root, &h.1[0], &["continue", "1"], false);
                assert!(
                    reply.contains(if memory {
                        "memory_conflict"
                    } else {
                        "clock_start_failed"
                    }),
                    "{reply}"
                );
                let ev = history(root);
                let last = ev.as_array().unwrap().last().unwrap();
                assert_eq!(
                    last["state"],
                    if memory { "paused" } else { "failed" },
                    "{ev}"
                );
                assert_eq!(fs::read_to_string(root.join("calls")).unwrap(), "plan\n");
                return;
            }
            call(root, &h.1[3], &["continue", "1"], true);
        }
        wait(|| {
            let ev = history(root);
            assert_ne!(
                ev.as_array().unwrap().last().unwrap()["state"],
                "failed",
                "{ev}"
            );
            root.join("one").exists() && root.join("two").exists()
        });
        if cancel || timed {
            if timed {
                wait(|| history(root).as_array().unwrap().last().unwrap()["state"] == "failed");
                let ev = history(root);
                let reason = ev.as_array().unwrap().last().unwrap()["detail"]
                    .as_str()
                    .unwrap();
                if case == Scenario::GoalTimeout {
                    assert!(reason.contains("Presupuesto de tiempo agotado"), "{ev}");
                    let starts: Vec<_> = ev
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(|e| e["detail"].as_str()?.strip_prefix("Tiempo activo · "))
                        .collect();
                    assert_eq!(starts.len(), 2);
                    let used = starts[1]
                        .split_whitespace()
                        .next()
                        .unwrap()
                        .parse::<u64>()
                        .unwrap();
                    assert!((1300..4000).contains(&used), "{ev}");
                } else {
                    assert!(reason.contains("Tiempo de subagentes agotado"), "{ev}");
                }
                assert!(call(root, &h.1[6], &args, true).contains("true"));
                let calls = fs::read_to_string(root.join("calls")).unwrap();
                assert_eq!(calls.lines().count(), 3, "{calls}");
                assert_eq!(
                    fs::read_to_string(root.join("src/lib.rs")).unwrap(),
                    original
                );
            } else {
                call(root, &h.1[4], &["cancel", "1"], true);
            }
            for name in ["one", "two", "one-child", "two-child"] {
                let pid = fs::read_to_string(root.join(name)).unwrap();
                wait(|| {
                    !Command::new("/bin/kill")
                        .args(["-0", &pid])
                        .output()
                        .unwrap()
                        .status
                        .success()
                });
            }
            assert_eq!(
                history(root).as_array().unwrap().last().unwrap()["state"],
                if timed { "failed" } else { "cancelled" }
            );
            return;
        }
        let h = if resume {
            call(root, &h.1[4], &["pause", "1"], true);
            fs::write(root.join("go"), "").unwrap();
            paused();
            drop(h);
            if case == Scenario::MemoryResume {
                let neighbor = tempfile::tempdir().unwrap();
                let mut other =
                    legion::Store::open(&root.join("test.sqlite3"), neighbor.path()).unwrap();
                for n in 0..6 {
                    other.remember("beta", "decision", &n.to_string()).unwrap();
                }
            }
            let h = host(root, &["run"; 3]);
            call(root, &h.1[0], &["continue", "1"], true);
            call(root, &h.1[1], &["continue", "1"], false);
            h
        } else {
            fs::write(root.join("go"), "").unwrap();
            h
        };
        wait(|| {
            let ev = history(root);
            let state = &ev.as_array().unwrap().last().unwrap()["state"];
            assert_ne!(state, "failed", "{ev}");
            state == "review"
        });
        assert!(call(root, h.1.last().unwrap(), &args, true).contains("true"));
        let calls = fs::read_to_string(root.join("calls")).unwrap();
        let mut lines = calls.lines().collect::<Vec<_>>();
        lines[1..3].sort();
        match case {
            Scenario::RetryChild => {
                assert_eq!(lines, ["plan", "one", "two", "one", "three", "review"])
            }
            Scenario::TwoCauses => assert_eq!(
                lines,
                [
                    "plan", "one", "two", "three", "diagnose", "three", "diagnose", "two", "review"
                ]
            ),
            _ => assert_eq!(lines, ["plan", "one", "two", "three", "review"]),
        }
        assert_eq!(
            fs::read_to_string(root.join("src/lib.rs")).unwrap(),
            original
        );
    }
    #[test]
    #[ignore = "Host y tres proveedores simulados en macOS"]
    fn diagnostic_child_retries_without_replaying_sibling() {
        branching(Scenario::RetryChild)
    }
    #[test]
    #[ignore = "Host y tres proveedores simulados en macOS"]
    fn diagnostic_two_causes_same_test() {
        branching(Scenario::TwoCauses)
    }
    #[test]
    #[ignore = "Host y tres proveedores simulados en macOS"]
    fn branches_timeout_stops_both_children() {
        branching(Scenario::ChildTimeout)
    }
    #[test]
    #[ignore = "Host, reloj y agentes simulados en macOS"]
    fn slash_goal_time_survives_restart_without_billing_pause() {
        branching(Scenario::GoalTimeout)
    }
    #[test]
    #[ignore = "Host y tres proveedores simulados en macOS"]
    fn branches_propose_pause_resume_and_review() {
        branching(Scenario::Resume)
    }
    #[test]
    #[ignore = "Host y tres proveedores simulados en macOS"]
    fn branches_auto_cancel_both_children() {
        branching(Scenario::Cancel)
    }
    #[test]
    #[ignore = "Host y tres proveedores simulados en macOS"]
    fn branches_budget_blocks_all_children() {
        branching(Scenario::Budget)
    }
    #[test]
    #[ignore = "Host y tres proveedores simulados en macOS"]
    fn branches_auto_integrates_once() {
        branching(Scenario::Auto)
    }

    #[derive(PartialEq)]
    enum GoalCase {
        InvalidReply,
        NoRetryBudget,
        Recover,
        Stall,
        Crash,
        Review,
        ReviewBudget,
        Repair,
        Budget,
        Scope,
        Repeat,
        Clear,
    }
    fn autonomous_goal(case: GoalCase) {
        verified_goal(case, "auto");
    }

    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn verification_manual_goal_resumes() {
        verified_goal(GoalCase::Recover, "manual");
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn verification_assisted_goal_resumes() {
        verified_goal(GoalCase::Recover, "assisted");
    }

    fn verified_goal(case: GoalCase, verification: &str) {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let root = dir.path();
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
        let original = if case == GoalCase::Recover {
            "pub fn value() -> u8 { 1 }\n#[test] fn check() { std::thread::sleep(std::time::Duration::from_secs(1)); assert_eq!(value(), 3); }\n"
        } else {
            "pub fn value() -> u8 { 1 }\n#[test] fn check() { assert_eq!(value(), 3); }\n"
        };
        fs::write(root.join("src/lib.rs"), original).unwrap();
        fs::write(root.join("src/private.rs"), "// HIDDEN_CONTEXT").unwrap();
        for name in ["opencode", "codex"] {
            let path = root.join(name);
            fs::write(&path,r###"#!/usr/bin/python3
import sys,pathlib,json,time
exe=pathlib.Path(__file__)
root=exe.parent
msg=sys.stdin.read()
def record(label):
 with (root/'calls').open('a') as f:print(label,file=f)
if exe.name=='opencode':
 if 'Planifica sin herramientas' in msg:
  record('plan')
  reply=dict(reason='direct',tasks=[dict(task='fix',files=['src/lib.rs'],after=[],slot=0)])
  if (root/'bad-reply').exists() and 'Corrige el formato del plan' not in msg:reply='bad plan'
  if (root/'assisted').exists():
   assert 'checks' in msg and 'cargo' in msg
   reply['checks']=[0]
 elif 'Diagnostica el fallo' in msg:
  assert 'diagnostico' in msg and ('failed' in msg.lower() or 'remove_export' in msg)
  record('diagnose')
  reply=dict(task_id=0,instruction='fix the value')
  if (root/'bad-reply').exists() and 'Responde solo con el objeto' not in msg:reply='invalid'
 else:
  assert 'diff --git' in msg and 'prueba superada' in msg and '+    3' in msg
  record('review')
  if 'pub use' in json.loads(msg.split('\n',1)[1])['diff'].replace('-pub use',''):reply=dict(approved=False,review='remove_export')
  else:reply=dict(approved=True,review='verified')
 print(json.dumps(dict(type='text',part=dict(text=json.dumps(reply)))))
else:
 assert 'HIDDEN_CONTEXT' not in msg
 data=json.loads(msg.split('\n',1)[1])
 assert set(data['editables'])=={'src/lib.rs'}
 file='src/lib.rs'
 if 'correccion' in data:
  record('repair')
  assert '{ 2 }' in data['editables'][file] or 'pub use' in data['editables'][file]
  if (root/'scope').exists():file='src/private.rs'
  a,b='{ 2 }','{ 3 }'
  if (root/'reject').exists():a,b='pub use value as extra;',''
  if (root/'repeat').exists():b='{ 2 }'
  if (root/'stall').exists():b='{ 4 }'
  if (root/'bad-reply').exists() and 'Repite solo' not in msg:a='missing'
  for _ in range(300):
   if not (root/'hold').exists():break
   time.sleep(.04)
 else:
  record('implement')
  a,b='{ 1 }','{ 2 }'
  if (root/'reject').exists():b='{ 3 } pub use value as extra;'
 pathlib.Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text(json.dumps([dict(file=file,before=a,after=b)]))
"###).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        cli(
            root,
            &[
                "mode",
                "team",
                "--coordinator",
                "opencode",
                "--worker",
                "codex",
            ],
            true,
        );
        let mut args = vec![
            "/goal",
            "Fix value",
            "--key",
            "auto1",
            "--coordinator-model",
            "opencode-go/test",
            "--worker",
            "codex",
            "--worker-model",
            "test",
            "--file",
            "src/lib.rs",
            "--context",
            "src/private.rs",
            "--call-budget",
            if case == GoalCase::InvalidReply {
                "8"
            } else if case == GoalCase::NoRetryBudget {
                "6"
            } else if case == GoalCase::Stall {
                "7"
            } else if case == GoalCase::Budget {
                "4"
            } else if case == GoalCase::Review {
                "6"
            } else {
                "5"
            },
        ];
        args.extend(["--verification", verification]);
        if verification == "manual" {
            fs::create_dir(root.join(".daedalus")).unwrap();
            fs::write(root.join(".daedalus/legion.json"),r#"{"verification":{"rust:.":{"commands":[["cargo","test","--offline","--locked"]]}}}"#).unwrap();
        } else if verification == "assisted" {
            fs::write(root.join("assisted"), "").unwrap();
        }
        if case != GoalCase::Repair && case != GoalCase::Clear {
            args.extend(["--delegation", "auto"])
        }
        match case {
            GoalCase::Review | GoalCase::ReviewBudget => {
                fs::write(root.join("reject"), "").unwrap()
            }
            GoalCase::InvalidReply | GoalCase::NoRetryBudget => {
                fs::write(root.join("bad-reply"), "").unwrap()
            }
            GoalCase::Scope => fs::write(root.join("scope"), "").unwrap(),
            GoalCase::Repeat => fs::write(root.join("repeat"), "").unwrap(),
            GoalCase::Stall => fs::write(root.join("stall"), "").unwrap(),
            GoalCase::Crash | GoalCase::Repair => fs::write(root.join("hold"), "").unwrap(),
            _ => {}
        }
        let h = host(root, &["run"; 4]);
        let calls = || fs::read_to_string(root.join("calls")).unwrap_or_default();
        let until = |expected: &str| {
            wait(|| {
                let ev = history(root);
                let state = &ev.as_array().unwrap().last().unwrap()["state"];
                if expected != "failed" {
                    assert_ne!(state, "failed", "{ev}");
                }
                state == expected
            })
        };
        call(root, "", &args, false);
        assert!(calls().is_empty());
        call(root, &h.1[0], &args, true);
        if case == GoalCase::InvalidReply {
            until("review");
            assert_eq!(
                calls(),
                "plan\nplan\nimplement\ndiagnose\ndiagnose\nrepair\nrepair\nreview\n"
            );
        } else if case == GoalCase::NoRetryBudget {
            until("failed");
            assert_eq!(calls(), "plan\nplan\nimplement\ndiagnose\n");
            assert!(
                history(root)
                    .to_string()
                    .contains("Presupuesto insuficiente")
            );
        } else if case == GoalCase::Recover {
            wait(|| history(root).to_string().contains("verificación 1/"));
            drop(h);
            let h = host(root, &["run"; 2]);
            until("paused");
            assert_eq!(calls(), "plan\nimplement\n");
            call(root, "", &["/goal", "resume", "1"], false);
            call(root, &h.1[0], &["/goal", "resume", "1"], true);
            until("review");
            assert_eq!(calls(), "plan\nimplement\ndiagnose\nrepair\nreview\n");
        } else if matches!(case, GoalCase::Crash | GoalCase::Stall) {
            if case == GoalCase::Crash {
                wait(|| calls().ends_with("repair\n"));
            } else {
                until("paused");
            }
            drop(h);
            let h = host(root, &["run"; 2]);
            until("paused");
            let ev = history(root).to_string();
            assert!(
                ev.contains(if case == GoalCase::Crash {
                    "Envío incierto"
                } else {
                    "sin progreso"
                }),
                "{ev}"
            );
            call(root, &h.1[0], &["/goal", "resume", "1"], false);
            call(root, &h.1[1], &["/goal", "clear", "1"], true);
            until("cancelled");
            assert_eq!(calls(), "plan\nimplement\ndiagnose\nrepair\n");
        } else if matches!(case, GoalCase::Repair | GoalCase::Clear) {
            until("paused");
            assert_eq!(calls(), "plan\n");
            assert!(call(root, "", &["/goal", "status", "1"], true).contains("src/lib.rs"));
            if case == GoalCase::Clear {
                call(root, &h.1[1], &["/goal", "clear", "1"], true);
                until("cancelled");
                assert_eq!(calls(), "plan\n");
                return;
            }
            call(root, &h.1[1], &["/goal", "resume", "1"], true);
            wait(|| {
                let ev = history(root);
                assert_ne!(
                    ev.as_array().unwrap().last().unwrap()["state"],
                    "failed",
                    "{ev}"
                );
                calls().ends_with("repair\n")
            });
            call(root, &h.1[2], &["/goal", "pause", "1"], true);
            fs::remove_file(root.join("hold")).unwrap();
            until("paused");
            drop(h);
            let h = host(root, &["run"; 3]);
            fs::write(root.join("src/lib.rs"), "// changed").unwrap();
            call(root, &h.1[0], &["/goal", "resume", "1"], false);
            fs::write(root.join("src/lib.rs"), original).unwrap();
            call(root, &h.1[1], &["/goal", "resume", "1"], true);
            until("review");
            assert!(call(root, "", &["/goal", "show", "1"], true).contains("intento 2"));
            assert!(call(root, &h.1[2], &args, true).contains("true"));
            assert_eq!(calls(), "plan\nimplement\ndiagnose\nrepair\nreview\n");
        } else if case == GoalCase::Review {
            until("review");
            assert_eq!(
                calls(),
                "plan\nimplement\nreview\ndiagnose\nrepair\nreview\n"
            );
            let receipt = call(root, "", &["/goal", "show", "1"], true);
            assert!(receipt.contains("intento 2") && !receipt.contains("pub use"));
        } else if case == GoalCase::ReviewBudget {
            until("failed");
            assert_eq!(calls(), "plan\nimplement\nreview\n");
            assert!(
                history(root)
                    .to_string()
                    .contains("Presupuesto insuficiente")
            );
        } else {
            until("failed");
            let ev = history(root).to_string();
            if case == GoalCase::Budget {
                assert!(ev.contains("Presupuesto insuficiente"), "{ev}");
                assert_eq!(calls(), "plan\nimplement\n");
            } else {
                assert!(
                    ev.contains(if case == GoalCase::Scope {
                        "fuera del alcance"
                    } else {
                        "No hay cambios"
                    }),
                    "{ev}"
                );
                assert_eq!(calls(), "plan\nimplement\ndiagnose\nrepair\n");
            }
        }
        assert_eq!(
            fs::read_to_string(root.join("src/lib.rs")).unwrap(),
            original
        );
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn diagnostic_retries_malformed_step_only() {
        autonomous_goal(GoalCase::InvalidReply)
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn diagnostic_reserves_final_review_before_retry() {
        autonomous_goal(GoalCase::NoRetryBudget)
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn slash_goal_recovers_local_check_without_replaying_children() {
        autonomous_goal(GoalCase::Recover)
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn slash_goal_crash_never_replays_repair() {
        autonomous_goal(GoalCase::Crash)
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn slash_goal_stalls_on_same_test_with_different_edits() {
        autonomous_goal(GoalCase::Stall)
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn slash_goal_repairs_rejected_diff() {
        autonomous_goal(GoalCase::Review)
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn slash_goal_counts_rejected_review() {
        autonomous_goal(GoalCase::ReviewBudget)
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn slash_goal_repairs_restarts_reviews_once() {
        autonomous_goal(GoalCase::Repair)
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn slash_goal_reserves_review() {
        autonomous_goal(GoalCase::Budget)
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn slash_goal_fences_repairs() {
        autonomous_goal(GoalCase::Scope)
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn slash_goal_stops_no_change() {
        autonomous_goal(GoalCase::Repeat)
    }
    #[test]
    #[ignore = "Host y CLI simuladas en macOS"]
    fn slash_goal_clear_preserves_history() {
        autonomous_goal(GoalCase::Clear)
    }

    #[test]
    #[ignore = "Unix host with disposable project and permission"]
    fn restored_policy_requires_a_new_grant() {
        let temp = tempfile::tempdir_in("/tmp").unwrap();
        let root = temp.path();
        let source = tempfile::tempdir().unwrap();
        let original = legion::Store::open(Path::new(":memory:"), source.path()).unwrap();
        original.set_delegation_policy("auto").unwrap();
        let data = original.export(false).unwrap().pop().unwrap().1;
        let db = root.join("test.sqlite3");
        let mut catalog = legion::Store::open_catalog(&db).unwrap();
        assert!(
            catalog
                .import_into(Some(root), &data, "fixture", false, || Ok(()))
                .unwrap()
        );
        drop(catalog);
        let policy = || {
            legion::Store::open(&db, root)
                .unwrap()
                .delegation_policy()
                .unwrap()
        };
        assert_eq!(policy(), "manual");
        let h = host(root, &["run"]);
        let args = ["policy", "auto"];
        call(root, "", &args, false);
        let oversized = format!("{}{}", h.1[0], " ".repeat(64));
        assert!(call(root, &oversized, &args, false).contains("permission_denied"));
        drop(h);
        assert_eq!(policy(), "manual");
        let h = host(root, &["run"]);
        call(root, &h.1[0], &args, true);
        call(root, &h.1[0], &["policy", "adaptive"], false);
        drop(h);
        assert_eq!(policy(), "auto");
        let mut catalog = legion::Store::open_catalog(&db).unwrap();
        assert!(
            !catalog
                .import_into(Some(root), &data, "fixture", false, || Ok(()))
                .unwrap()
        );
        drop(catalog);
        assert_eq!(policy(), "auto");
    }

    struct Host(Child, Vec<String>);
    impl Drop for Host {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    fn host(root: &Path, grants: &[&str]) -> Host {
        let host_path = Path::new(env!("CARGO_BIN_EXE_legion")).with_file_name("legion-host");
        launch_host(root, grants, &host_path)
    }
    fn launch_host(root: &Path, grants: &[&str], path: &Path) -> Host {
        let mut cmd = Command::new(path);
        cmd.arg("--profile")
            .arg(root.join("ipc"))
            .arg("--db")
            .arg(root.join("test.sqlite3"))
            .env("PATH", root)
            .stdout(Stdio::piped());
        for g in grants {
            cmd.args(["--issue-cycle", g]);
        }
        let mut child = cmd.spawn().unwrap();
        let proofs = BufReader::new(child.stdout.take().unwrap())
            .lines()
            .take(grants.len())
            .map(Result::unwrap)
            .collect::<Vec<_>>();
        assert_eq!(proofs.len(), grants.len());
        Host(child, proofs)
    }
    fn call(root: &Path, proof: &str, args: &[&str], ok: bool) -> String {
        let mut c = Command::new(env!("CARGO_BIN_EXE_legion"))
            .arg("--db")
            .arg(root.join("test.sqlite3"))
            .arg("--project")
            .arg(root)
            .arg("--host-profile")
            .arg(root.join("ipc"))
            .args((args[0] != "/goal").then_some("cycle"))
            .args(args)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        if !proof.is_empty() {
            writeln!(c.stdin.take().unwrap(), "{proof}").unwrap();
        }
        let out = c.wait_with_output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.success(), ok, "{args:?} {text}");
        text
    }
    #[test]
    #[ignore = "Host y agentes simulados en macOS"]
    fn d243_resume_recovers_memory() {
        branching(Scenario::MemoryResume)
    }
    #[test]
    #[ignore = "Host y agentes simulados en macOS"]
    fn d243_changed_memory_stays_paused() {
        branching(Scenario::MemoryChanged)
    }
    #[test]
    #[ignore = "Host y agentes simulados en macOS"]
    fn d243_clock_on_continue() {
        branching(Scenario::ClockExhausted)
    }
    #[test]
    #[ignore = "Host y agentes simulados en macOS"]
    fn d243_clock_on_switch() {
        relay_case(true, false, true)
    }
    #[test]
    #[ignore = "Host y agentes simulados en macOS"]
    fn d243_clock_on_start() {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let root = dir.path();
        fixture(root);
        assert!(Command::new("/usr/bin/sqlite3").arg(root.join("test.sqlite3")).arg("CREATE TRIGGER deny_clock BEFORE INSERT ON cycle_time BEGIN SELECT RAISE(ABORT,'clock test'); END;").status().unwrap().success());
        let h = host(root, &["run"; 2]);
        let reply = call(root, &h.1[0], RUN, false);
        assert!(reply.contains("clock_start_failed"), "{reply}");
        assert_eq!(
            history(root).as_array().unwrap().last().unwrap()["state"],
            "failed"
        );
        assert!(call(root, &h.1[1], RUN, true).contains("true"));
        assert!(!root.join("calls").exists());
    }
    const RUN: &[&str] = &[
        "run",
        "Analiza el error, corrige el reloj y verifica las pruebas",
        "--key",
        "hosted",
        "--file",
        "src/lib.rs",
        "--file",
        "src/reloj.rs",
        "--context",
        "tests/reloj.rs",
    ];
    fn wait(mut ready: impl FnMut() -> bool) {
        let t = Instant::now();
        while !ready() {
            assert!(t.elapsed() < Duration::from_secs(60), "timeout");
            thread::sleep(Duration::from_millis(80));
        }
    }
    fn history(root: &Path) -> serde_json::Value {
        serde_json::from_str(&cli(root, &["history", "1"], true)).unwrap()
    }
    #[test]
    #[ignore = "Host, sockets y sandbox macOS. Solo agentes simulados"]
    fn real_cycle_requires_distinct_one_use_grants() {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let root = dir.path();
        fixture(root);
        // The CLI drives the socket from outside this simulated installation.
        let install = tempfile::tempdir().unwrap();
        let executable = install.path().join("legion-host");
        fs::copy(
            Path::new(env!("CARGO_BIN_EXE_legion")).with_file_name("legion-host"),
            &executable,
        )
        .unwrap();
        assert!(!install.path().join("legion").exists());
        let h = launch_host(
            root,
            &[
                "run", "run", "approve", "apply", "approve", "apply", "apply", "apply",
            ],
            &executable,
        );
        let t = &h.1;
        call(root, &t[0], RUN, true);
        assert!(call(root, &t[0], RUN, false).contains("permission_denied"));
        assert!(call(root, &t[1], RUN, true).contains("true"));
        wait(|| {
            let history = history(root);
            let last = history.as_array().unwrap().last().unwrap();
            assert_ne!(last["state"], "failed", "{history}");
            last["state"] == "review"
        });
        let shown = call(root, "", &["show", "1"], true);
        let token = shown
            .split("cycle approve 1 ")
            .nth(1)
            .unwrap()
            .lines()
            .next()
            .unwrap();
        let apply = ["apply", "1", token];
        assert!(call(root, &t[2], &apply, false).contains("permission_denied"));
        assert!(call(root, &t[3], &apply, false).contains("approval_required"));
        call(root, &t[4], &["authorize", "1", token], true);
        let file = root.join("src/lib.rs");
        assert!(fs::read_to_string(&file).unwrap().contains("Tiempo: "));
        assert!(call(root, &t[5], &["apply", "1", "wrong"], false).contains("patch_conflict"));
        call(root, &t[6], &apply, true);
        assert!(fs::read_to_string(file).unwrap().contains("Duración · "));
        assert!(call(root, &t[7], &apply, false).contains("not_active"));
        assert_eq!(fs::read_to_string(root.join("drafts")).unwrap(), "3");
        assert_eq!(fs::read_to_string(root.join("reviews")).unwrap(), "2");
    }
    fn interrupted(crash: bool) {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let root = dir.path();
        fixture(root);
        fs::write(
            root.join("claude"),
            r#"#!/usr/bin/python3
import pathlib,time,sys,os
sys.stdin.read()
p=pathlib.Path(__file__).parent
with (p/'calls').open('a') as f: f.write('x')
(p/'pid').write_text(str(os.getpid()))
time.sleep(60)
"#,
        )
        .unwrap();
        let mut h = host(root, &["run", "run", "run"]);
        call(root, &h.1[0], RUN, true);
        wait(|| root.join("pid").exists());
        let seq = history(root).as_array().unwrap().last().unwrap()["seq"]
            .as_i64()
            .unwrap();
        if crash {
            h.0.kill().unwrap();
            h.0.wait().unwrap();
            h = host(root, &["run", "run", "run"]);
        } else {
            call(root, &h.1[1], &["cancel", "1"], true);
        }
        let result = call(root, &h.1[2], RUN, true);
        let state = if crash { "failed" } else { "cancelled" };
        assert!(
            result.contains(state) && result.contains("true"),
            "{result}"
        );
        // A fresh session resumes from the exact sequence seen before disconnect.
        use legion_protocol::{
            Command as Op, Reply,
            capabilities::{Capabilities, EngineCapability},
        };
        let mut caps = Capabilities::default();
        caps.engine.insert(EngineCapability::Workspace);
        let mut live = legion_client::unix::Live::open(
            &root.join("test.sqlite3"),
            Some(&root.join("ipc")),
            root,
            caps,
        )
        .unwrap();
        let project = live.project();
        let mut after = seq;
        let mut terminal = 0;
        loop {
            match live
                .call(Op::GoalEvent {
                    project,
                    goal: 1,
                    after,
                })
                .unwrap()
            {
                Reply::End => break,
                Reply::GoalEvent {
                    seq, state: actual, ..
                } => {
                    assert!(seq > after);
                    after = seq;
                    if actual == state {
                        terminal += 1;
                    }
                }
                other => panic!("evento inesperado {other:?}"),
            }
        }
        assert_eq!(terminal, 1);
        let pid = fs::read_to_string(root.join("pid")).unwrap();
        wait(|| {
            !Command::new("/bin/kill")
                .args(["-0", &pid])
                .output()
                .unwrap()
                .status
                .success()
        });
        assert_eq!(fs::read_to_string(root.join("calls")).unwrap(), "x");
        assert!(
            fs::read_to_string(root.join("src/lib.rs"))
                .unwrap()
                .contains("Tiempo: ")
        );
    }
    #[test]
    #[ignore = "Host y agente simulado macOS"]
    fn cancel_kills_worker_and_deduplicates() {
        interrupted(false)
    }
    #[test]
    #[ignore = "Host y agente simulado macOS"]
    fn crash_stops_worker_and_does_not_repeat() {
        interrupted(true)
    }
    #[test]
    #[ignore = "Host, sockets y sandbox macOS. Tres CLI simuladas"]
    fn production_relay_limits_review_and_deduplicates() {
        relay_case(false, false, false)
    }
    #[test]
    #[ignore = "Host y tres proveedores simulados en macOS"]
    fn hot_switch_resumes_verified_patch_once() {
        relay_case(true, false, false)
    }
    #[test]
    #[ignore = "Host y tres CLI simuladas en macOS"]
    fn malformed_edits_retry_only_executor_before_switch() {
        relay_case(true, true, false)
    }
    fn relay_case(hot: bool, retry: bool, exhausted: bool) {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let root = dir.path();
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
        let original =
            "pub fn value() -> u8 { 1 }\n#[test] fn check() { assert_eq!(value(), 2); }\n";
        fs::write(root.join("src/lib.rs"), original).unwrap();
        fs::write(root.join("src/private.rs"), "// HIDDEN_CONTEXT").unwrap();
        for name in ["opencode", "codex", "claude"] {
            let path = root.join(name);
            fs::write(&path,r###"#!/usr/bin/python3
import sys,json,pathlib
exe=pathlib.Path(__file__)
if sys.argv[1:]==["--version"]:
 print("v1.2.3")
 sys.exit(0)
msg=sys.stdin.read()
with (exe.parent/'calls').open('a') as log:print(exe.name,file=log)
if exe.name=='opencode':
 assert 'HIDDEN_CONTEXT' in msg
 print(json.dumps(dict(type='text',part=dict(text=json.dumps(dict(worker='codex',task='PRIVATE_PLAN'))))))
elif exe.name=='codex':
 assert 'PRIVATE_PLAN' in msg
 import time
 while (exe.parent/'hold').exists():time.sleep(.03)
 if (exe.parent/'malformed').exists():
  (exe.parent/'malformed').unlink()
  pathlib.Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text('not JSON')
  sys.exit(0)
 if (exe.parent/'calls').read_text().count('codex')>1:assert 'lista JSON de ediciones' in msg
 pathlib.Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text(json.dumps([dict(file='src/lib.rs',before='{ 1 }',after='{ 2 }')]))
else:
 assert '--tools' in sys.argv and sys.argv[sys.argv.index('--tools')+1]==''
 assert 'HIDDEN_CONTEXT' not in msg and 'PRIVATE_PLAN' not in msg
 data=json.loads(msg.split('\n',1)[1])
 assert set(data)=={'objetivo','pruebas','diff'} and 'prueba superada' in data['pruebas'] and 'diff --git' in data['diff']
 verdict=json.dumps(dict(approved=True,review='OK'))
 print(json.dumps(dict(type='assistant',message=dict(model='claude-sonnet-5-5',content=[dict(type='text',text=verdict)]))))
 print(json.dumps(dict(type='result',is_error=False,subtype='success',result=verdict)))
"###).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let args = [
            "run",
            "Corrige el valor",
            "--file",
            "src/lib.rs",
            "--context",
            "src/private.rs",
            "--key",
            "relay",
            "--coordinator-model",
            "opencode-go/test",
            "--worker",
            "codex",
            "--worker-model",
            "test",
            "--reviewer",
            "claude/sonnet",
            "--share-diff",
            "--record-versions",
        ];
        cli(
            root,
            &[
                "mode",
                "team",
                "--coordinator",
                "opencode",
                "--worker",
                "codex",
            ],
            true,
        );
        let h = host(root, &["run", "run", "run", "run"]);
        call(root, &h.1[0], &args, false);
        assert!(!root.join("calls").exists());
        cli(
            root,
            &[
                "mode",
                "team",
                "--coordinator",
                "opencode",
                "--worker",
                "codex",
                "--worker",
                "claude",
            ],
            true,
        );
        if hot {
            if retry {
                fs::write(root.join("malformed"), "").unwrap();
            }
            fs::write(root.join("hold"), "").unwrap();
            call(root, &h.1[1], &args[..14], true);
            wait(|| {
                fs::read_to_string(root.join("calls"))
                    .unwrap_or_default()
                    .ends_with("codex\n")
            });
            call(root, &h.1[2], &["pause", "1"], true);
            fs::remove_file(root.join("hold")).unwrap();
            wait(|| {
                let events = history(root);
                let last = events.as_array().unwrap().last().unwrap();
                assert_ne!(last["state"], "failed", "{events}");
                last["state"] == "paused"
            });
            assert_eq!(
                fs::read_to_string(root.join("calls")).unwrap(),
                if retry {
                    "opencode\ncodex\ncodex\n"
                } else {
                    "opencode\ncodex\n"
                }
            );
            call(root, "", &["show", "1"], false);
            drop(h);
            if exhausted {
                legion::Store::open(&root.join("test.sqlite3"), root)
                    .unwrap()
                    .set_cycle_charge(1, 3_600_000)
                    .unwrap();
            }
            let h = host(root, &["run", "run", "run", "run", "run", "run"]);
            let switch = [
                "switch",
                "1",
                "--coordinator",
                "claude/sonnet",
                "--share-diff",
            ];
            cli(
                root,
                &[
                    "mode",
                    "team",
                    "--coordinator",
                    "opencode",
                    "--worker",
                    "codex",
                ],
                true,
            );
            call(root, &h.1[0], &switch, false);
            cli(
                root,
                &[
                    "mode",
                    "team",
                    "--coordinator",
                    "opencode",
                    "--worker",
                    "codex",
                    "--worker",
                    "claude",
                ],
                true,
            );
            fs::write(root.join("src/lib.rs"), "// changed").unwrap();
            call(root, &h.1[1], &switch, false);
            fs::write(root.join("src/lib.rs"), original).unwrap();
            call(
                root,
                &h.1[2],
                &["switch", "1", "--coordinator", "codex/test", "--share-diff"],
                false,
            );
            if exhausted {
                let reply = call(root, &h.1[3], &switch, false);
                assert!(reply.contains("clock_start_failed"), "{reply}");
                assert_eq!(
                    history(root).as_array().unwrap().last().unwrap()["state"],
                    "failed"
                );
                assert_eq!(
                    fs::read_to_string(root.join("calls")).unwrap(),
                    "opencode\ncodex\n"
                );
                return;
            }
            call(root, &h.1[3], &switch, true);
            call(root, &h.1[4], &switch, false);
            wait(|| {
                let events = history(root);
                let last = events.as_array().unwrap().last().unwrap();
                assert_ne!(last["state"], "failed", "{events}");
                last["state"] == "review"
            });
            assert!(call(root, "", &["show", "1"], true).contains("claude-sonnet-5-5"));
            assert_eq!(
                fs::read_to_string(root.join("calls")).unwrap(),
                if retry {
                    "opencode\ncodex\ncodex\nclaude\n"
                } else {
                    "opencode\ncodex\nclaude\n"
                }
            );
            assert_eq!(
                fs::read_to_string(root.join("src/lib.rs")).unwrap(),
                original
            );
            return;
        }
        call(root, &h.1[1], &args, true);
        wait(|| {
            let events = history(root);
            let last = events.as_array().unwrap().last().unwrap();
            assert_ne!(last["state"], "failed", "{events}");
            last["state"] == "review"
        });
        assert!(call(root, &h.1[2], &args, true).contains("true"));
        let events = history(root);
        assert_eq!(
            events
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["detail"].as_str().unwrap().starts_with("CLI · ")
                    && e["detail"].as_str().unwrap().ends_with("1.2.3"))
                .count(),
            3
        );
        let mut changed = args;
        changed[15] = "claude/opus";
        call(root, &h.1[3], &changed, false);
        assert!(call(root, "", &["show", "1"], true).contains("claude-sonnet-5-5"));
        assert_eq!(
            fs::read_to_string(root.join("calls")).unwrap(),
            "opencode\ncodex\nclaude\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("src/lib.rs")).unwrap(),
            original
        );
    }
}

#[test]
#[ignore = "macOS sandbox, local CLI fixtures only"]
fn codex_coordinates_opencode_and_reviews_without_claude() {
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
    let original = "pub fn value() -> u8 { 1 }\n#[test] fn check() { assert_eq!(value(), 2); }\n";
    fs::write(root.join("src/lib.rs"), original).unwrap();
    for name in ["codex", "opencode"] {
        let path = root.join(name);
        fs::write(&path,r###"#!/usr/bin/python3
import sys,json,pathlib
exe=pathlib.Path(__file__)
msg=sys.stdin.read()
with (exe.parent/'calls').open('a') as log:print(exe.name,file=log)
if exe.name=='codex':
 answer=dict(approved=True,review='OK') if 'revisor final' in msg else dict(worker='opencode',task='FIX_VALUE')
 pathlib.Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text(json.dumps(answer))
else:
 assert 'FIX_VALUE' in msg
 print(json.dumps(dict(type='text',part=dict(text=json.dumps([dict(file='src/lib.rs',before='{ 1 }',after='{ 2 }')])))))
"###).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    cli(
        root,
        &[
            "mode",
            "team",
            "--coordinator",
            "codex",
            "--worker",
            "opencode",
        ],
        true,
    );
    let run = [
        "cycle",
        "run",
        "Corrige el valor",
        "--file",
        "src/lib.rs",
        "--key",
        "reverse",
        "--coordinator-model",
        "test",
        "--worker-model",
        "opencode/test-free",
        "--attempts",
        "1",
    ];
    assert!(cli(root, &run, true).contains("cycle approve"));
    assert!(cli(root, &run, true).contains("sin repetir"));
    assert_eq!(
        fs::read_to_string(root.join("calls")).unwrap(),
        "codex\nopencode\ncodex\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("src/lib.rs")).unwrap(),
        original
    );
}
