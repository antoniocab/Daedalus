//! Paired end-to-end trials. Both modes use the same host, broken clock,
//! simulated peers, candidate sequence and real Rust verification.
use super::*;

const PEER: &str = r###"#!/usr/bin/python3
import hashlib,json,pathlib,sys
exe=pathlib.Path(__file__)
root=exe.parent
case=(root/'case').read_text()
msg=sys.stdin.read()
files=['src/lib.rs','src/reloj.rs']
if exe.name=='opencode':
 if msg.startswith('Eres el coordinador'):
  reply=dict(worker='codex',task='Corrige el reloj')
 elif msg.startswith('Planifica'):
  groups=[[f] for f in files] if case=='split' else [files]
  reply=dict(reason='clock',tasks=[dict(slot=0,task='Corrige el reloj',files=g,after=[]) for g in groups])
 elif msg.startswith('Diagnostica'):
  reply=dict(task_id=0,instruction='Corrige las horas')
 else:
  diff=json.loads(msg.split('\n',1)[1])['diff']
  assert all(f in diff for f in files)
  (root/'hash').write_text(hashlib.sha256(diff.encode()).hexdigest())
  reply=dict(approved=True,review='verified')
else:
 data=json.loads(msg.split('\n',1)[1])
 scope=data.get('datos',data)['editables']
 reply=[]
 if files[0] in scope and 'Tiempo: ' in scope[files[0]]:
  reply.append(dict(file=files[0],before='Tiempo: ',after='Duración · '))
 if files[1] in scope:
  count=root/'draft'
  n=int(count.read_text())+1 if count.exists() else 1
  count.write_text(str(n))
  before=scope[files[1]].split('{',1)[1].rsplit('}',1)[0].strip()
  after='let h=segundos/3600; let m=segundos/60%60; let s=segundos%60; if h>0{format!("{h:02}:{m:02}:{s:02}")}else{format!("{m:02}:{s:02}")}'
  if case=='stall' or (case=='repair' and n==1):
   after='format!("bad'+str(n)+'-{}", segundos)'
  reply.append(dict(file=files[1],before=before,after=after))
out=json.dumps(reply)
with (root/'metrics').open('a') as f:print(exe.name,len(msg.encode()),len(out.encode()),file=f)
if exe.name=='opencode':print(json.dumps(dict(type='text',part=dict(text=out))))
else:pathlib.Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text(out)
"###;

// UTC event timestamps in the host journal. Include IPC around checks, but
// exclude plan, preflight, model calls and final review.
fn ms(event: &serde_json::Value) -> u64 {
    let stamp = event["created"].as_str().unwrap();
    let part = |a, b| stamp[a..b].parse::<u64>().unwrap();
    ((part(11, 13) * 60 + part(14, 16)) * 60 + part(17, 19)) * 1000 + part(20, 23)
}

fn trial(case: &str, goal: bool, attempts: usize) -> String {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let root = dir.path();
    fixture(root);
    for name in ["opencode", "codex"] {
        fs::write(root.join(name), PEER).unwrap();
        fs::set_permissions(root.join(name), fs::Permissions::from_mode(0o700)).unwrap();
    }
    fs::write(root.join("case"), case).unwrap();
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
    let h = host(root, &["run"]);
    let limit = attempts.to_string();
    let mut args = vec![
        if goal { "/goal" } else { "run" },
        "Corrige el reloj",
        "--key",
        "clock",
        "--file",
        "src/lib.rs",
        "--file",
        "src/reloj.rs",
        "--context",
        "tests/reloj.rs",
        "--coordinator-model",
        "opencode-go/test",
        "--worker",
        "codex",
        "--worker-model",
        "test",
        "--attempts",
        &limit,
        "--delegation",
        if goal { "auto" } else { "manual" },
    ];
    if goal {
        args.extend(["--call-budget", "10"]);
    }
    let start = Instant::now();
    call(root, &h.1[0], &args, true);
    let mut events = vec![];
    wait(|| {
        events = history(root).as_array().unwrap().clone();
        events.last().unwrap()["state"] != "running"
    });
    let elapsed = start.elapsed().as_millis();
    let state = events.last().unwrap()["state"].as_str().unwrap();
    let stalled = case == "stall";
    assert_eq!(
        state,
        if !stalled {
            "review"
        } else if goal {
            "paused"
        } else {
            "failed"
        },
        "{events:?}"
    );
    if stalled {
        assert!(
            events.last().unwrap()["detail"]
                .as_str()
                .unwrap()
                .contains(if goal { "sin progreso" } else { "Agotados" })
        );
    }
    let mut checks = 0;
    let mut check_ms = 0;
    for pair in events.windows(2) {
        let s = pair[0]["detail"].as_str().unwrap();
        if s.starts_with(if goal {
            "Objetivo · verificación "
        } else {
            "Comprobación de alcance"
        }) {
            checks += 1;
            check_ms += (ms(&pair[1]) + 86400000 - ms(&pair[0])) % 86400000;
        }
    }
    let mut usage = [[0usize; 3]; 2];
    for line in fs::read_to_string(root.join("metrics")).unwrap().lines() {
        let mut fields = line.split_whitespace();
        let row = &mut usage[usize::from(fields.next() == Some("codex"))];
        row[0] += 1;
        row[1] += fields.next().unwrap().parse::<usize>().unwrap();
        row[2] += fields.next().unwrap().parse::<usize>().unwrap();
    }
    let [brain, worker] = usage;
    let mode = if goal { "goal" } else { "fixed" };
    println!(
        "CLOCK,{case},{attempts},{mode},{state},{},{},{},{},{},{},{checks},{check_ms},{elapsed}",
        brain[0],
        worker[0],
        brain[1],
        worker[1],
        brain[2] + worker[2],
        brain[0] + worker[0]
    );
    assert_eq!(
        checks,
        match case {
            "repair" => 2,
            "stall" if goal => 2,
            "stall" => attempts,
            _ => 1,
        }
    );
    assert_eq!(
        (brain[0], worker[0]),
        match (case, goal) {
            ("stall", false) => (1, attempts),
            ("stall", true) => (2, 2),
            ("repair", true) => (3, 2),
            ("repair", false) | ("split", true) => (2, 2),
            _ => (2, 1),
        }
    );
    assert!(
        fs::read_to_string(root.join("src/lib.rs"))
            .unwrap()
            .contains("Tiempo: ")
    );
    let hash = fs::read_to_string(root.join("hash")).unwrap_or_default();
    assert_eq!(hash.is_empty(), stalled);
    hash
}

#[test]
#[ignore = "macOS host, local sockets, sandbox and simulated peers"]
fn compare_goal_with_fixed_cycle() {
    let rounds = std::env::var("LEGION_BENCH_ROUNDS").map_or(1, |s| s.parse::<usize>().unwrap());
    assert!((1..=10).contains(&rounds));
    println!(
        "CLOCK,case,limit,mode,state,coordinator,worker,coordinator_in_bytes,worker_in_bytes,out_bytes,calls,checks,check_ms,wall_ms"
    );
    for i in 0..rounds {
        for (case, n) in [
            ("clean", 3),
            ("repair", 3),
            ("stall", 3),
            ("stall", 4),
            ("split", 3),
        ] {
            let goal_first = i % 2 == 1;
            let first = trial(case, goal_first, n);
            let second = trial(case, !goal_first, n);
            assert_eq!(first, second, "different reviewed diffs for {case}");
        }
    }
}
