use super::*;
use serde_json::Value;

const CODEX: &str = r###"#!/usr/bin/python3
import pathlib,sys,json,time
p=pathlib.Path(__file__).parent
def record(event):
 with (p/'calls').open('a') as f:print(event,file=f)
if sys.argv[1]=='app-server':
 for line in sys.stdin:
  r=json.loads(line)
  if r['method']=='initialize':print(json.dumps(dict(id=1,result={})),flush=True)
  elif r['method']=='account/rateLimits/read':
   # Synchronize with the controller before each simulated review admission.
   if (p/'gate').exists() and (p/'calls').exists() and 'implement' in (p/'calls').read_text():
    (p/'waiting').touch()
    for _ in range(500):
     if not (p/'gate').exists():break
     time.sleep(0.01)
   weekly=(p/'blocked').exists()
   record('blocked' if weekly else 'read')
   t=int(time.time())
   a=dict(usedPercent=20,resetsAt=t+2 if weekly else t+18000,windowDurationMins=300)
   b=dict(usedPercent=100 if weekly else 10,resetsAt=t+604800,windowDurationMins=10080)
   print(json.dumps(dict(id=2,result=dict(accountId=(None if (p/'unknown').exists() else 'fake-b' if (p/'other').exists() else 'fake-a'),ordinaryUsageAllowed=True,rateLimits=dict(primary=a,secondary=b)))),flush=True)
 sys.exit(0)
msg=sys.stdin.read()
if msg.startswith('Planifica'):
 record('plan')
 if (p/'switch').exists():(p/'other').unlink()
 if (p/'stall').exists():
  import os
  (p/'planning').write_text(str(os.getpid()))
  time.sleep(30)
 reply=dict(reason='clock',tasks=[dict(slot=0,task='Fix',files=['src/lib.rs'],after=[])])
 if (p/'malformed').exists() and 'Corrige el formato' not in msg:
  (p/'unknown').touch()
  reply='bad plan'
elif msg.startswith('Diagnostica'):
 record('diagnose')
 reply=dict(task_id=0,instruction='Correct value')
elif (p/'reject').exists() and msg.startswith('Implementa'):
 record('implement')
 reply=[dict(file='src/lib.rs',before='{ 1 }',after='{ 2 }')]
elif (p/'reject').exists() and msg.startswith('Corrige'):
 record('repair')
 reply=[dict(file='src/lib.rs',before='{ 2 }',after='{  2 }' if (p/'duplicate').exists() else '{ 1 + 1 }')]
elif msg.startswith('Implementa') and (p/'repair').exists():
 record('implement')
 reply=[dict(file='src/lib.rs',before='{ 1 }',after='{ 3 }')]
elif msg.startswith('Implementa') or msg.startswith('Corrige'):
 if not (p/'limited').exists():
  record('429')
  (p/'limited').touch()
  (p/'blocked').touch()
  print('HTTP/1.1 503 Busy\nRetry-After: 90\n\nHTTP/2 429\nRetry-After: 2',file=sys.stderr)
  print(json.dumps(dict(statusCode=429)))
  sys.exit(1)
 repair=msg.startswith('Corrige')
 record('repair' if repair else 'implement')
 reply=[dict(file='src/lib.rs',before='{ 3 }' if repair else '{ 1 }',after='{ 2 }')]
else:
 record('review')
 reply=dict(approved=not (p/'reject').exists(),review='verified')
pathlib.Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text(json.dumps(reply))
"###;

