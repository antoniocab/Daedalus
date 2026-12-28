use std::{path::Path, process::Command};

fn cli(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_legion"));
    c.arg("--db")
        .arg(dir.join("db.sqlite3"))
        .arg("--project")
        .arg(dir);
    c
}

#[test]
fn direct_mode_does_not_require_a_coordinator() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    for agent in ["claude", "codex", "opencode", "antigravity"] {
        assert!(
            cli(dir)
                .args(["mode", "direct", agent])
                .output()
                .unwrap()
                .status
                .success()
        );
        let out = cli(dir).args(["mode", "show"]).output().unwrap();
        let data: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(data, serde_json::json!({"mode":"direct","agent":agent}));
    }
    let missing = cli(dir).env("PATH", dir).args(["chat"]).output().unwrap();
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("agy"));
}

#[test]
#[cfg(unix)]
fn chat_launches_only_the_selected_executable_in_project() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    for agent in ["claude", "codex", "agy", "opencode"] {
        let path = dir.join(agent);
        fs::write(&path, format!("#!/bin/sh\necho {agent} \"$#\"\npwd -P\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(
            cli(dir)
                .args(["mode", "direct", agent])
                .output()
                .unwrap()
                .status
                .success()
        );
        let output = cli(dir).env("PATH", dir).arg("chat").output().unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            format!("{agent} 0\n{}\n", dir.canonicalize().unwrap().display())
        );
    }
}

#[test]
#[ignore = "requiere Node y Git"]
fn pilot_generates_evidence_and_replays_without_tools() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let args = ["pilot", "--key", "test"];
    let result = cli(dir).args(args).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out = String::from_utf8_lossy(&result.stdout);
    assert!(out.contains("1/2 → 2/2") && out.contains("diff --git a/src/duracion.mjs"));
    assert!(!dir.join("src").exists());
    let replay = cli(dir).env("PATH", dir).args(args).output().unwrap();
    assert!(replay.status.success());
    assert!(String::from_utf8_lossy(&replay.stdout).contains("sin repetir"));
    let graph = cli(dir).args(["memory", "1"]).output().unwrap();
    assert!(String::from_utf8_lossy(&graph.stdout).contains("65 s → 01:05"));
}