fn boot(root: &Path) -> Host {
    let mut child =
        Command::new(Path::new(env!("CARGO_BIN_EXE_legion")).with_file_name("legion-host"))
            .env("PATH", root)
            .arg("--profile")
            .arg(root.join("ipc"))
            .arg("--quota-root")
            .arg(root.join("demo"))
            .args([
                "--issue-cycle",
                "run",
                "--issue-cycle",
                "run",
                "--issue-instances",
            ])
            .arg(root.join("demo"))
            .args(["--issue-instances"])
            .arg(root.join("demo"))
            .stdout(Stdio::piped())
            .stderr(if root.join("inject").exists() {
                Stdio::from(fs::File::create(root.join("host-errors")).unwrap())
            } else {
                Stdio::inherit()
            })
            .spawn()
            .unwrap();
    let proofs = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .take(4)
        .map(Result::unwrap)
        .collect();
    Host(child, proofs)
}
fn run(root: &Path, proof: &str, args: &[&str]) -> String {
    let out = invoke(root, proof, args);
    assert!(
        out.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn invoke(root: &Path, proof: &str, args: &[&str]) -> std::process::Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_legion"))
        .env("PATH", root)
        .arg("--project")
        .arg(root.join("demo"))
        .arg("--host-profile")
        .arg(root.join("ipc"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if !proof.is_empty() {
        writeln!(c.stdin.take().unwrap(), "{proof}").unwrap();
    }
    c.wait_with_output().unwrap()
}

fn catalog(root: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open_with_flags(
        root.join("ipc/legion.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap()
}

fn trial(case: &str) {
    let cancel = case == "cancel";
    let repair = case == "repair";
    let temp = tempfile::tempdir_in("/tmp").unwrap();
    let root = temp.path();
    let demo = root.join("demo");
    fs::create_dir_all(demo.join("src")).unwrap();
    fs::write(
        demo.join("Cargo.toml"),
        include_str!("../../../../piloto/ciclo/Cargo.toml"),
    )
    .unwrap();
    fs::write(
        demo.join("Cargo.lock"),
        include_str!("../../../../piloto/ciclo/Cargo.lock"),
    )
    .unwrap();
    let original = "pub fn value()->u8 { 1 }\n#[test] fn check(){ assert_eq!(value(),2); }\n";
    fs::write(demo.join("src/lib.rs"), original).unwrap();
    fs::write(root.join("codex"), CODEX).unwrap();
    fs::set_permissions(root.join("codex"), fs::Permissions::from_mode(0o700)).unwrap();
    if repair {
        fs::write(root.join("repair"), "").unwrap();
    }
    if case == "crash" {
        fs::write(root.join("stall"), "").unwrap();
    }
    if matches!(case, "reject" | "duplicate") {
        fs::write(root.join("reject"), "").unwrap();
    }
    if case == "duplicate" {
        fs::write(root.join("duplicate"), "").unwrap();
    }
    if case == "malformed" {
        fs::write(root.join("malformed"), "").unwrap();
        fs::write(root.join("limited"), "").unwrap();
    }
    let memory = case.starts_with("memory_");
    let closing = matches!(case, "close" | "close_cancel" | "close_failed");
    let compare = closing || matches!(case, "straight" | "pauses");
    if compare || memory {
        fs::write(root.join("limited"), "").unwrap();
    }
    if case == "pauses" {
        fs::write(root.join("gate"), "").unwrap();
    }
    let mut h = boot(root);
    run(
        root,
        "",
        &[
            "mode",
            "team",
            "--coordinator",
            "codex",
            "--worker",
            "codex",
            "--participate",
        ],
    );
    let mut profile = None;
    if case == "switch" {
        let first = run(
            root,
            &h.1[2],
            &[
                "instances",
                "register",
                "agent",
                "codex",
                "--current-account",
            ],
        );
        fs::write(root.join("other"), "").unwrap();
        let second = run(
            root,
            &h.1[3],
            &[
                "instances",
                "register",
                "second",
                "codex",
                "--current-account",
            ],
        );
        assert!(!first.contains("fake-a") && !second.contains("fake-b"));
        let entries: Value = serde_json::from_str(&second).unwrap();
        assert_ne!(entries[0]["profile"], entries[1]["profile"]);
        profile = Some(entries[1]["profile"].as_str().unwrap().to_string());
        fs::write(root.join("switch"), "").unwrap();
    } else {
        run(root, &h.1[2], &["instances", "register", "agent", "codex"]);
        if case == "unknown" {
            fs::write(root.join("unknown"), "").unwrap();
        }
    }
    let mut args = vec![
        "/goal",
        "Fix value",
        "--key",
        "qa",
        "--coordinator-model",
        "test",
        "--worker",
        "codex",
        "--worker-model",
        "test",
        "--file",
        "src/lib.rs",
        "--delegation",
        "auto",
        "--quota",
        "balanced",
    ];
    if case == "malformed" {
        args.extend(["--call-budget", "4", "--attempts", "2"]);
    }
    if compare || memory {
        args.extend(["--call-budget", "3"]);
    }
    if memory {
        if case != "memory_none" {
            args.extend(["--recall", "legiontest"]);
        }
        if matches!(case, "memory_one" | "memory_stable") {
            run(root, "", &["remember", "legiontest", "decision", "first"]);
        }
        fs::write(root.join("unknown"), "").unwrap();
    }
    if let Some(id) = &profile {
        args.extend(["--codex-profile", id.as_str()]);
    }
    if case == "preflight" {
        run(
            root,
            "",
            &[
                "mode",
                "team",
                "--coordinator",
                "codex",
                "--worker",
                "opencode",
                "--worker",
                "codex",
                "--participate",
            ],
        );
        let mut extra = args.clone();
        extra.extend(["--agent", "opencode/opencode/test-free"]);
        let mut missing = args.clone();
        for (flag, value) in [
            ("--worker", "opencode"),
            ("--worker-model", "opencode-go/test"),
        ] {
            let index = missing.iter().position(|v| *v == flag).unwrap();
            missing[index + 1] = value;
        }
        for (ticket, command, error) in [
            (&h.1[0], extra, "unsupported_role"),
            (&h.1[1], missing, "provider_unavailable"),
        ] {
            let out = invoke(root, ticket, &command);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success() && stderr.contains(error), "{stderr}");
        }
        drop(h);
        assert!(!root.join("calls").exists());
        let count: usize = catalog(root)
            .query_row("SELECT count(*) FROM goals", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
        return;
    }
    if closing {
        drop(h);
        fs::write(root.join("inject"), "").unwrap();
        let db = rusqlite::Connection::open(root.join("ipc/legion.sqlite3")).unwrap();
        db.execute_batch(
            "CREATE TRIGGER interrupt_close BEFORE INSERT ON events
            WHEN NEW.state='review' BEGIN SELECT RAISE(ABORT,'transient close'); END;",
        )
        .unwrap();
        drop(db);
        h = boot(root);
    }
    run(root, &h.1[0], &args);
    let calls = || fs::read_to_string(root.join("calls")).unwrap_or_default();
    let state = || {
        let history: Value = serde_json::from_str(&run(root, "", &["history", "1"])).unwrap();
        let last = history.as_array().unwrap().last().unwrap();
        if case != "close_failed" {
            assert_ne!(last["state"], "failed", "{history}");
        }
        last.clone()
    };
    if case == "malformed" {
        wait(|| state().to_string().contains("sin verificar"));
        drop(h);
        fs::remove_file(root.join("unknown")).unwrap();
        let host = boot(root);
        run(root, &host.1[0], &["/goal", "resume", "1"]);
        wait(|| state()["state"] == "review");
        assert_eq!(
            calls().replace("read\n", ""),
            "plan\nplan\nimplement\nreview\n"
        );
        assert_eq!(
            catalog(root)
                .query_row("SELECT calls FROM quota_schedule WHERE goal=1", [], |row| {
                    row.get::<_, usize>(0)
                })
                .unwrap(),
            4
        );
        assert_eq!(
            fs::read_to_string(demo.join("src/lib.rs")).unwrap(),
            original
        );
        return;
    }
    if memory {
        wait(|| state().to_string().contains("sin verificar"));
        drop(h);
        fs::remove_file(root.join("unknown")).unwrap();
        h = boot(root);
        if !matches!(case, "memory_empty" | "memory_stable") {
            run(root, "", &["remember", "legiontest", "decision", "second"]);
        }
        run(root, &h.1[0], &["/goal", "resume", "1"]);
        if matches!(case, "memory_zero" | "memory_one") {
            wait(|| state().to_string().contains("memory_conflict") || calls().contains("plan"));
            assert!(!calls().contains("plan"), "changed recall reached planner");
            assert_eq!(state()["state"], "paused");
            drop(h);
            let held: bool = catalog(root)
                .query_row(
                    "SELECT c.phase='quota_hold' AND q.wake IS NULL AND q.calls=0
                 FROM cycle_checkpoints c JOIN quota_schedule q USING(goal) WHERE goal=1",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(
                held,
                "memory conflict must stop automatic retries without a charge"
            );
        } else {
            wait(|| state()["state"] == "review");
            assert_eq!(calls().replace("read\n", ""), "plan\nimplement\nreview\n");
        }
        return;
    }
    if compare {
        if closing {
            // The provider already returned. Fail only the local commit, then
            // remove the fault on this isolated catalog during the backoff.
            wait(|| {
                fs::read_to_string(root.join("host-errors"))
                    .unwrap()
                    .contains("Reintentando cierre")
            });
            let pending = || {
                catalog(root)
                    .query_row(
                        "SELECT count(*) FROM quota_pools, json_each(ledger,'$.calls') c
                 WHERE json_extract(c.value,'$.finished') IS NULL",
                        [],
                        |row| row.get::<_, usize>(0),
                    )
                    .unwrap()
            };
            assert_eq!(
                pending(),
                1,
                "the failed transaction must leave the last debit pending"
            );
            if case == "close_failed" {
                // A persistent review write failure must terminate without
                // manufacturing a proposal or replaying the provider.
                wait(|| pending() == 0);
                assert_eq!(state()["state"], "failed");
                drop(h);
                let _restart = boot(root);
                assert_eq!(state()["state"], "failed");
                assert_eq!(calls().replace("read\n", ""), "plan\nimplement\nreview\n");
                return;
            }
            if case == "close_cancel" {
                run(root, &h.1[1], &["/goal", "clear", "1"]);
                assert_eq!(state()["state"], "cancelled");
                // Leave the review trigger installed: retries must respect cancellation.
                wait(|| pending() == 0);
                drop(h);
                let _restart = boot(root);
                assert_eq!(state()["state"], "cancelled");
                assert_eq!(calls().replace("read\n", ""), "plan\nimplement\nreview\n");
                return;
            }
            let db = rusqlite::Connection::open(root.join("ipc/legion.sqlite3")).unwrap();
            db.execute_batch("DROP TRIGGER interrupt_close").unwrap();
            drop(db);
            wait(|| state()["state"] == "review");
            let entries: Value =
                serde_json::from_str(&run(root, &h.1[2], &["instances", "list"])).unwrap();
            assert_eq!(entries[0]["state"], "idle");
            run(root, &h.1[1], &args);
            drop(h);
            h = boot(root);
            assert_eq!(state()["state"], "review");
            let history: Value = serde_json::from_str(&run(root, "", &["history", "1"])).unwrap();
            assert_eq!(
                history
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|e| e["state"] == "review")
                    .count(),
                1
            );
        }
        if case == "pauses" {
            for round in 0..2 {
                wait(|| root.join("waiting").exists());
                run(root, &h.1[1], &["/goal", "pause", "1"]);
                fs::remove_file(root.join("gate")).unwrap();
                wait(|| state()["state"] == "paused");
                drop(h);
                let db = catalog(root);
                assert_eq!(
                    db.query_row("SELECT calls FROM quota_schedule WHERE goal=1", [], |r| {
                        r.get::<_, usize>(0)
                    })
                    .unwrap(),
                    2
                );
                drop(db);
                fs::remove_file(root.join("waiting")).unwrap();
                if round == 0 {
                    fs::write(root.join("gate"), "").unwrap();
                }
                h = boot(root);
                run(root, &h.1[0], &["/goal", "resume", "1"]);
            }
        }
        wait(|| state()["state"] == "review");
        drop(h);
        assert_eq!(calls().replace("read\n", ""), "plan\nimplement\nreview\n");
        let db = catalog(root);
        assert_eq!(
            db.query_row("SELECT calls FROM quota_schedule WHERE goal=1", [], |r| {
                r.get::<_, usize>(0)
            })
            .unwrap(),
            3
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM events WHERE detail LIKE 'Cuota reservada%'",
                [],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
            3
        );
        return;
    }
    if matches!(case, "switch" | "unknown") {
        wait(|| state().to_string().contains("sin verificar"));
        assert_eq!(state()["state"], "paused");
        assert_eq!(
            calls().matches("plan").count(),
            usize::from(case == "switch")
        );
        assert!(!calls().contains("429"));
        assert!(!calls().contains("implement"));
        return;
    }
    if case == "crash" {
        let marker = root.join("planning");
        wait(|| marker.metadata().is_ok_and(|m| m.len() > 0));
        let pid = fs::read_to_string(marker).unwrap().parse::<i32>().unwrap();
        let process = rustix::process::Pid::from_raw(pid).unwrap();
        drop(h);
        let start = Instant::now();
        while rustix::process::test_kill_process(process) != Err(rustix::io::Errno::SRCH) {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "provider survived host crash"
            );
            thread::sleep(Duration::from_millis(25));
        }
        fs::remove_file(root.join("stall")).unwrap();
        let h = boot(root);
        let entries: Value =
            serde_json::from_str(&run(root, &h.1[2], &["instances", "list"])).unwrap();
        let paused = state();
        assert_eq!(paused["state"], "paused");
        assert!(
            paused["detail"]
                .as_str()
                .unwrap()
                .contains("incierto (planning)")
        );
        let item = &entries[0];
        assert_eq!(item["state"], "uncertain");
        assert_eq!(calls().matches("plan").count(), 1);
        let key = item["reservation"]
            .as_str()
            .expect("orphaned reservation cannot be reconciled");
        let result: Value = serde_json::from_str(&run(
            root,
            &h.1[3],
            &["instances", "reconcile", item["id"].as_str().unwrap(), key],
        ))
        .unwrap();
        assert_eq!(result[0]["state"], "idle");
        assert_eq!(state(), paused, "reconciliation must not replay the plan");
        drop(h);
        assert_eq!(
            catalog(root)
                .query_row("SELECT calls FROM quota_schedule WHERE goal=1", [], |r| {
                    r.get::<_, usize>(0)
                })
                .unwrap(),
            1
        );
        assert_eq!(calls().matches("plan").count(), 1);
        return;
    }
    if matches!(case, "reject" | "duplicate") {
        wait(|| state().to_string().contains("sin progreso"));
        drop(h);
        let restarted = boot(root);
        assert_eq!(state()["state"], "paused");
        drop(restarted);
        let expected = if case == "reject" {
            "plan\nimplement\nreview\ndiagnose\nrepair\nreview\n"
        } else {
            "plan\nimplement\nreview\ndiagnose\nrepair\n"
        };
        assert_eq!(calls().replace("read\n", ""), expected);
        let db = catalog(root);
        let count: usize = db
            .query_row("SELECT calls FROM quota_schedule WHERE goal=1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, expected.lines().count());
        // Refresh can retire older charges. The latest one must survive restart.
        let ledger: String = db
            .query_row("SELECT ledger FROM quota_pools", [], |row| row.get(0))
            .unwrap();
        let data: Value = serde_json::from_str(&ledger).unwrap();
        let charges = data["calls"].as_object().unwrap();
        assert!(!charges.is_empty());
        for charge in charges.values() {
            assert_eq!(charge["finished"][1], 100);
        }
        return;
    }
    wait(|| state().to_string().contains("Retry-After"));
    if repair {
        assert_eq!(
            calls().replace("read\n", ""),
            "plan\nimplement\ndiagnose\n429\n"
        );
    } else {
        assert_eq!(calls().replace("read\n", ""), "plan\n429\n");
    }
    drop(h);
    let charged: usize = catalog(root)
        .query_row("SELECT calls FROM quota_schedule WHERE goal=1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(charged, if repair { 4 } else { 2 }, "429 counts as a call");
    let h = boot(root);
    wait(|| {
        state();
        calls().contains("blocked")
    });
    assert_eq!(state()["state"], "paused");
    assert!(!calls().contains(if repair { "repair" } else { "implement" }));
    if cancel {
        run(root, &h.1[0], &["/goal", "clear", "1"]);
    }
    fs::remove_file(root.join("blocked")).unwrap();
    if cancel {
        thread::sleep(Duration::from_secs(3));
        assert_eq!(state()["state"], "cancelled");
        assert!(!calls().contains(if repair { "repair" } else { "implement" }));
    } else {
        wait(|| state()["state"] == "review");
        let trace = calls();
        if repair {
            for n in ["diagnose", "repair"] {
                assert_eq!(trace.lines().filter(|l| *l == n).count(), 1, "{trace}");
            }
        }
        for name in ["plan", "implement", "review", "429"] {
            assert_eq!(trace.lines().filter(|l| *l == name).count(), 1, "{trace}");
        }
    }
    assert_eq!(
        fs::read_to_string(demo.join("src/lib.rs")).unwrap(),
        original
    );
}
#[test]
#[ignore = "Unix host, mock CLI and local Cargo checks"]
fn diagnostic_plan_budget_survives_quota_hold() {
    trial("malformed")
}
#[test]
#[ignore = "Unix host, mock CLI and local Cargo checks"]
fn quota_restart_once() {
    trial("normal")
}
#[test]
#[ignore = "Unix host, mock CLI"]
fn quota_cancel() {
    trial("cancel")
}

#[test]
#[ignore = "Unix host, mock CLI and local Cargo checks"]
fn quota_repair_without_repeating_diagnosis() {
    trial("repair")
}

#[test]
#[ignore = "Unix host, mock CLI"]
fn quota_reconcile_after_crash() {
    trial("crash")
}

#[test]
#[ignore = "Unix host, mock CLI"]
fn quota_stops_on_account_change() {
    trial("switch")
}
#[test]
#[ignore = "Unix host, mock CLI"]
fn quota_requires_identity() {
    trial("unknown")
}

#[test]
#[ignore = "Unix host, mock CLI and local Cargo checks"]
fn quota_repeated_review_is_charged_after_restart() {
    trial("reject")
}

#[test]
#[ignore = "Unix host, mock CLI and local Cargo checks"]
fn quota_duplicate_formatted_patch_skips_second_review() {
    trial("duplicate")
}

#[test]
#[ignore = "Unix host, mock CLI"]
fn quota_rejects_unsupported_or_unregistered_slots_before_planning() {
    trial("preflight")
}

#[test]
#[ignore = "Unix host, mock CLI and local Cargo checks"]
fn quota_dispatch_three_calls_even_after_repeated_pauses() {
    trial("straight");
    trial("pauses");
}

#[test]
#[ignore = "Unix host, mock CLI and isolated graph"]
fn quota_dispatch_rechecks_memory_before_planning() {
    for case in [
        "memory_zero",
        "memory_one",
        "memory_empty",
        "memory_none",
        "memory_stable",
    ] {
        trial(case);
    }
}

#[test]
#[ignore = "Unix host, mock CLI and isolated SQLite fault"]
fn quota_close_retries_storage_only_after_worker_exit() {
    trial("close");
    trial("close_cancel");
    trial("close_failed")
}