#[cfg(unix)]
fn fake(dir: &Path, name: &str, body: &str) {
    use std::{fs, os::unix::fs::PermissionsExt};
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\nset -e\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

#[cfg(unix)]
#[test]
fn claude_native_roles_use_one_cli_and_can_be_reset() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    fake(dir, "claude", r#"printf '%s\n' "$@""#);
    fake(dir, "opencode", "exit 42");
    let args = [
        "mode",
        "direct",
        "claude",
        "--model",
        "opus",
        "--executor",
        "sonnet",
    ];
    for participate in [false, true] {
        let mut cmd = cli(dir);
        cmd.args(args);
        if participate {
            cmd.arg("--participate");
        }
        assert!(cmd.output().unwrap().status.success());
        let out = cli(dir).env("PATH", dir).arg("chat").output().unwrap();
        assert!(out.status.success());
        let text = String::from_utf8(out.stdout).unwrap();
        let parts: Vec<_> = text.lines().collect();
        assert_eq!(parts[..3], ["--model", "opus", "--agents"]);
        let agents: serde_json::Value = serde_json::from_str(parts[3]).unwrap();
        assert_eq!(agents["legion-executor"]["model"], "sonnet");
        assert_eq!(parts[4], "--append-system-prompt");
        assert_eq!(parts[5].contains("Puedes implementar"), participate);
    }
    assert!(
        cli(dir)
            .args(["mode", "direct", "claude"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(
        cli(dir)
            .env("PATH", dir)
            .arg("chat")
            .output()
            .unwrap()
            .stdout,
        b"\n"
    );
}

#[test]
fn native_settings_reject_invalid_profiles() {
    let root = tempfile::tempdir().unwrap();
    for args in [
        ["codex", "--model", "opus"],
        ["claude", "--executor", "sonnet"],
        ["claude", "--model", "bad model"],
    ] {
        assert!(
            !cli(root.path())
                .args(["mode", "direct"])
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
}

#[cfg(unix)]
#[test]
fn delegation_forwards_only_authorized_tasks_and_replays() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    assert!(
        cli(dir)
            .args([
                "mode",
                "team",
                "--coordinator",
                "opencode",
                "--worker",
                "claude"
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    let launch = |key: &str| {
        cli(dir)
            .env("PATH", dir)
            .args(["delegate", "--text", "Pregunta", "--key", key])
            .output()
            .unwrap()
    };
    let coordinator = |name: &str| {
        let msg = serde_json::json!({"worker":name,"task":"instruccion-123"});
        let event = serde_json::json!({"type":"text","part":{"text":msg.to_string()}});
        fake(dir, "opencode", &format!("echo '{event}'"));
    };
    coordinator("codex");
    fake(
        dir,
        "claude",
        &format!("echo called > '{}'", dir.join("called").display()),
    );
    assert!(!launch("no").status.success());
    assert!(!dir.join("called").exists());
    coordinator("claude");
    fake(
        dir,
        "claude",
        r#"/usr/bin/grep -q instruccion-123
echo '{"type":"result","subtype":"success","is_error":false,"result":"funciona"}'"#,
    );
    let response = launch("yes");
    assert!(response.status.success(), "{:?}", response);
    assert!(String::from_utf8_lossy(&response.stdout).contains("funciona"));
    fake(dir, "opencode", "exit 42");
    let replay = launch("yes");
    assert!(replay.status.success());
    assert!(String::from_utf8_lossy(&replay.stdout).contains("sin repetir"));
}

#[cfg(unix)]
#[test]
fn effort_settings_are_scoped_and_survive_reopening() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    fake(dir, "claude", r#"printf '%s\n' "$@""#);
    let set = |args: &[&str]| {
        cli(dir)
            .args(["mode", "direct", "claude"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    };
    let launch = || {
        String::from_utf8(
            cli(dir)
                .env("PATH", dir)
                .arg("chat")
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
    };
    assert!(set(&[
        "--model",
        "opus",
        "--executor",
        "sonnet",
        "--effort",
        "high",
        "--executor-effort",
        "medium"
    ]));
    let out = launch();
    let args: Vec<_> = out.lines().collect();
    assert_eq!(
        args[..5],
        ["--model", "opus", "--effort", "high", "--agents"]
    );
    let settings: serde_json::Value = serde_json::from_str(args[5]).unwrap();
    assert_eq!(settings["legion-executor"]["effort"], "medium");
    assert!(!set(&["--model", "opus", "--executor-effort", "high"]));
    assert!(!set(&["--model", "opus", "--effort", "turbo"]));
    assert_eq!(launch(), out);
    for level in ["low", "medium", "high", "xhigh", "max"] {
        assert!(set(&["--model", "sonnet", "--effort", level]));
        assert_eq!(
            launch(),
            format!("--model\nsonnet\n--effort\n{level}\n--disallowedTools\nAgent\n")
        );
    }
    assert!(set(&[]));
    assert_eq!(launch(), "\n");
}

#[cfg(unix)]
#[test]
fn mixed_team_passes_independent_efforts() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    assert!(
        cli(dir)
            .args([
                "mode",
                "team",
                "--coordinator",
                "opencode",
                "--worker",
                "claude"
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    fake(
        dir,
        "opencode",
        r#"case "$*" in *"opencode-go/test#high"*) ;; *) exit 5;; esac
echo '{"type":"text","part":{"text":"{\"worker\":\"claude\",\"task\":\"Escribe OK\"}"}}'"#,
    );
    fake(
        dir,
        "claude",
        r#"case "$*" in *"--effort medium"*) ;; *) exit 5;; esac
echo '{"type":"result","subtype":"success","is_error":false,"result":"OK"}'"#,
    );
    let out = cli(dir)
        .env("PATH", dir)
        .args([
            "delegate",
            "--text",
            "ok",
            "--key",
            "effort",
            "--model",
            "opencode-go/test",
            "--effort",
            "high",
            "--executor-effort",
            "medium",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn automatic_and_manual_settings_survive_restarts_without_leaking_to_other_projects() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let other = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        let o = cli(dir).args(args).output().unwrap();
        assert!(o.status.success(), "{o:?}");
        serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap()
    };
    run(&[
        "mode",
        "direct",
        "claude",
        "--model",
        "opus",
        "--executor",
        "sonnet",
        "--effort",
        "max",
    ]);
    run(&[
        "effort",
        "manual",
        "--effort",
        "medium",
        "--executor-effort",
        "low",
    ]);
    run(&[
        "effort",
        "auto",
        "--levels",
        "low,medium,xhigh",
        "--executor-levels",
        "low,low,high",
    ]);
    let query = ["effort", "preview", "Migra la base de datos"];
    let result = run(&query);
    assert_eq!(result["requested"]["effort"], "xhigh");
    assert_eq!(result["requested"]["executor_effort"], "high");
    let other_cfg = Command::new(env!("CARGO_BIN_EXE_legion"))
        .arg("--db")
        .arg(dir.join("db.sqlite3"))
        .arg("--project")
        .arg(other.path())
        .args(["effort", "show"])
        .output()
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&other_cfg.stdout).unwrap()["automatic"],
        false
    );
    assert!(
        !cli(dir)
            .args(["effort", "auto", "--levels", "broken"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(run(&query), result);
    run(&["effort", "manual"]);
    assert_eq!(run(&query)["requested"]["effort"], "medium");
    run(&["effort", "auto"]);
    assert_eq!(run(&query), result);
    run(&["effort", "manual", "--profile"]);
    assert_eq!(run(&query)["requested"]["effort"], "max");
}

#[cfg(unix)]
#[test]
fn automatic_chat_receives_original_task_and_correct_role_levels() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    fake(dir, "claude", r#"printf '%s\n' "$@""#);
    for args in [
        &[
            "mode",
            "direct",
            "claude",
            "--model",
            "opus",
            "--executor",
            "sonnet",
            "--effort",
            "high",
        ][..],
        &["effort", "auto", "--executor-levels", "low,low,medium"],
    ] {
        assert!(cli(dir).args(args).output().unwrap().status.success());
    }
    let chat = |args: &[&str]| {
        let out = cli(dir)
            .env("PATH", dir)
            .arg("chat")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let task = "Rediseña la arquitectura";
    let args = chat(&["--task", task, "--effort", "max"]);
    assert!(args.contains("--effort\nmax\n"));
    assert!(args.contains("\"effort\":\"medium\""));
    assert!(args.ends_with(&format!("--\n{task}\n")));
    assert!(chat(&["--task", "Cambia el título"]).contains("--effort\nlow\n"));
    assert!(chat(&[]).contains("--effort\nhigh\n"));
}

#[cfg(unix)]
#[test]
fn automatic_mixed_team_uses_the_same_decision_as_preview() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    for args in [
        &[
            "mode",
            "team",
            "--coordinator",
            "opencode",
            "--worker",
            "claude",
        ][..],
        &[
            "effort",
            "auto",
            "--levels",
            "default,medium,high",
            "--executor-levels",
            "low,low,medium",
        ],
    ] {
        assert!(cli(dir).args(args).output().unwrap().status.success());
    }
    fake(
        dir,
        "opencode",
        r#"case "$*" in *"opencode-go/test#high"*) ;; *) exit 5;; esac
echo '{"type":"text","part":{"text":"{\"worker\":\"claude\",\"task\":\"Resume\"}"}}'"#,
    );
    fake(
        dir,
        "claude",
        r#"case "$*" in *"--effort medium"*) ;; *) exit 5;; esac
echo '{"type":"result","subtype":"success","is_error":false,"result":"OK"}'"#,
    );
    let task = "Migra el sistema de pagos";
    let out = cli(dir)
        .env("PATH", dir)
        .args([
            "delegate",
            "--text",
            task,
            "--key",
            "auto",
            "--model",
            "opencode-go/test",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let preview = cli(dir).args(["effort", "preview", task]).output().unwrap();
    let history = cli(dir).args(["history", "1"]).output().unwrap();
    let events: serde_json::Value = serde_json::from_slice(&history.stdout).unwrap();
    let decision: serde_json::Value =
        serde_json::from_str(events[1]["detail"].as_str().unwrap()).unwrap();
    assert_eq!(
        decision,
        serde_json::from_slice::<serde_json::Value>(&preview.stdout).unwrap()
    );
}

#[test]
#[cfg(unix)]
#[ignore = "requiere Git y Node"]
fn automatic_single_model_pilot_sends_level_and_replays_without_calling_again() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    for args in [
        &[
            "mode", "direct", "claude", "--model", "sonnet", "--effort", "high",
        ][..],
        &["effort", "auto"],
    ] {
        assert!(cli(dir).args(args).output().unwrap().status.success());
    }
    fake(
        dir,
        "claude",
        r#"case "$*" in *"--agents"*) exit 7;; *"--effort low"*) ;; *) exit 8;; esac
/bin/cat <<'JSON'
{"type":"assistant","message":{"model":"claude-sonnet-5-5","content":[]}}
{"type":"result","subtype":"success","is_error":false,"result":"String(resto).padStart(2, '0')"}
JSON"#,
    );
    let path = std::env::join_paths(
        std::iter::once(dir.to_owned())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let run = || {
        cli(dir)
            .env("PATH", &path)
            .args(["claude-test", "--key", "auto-single"])
            .output()
            .unwrap()
    };
    let first = run();
    assert!(first.status.success(), "{first:?}");
    assert!(String::from_utf8_lossy(&first.stdout).contains("1/2 → 2/2"));
    fake(dir, "claude", "exit 9");
    let replay = run();
    assert!(replay.status.success());
    assert!(String::from_utf8_lossy(&replay.stdout).contains("sin repetir"));
}

fn effort_json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let out = cli(dir)
        .arg("effort")
        .args(args)
        .output()
        .expect("no se pudo ejecutar legion");
    assert!(
        out.status.success(),
        "fallo en effort {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("la salida no es JSON válido")
}

#[test]
fn effort_manual_partial_updates_preserve_other_level_and_scales() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();

    let auto = effort_json(
        dir,
        &[
            "auto",
            "--levels",
            "low,low,high",
            "--executor-levels",
            "medium,high,high",
        ],
    );
    assert_eq!(auto["automatic"], serde_json::json!(true));
    let levels = auto["levels"].clone();
    let executor_levels = auto["executor_levels"].clone();
    assert_eq!(levels, serde_json::json!(["low", "low", "high"]));
    assert_eq!(
        executor_levels,
        serde_json::json!(["medium", "high", "high"])
    );

    let p = effort_json(
        dir,
        &["manual", "--effort", "high", "--executor-effort", "low"],
    );
    assert_eq!(p["automatic"], serde_json::json!(false));
    assert_eq!(p["manual"]["effort"], serde_json::json!("high"));
    assert_eq!(p["manual"]["executor_effort"], serde_json::json!("low"));

    // Sentido 1: solo el principal; el ejecutor se conserva.
    let p = effort_json(dir, &["manual", "--effort", "medium"]);
    assert_eq!(p["manual"]["effort"], serde_json::json!("medium"));
    assert_eq!(p["manual"]["executor_effort"], serde_json::json!("low"));
    assert_eq!(p["levels"], levels);
    assert_eq!(p["executor_levels"], executor_levels);

    // Sentido 2: solo el ejecutor; el principal se conserva.
    let p = effort_json(dir, &["manual", "--executor-effort", "high"]);
    assert_eq!(p["manual"]["effort"], serde_json::json!("medium"));
    assert_eq!(p["manual"]["executor_effort"], serde_json::json!("high"));

    // Auto conserva los niveles manuales.
    let p = effort_json(dir, &["auto"]);
    assert_eq!(p["automatic"], serde_json::json!(true));
    assert_eq!(p["manual"]["effort"], serde_json::json!("medium"));
    assert_eq!(p["manual"]["executor_effort"], serde_json::json!("high"));
    assert_eq!(p["levels"], levels);
    assert_eq!(p["executor_levels"], executor_levels);

    // Manual sin opciones recupera el último ajuste.
    let p = effort_json(dir, &["manual"]);
    assert_eq!(p["automatic"], serde_json::json!(false));
    assert_eq!(p["manual"]["effort"], serde_json::json!("medium"));
    assert_eq!(p["manual"]["executor_effort"], serde_json::json!("high"));
    assert_eq!(effort_json(dir, &["show"]), p);

    // Preview es de solo lectura.
    let out = cli(dir)
        .args(["effort", "preview", "corrige un typo"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(effort_json(dir, &["show"]), p);

    // --profile borra ambos niveles y conserva las escalas.
    let p = effort_json(dir, &["manual", "--profile"]);
    assert_eq!(p["automatic"], serde_json::json!(false));
    assert!(p["manual"]["effort"].is_null());
    assert!(p["manual"]["executor_effort"].is_null());
    assert_eq!(p["levels"], levels);
    assert_eq!(p["executor_levels"], executor_levels);
    assert_eq!(effort_json(dir, &["show"]), p);
}

#[cfg(unix)]
#[test]
fn deepseek_is_direct_only_and_uses_stdin() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let exe = dir.join("dsh");
    fs::write(
        &exe,
        r#"#!/bin/sh
echo call >> calls
echo "$@"
/bin/cat
"#,
    )
    .unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    let run = |args: &[&str]| cli(dir).env("PATH", dir).args(args).output().unwrap();
    assert!(run(&["mode", "direct", "dsh"]).status.success());
    assert!(
        run(&["providers", "deepseek", "--check", "--role", "direct"])
            .status
            .success()
    );
    assert!(
        !run(&["providers", "deepseek", "--role", "chat"])
            .status
            .success()
    );
    assert!(!run(&["chat"]).status.success());
    assert!(!dir.join("calls").exists());
    let out = run(&["chat", "--task", "texto $HOME"]);
    assert!(out.status.success(), "{:?}", out.stderr);
    assert_eq!(
        out.stdout,
        b"--profile headless --approval-policy never -\ntexto $HOME"
    );
    assert_eq!(fs::read_to_string(dir.join("calls")).unwrap(), "call\n");
}

#[test]
#[ignore = "Local Node and Git for D-001, simulated adapters only"]
fn relay_demo_is_disposable_and_preserves_a_single_pending_patch() {
    let root = tempfile::tempdir().unwrap();
    let out = cli(root.path()).arg("relay-demo").output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["state"], "review");
    assert_eq!(report["replayed"], false);
    assert_eq!(report["handoffs"].as_array().unwrap().len(), 6);
    assert_eq!(report["handoffs"][0]["from"], "initial");
    assert!(
        report["handoffs"][1]["answer"]
            .as_str()
            .unwrap()
            .contains("2/2")
    );
    assert_eq!(root.path().read_dir().unwrap().count(), 0);
}

#[test]
#[cfg(unix)]
fn version_inventory_is_local_explicit_and_never_opens_project() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    for id in ["codex", "opencode", "claude", "dsh", "agy"] {
        let path = dir.join(id);
        fs::write(
            &path,
            r#"#!/bin/sh
[ "$#" = 1 ] && [ "$1" = "--version" ] || exit 3
echo called >> "${0%/*}/calls"
echo "v1.2.3 (local)"
echo "private"
"#,
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    for probe in [false, true] {
        let out = cli(dir)
            .env("PATH", dir)
            .args([
                "providers",
                if probe { "--versions" } else { "--installed" },
            ])
            .output()
            .unwrap();
        assert!(out.status.success());
        let rows: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(rows.len(), 5);
        for row in rows {
            assert_eq!(row["version"].as_str(), probe.then_some("1.2.3"));
            assert!(!row.to_string().contains("private\n"));
        }
        assert_eq!(dir.join("calls").exists(), probe);
        assert!(!dir.join("db.sqlite3").exists());
    }
    assert_eq!(
        fs::read_to_string(dir.join("calls"))
            .unwrap()
            .lines()
            .count(),
        5
    );
}

#[cfg(unix)]
#[test]
#[ignore = "Unix process group signals outside the verification sandbox"]
fn provider_descendants_stop_on_bad_chat_and_version_timeout() {
    use std::{fs, os::unix::fs::PermissionsExt, time::Duration};
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let mock = dir.join("opencode");
    fs::write(
        &mock,
        r#"#!/bin/sh
root="$0"
root=${root%/*}
(
    i=0
    while [ ! -f "$root/released" ] && [ "$i" -lt 160 ]; do
        /bin/sleep 0.05
        i=$((i+1))
    done
    echo late > "$root/late"
) </dev/null >/dev/null 2>&1 &
echo ready > "$root/started"
echo malformed
exec /bin/sleep 9
"#,
    )
    .unwrap();
    fs::set_permissions(&mock, fs::Permissions::from_mode(0o700)).unwrap();
    let thread = cli(dir).args(["thread", "new", "audit"]).output().unwrap();
    let id: String = serde_json::from_slice(&thread.stdout).unwrap();
    for version in [false, true] {
        let mut sibling = Command::new("/bin/sleep").arg("12").spawn().unwrap();
        let mut command = cli(dir);
        command.env("PATH", dir);
        if version {
            command.args(["providers", "--versions"]);
        } else {
            command.args([
                "thread",
                "send",
                &id,
                "test",
                "--provider",
                "opencode",
                "--model",
                "opencode/mock",
            ]);
        }
        let output = command.output().unwrap();
        let alive = sibling.try_wait().unwrap().is_none();
        let _ = sibling.kill();
        sibling.wait().unwrap();
        assert!(alive && dir.join("started").exists());
        assert_eq!(output.status.success(), version);
        fs::write(dir.join("released"), "").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(!dir.join("late").exists(), "version={version}");
        fs::remove_file(dir.join("released")).unwrap();
        fs::remove_file(dir.join("started")).unwrap();
    }
}
