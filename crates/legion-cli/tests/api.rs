#![cfg(target_os = "macos")]
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    process::Command,
    thread,
    time::Duration,
};

#[test]
#[ignore = "Uses a local mock HTTP server and the macOS verification sandbox"]
fn one_connection_for_three_roles() {
    cycle(false)
}
#[test]
#[ignore = "Local mock server plus simulated OpenCode and Codex"]
fn local_coordinator_opencode_worker_codex_review() {
    cycle(true)
}
fn cycle(mixed: bool) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    fs::create_dir_all(root.join("src")).unwrap();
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
    if mixed {
        for name in ["opencode", "codex"] {
            let path = root.join(name);
            fs::write(&path,r###"#!/usr/bin/python3
import sys,json,pathlib
exe=pathlib.Path(__file__)
msg=sys.stdin.read()
with (exe.parent/'calls').open('a') as log:print(exe.name,file=log)
if exe.name=='opencode':
 assert 'PRIVATE_PLAN' in msg
 print(json.dumps(dict(type='text',part=dict(text=json.dumps([dict(file='src/lib.rs',before='{ 1 }',after='{ 2 }')])))))
else:
 assert 'PRIVATE_PLAN' not in msg and 'read-only' in sys.argv
 assert set(json.loads(msg.split('\n',1)[1]))=={'objetivo','diff','pruebas'}
 pathlib.Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text(json.dumps(dict(approved=True,review='OK')))
"###).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
    }
    let key = dir.path().join("key");
    fs::write(&key, "test-only\n").unwrap();
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1/", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let messages = if mixed {
            vec![
                json!({"worker":"opencode","task":"PRIVATE_PLAN"}),
                Value::Null,
            ]
        } else {
            vec![
                json!({"worker":"api","task":"Corrige el valor"}),
                json!([{"file":"src/lib.rs","before":"{ 1 }","after":"{ 2 }"}]),
                json!({"approved":true,"review":"Correcto"}),
                Value::Null,
            ]
        };
        for text in messages {
            let mut socket = accept(&listener);
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&socket);
            let headers: Vec<_> = reader
                .by_ref()
                .lines()
                .map(Result::unwrap)
                .take_while(|line| !line.is_empty())
                .map(|line| line.to_ascii_lowercase())
                .collect();

            let len = headers
                .iter()
                .find_map(|s| s.strip_prefix("content-length: "))
                .unwrap()
                .parse()
                .unwrap();
            let mut bytes = vec![0; len];
            reader.read_exact(&mut bytes).unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["model"], "local/test:q2");
            assert_eq!(body["stream"], false);
            if text.is_null() {
                assert_eq!(headers[0], "post /api/generate http/1.1");
                assert!(!headers.iter().any(|h| h.starts_with("authorization:")));
                assert_eq!(body["keep_alive"], 0);
                write!(socket, "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").unwrap();
                continue;
            }
            assert_eq!(headers[0], "post /v1/chat/completions http/1.1");
            assert!(headers.contains(&"authorization: bearer test-only".to_owned()));
            assert_eq!(body["max_tokens"], 4096);
            assert_eq!(body["stop"], json!(["<end>"]));
            let reply=json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":text.to_string()}}]}).to_string();
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",reply.len(),reply).unwrap();
        }
    });
    let cli = |args: &[&str], ok: bool| {
        let out = Command::new(env!("CARGO_BIN_EXE_legion"))
            // Keep the mock server independent of any active local model lease.
            .env("HOME", dir.path())
            .env("PATH", &root)
            .env("LEGION_API_BASE_URL", &url)
            .env("LEGION_API_STOP", "<end>")
            .env("LEGION_OLLAMA_UNLOAD", "1")
            .env("LEGION_LOCAL_TIMEOUT_SECS", "10")
            .env("LEGION_API_MAX_TOKENS", "4096")
            .env("LEGION_API_KEY_FILE", &key)
            .arg("--project")
            .arg(&root)
            .arg("--db")
            .arg(dir.path().join("test.sqlite3"))
            .args(args)
            .output()
            .unwrap();
        let report = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!report.contains("test-only"));
        assert_eq!(out.status.success(), ok, "{args:?} {report}");
        report
    };
    let run = [
        "cycle",
        "run",
        "Corrige el valor",
        "--key",
        "test-api",
        "--file",
        "src/lib.rs",
        "--coordinator-model",
        "local/test:q2",
        "--worker",
        "api",
        "--worker-model",
        "local/test:q2",
        "--attempts",
        "1",
    ];
    let mut run = run.to_vec();
    if mixed {
        run[10] = "opencode";
        run[12] = "opencode-go/test";
        run.extend(["--reviewer", "codex/test", "--share-diff"]);
        cli(
            &[
                "mode",
                "team",
                "--coordinator",
                "api",
                "--worker",
                "opencode",
                "--worker",
                "codex",
            ],
            true,
        );
        assert!(cli(&run, true).contains("codex/test"));
        assert_eq!(
            fs::read_to_string(root.join("calls")).unwrap(),
            "opencode\ncodex\n"
        );
    } else {
        cli(
            &["mode", "team", "--coordinator", "api", "--worker", "api"],
            true,
        );
        cli(&run, false);
        run.push("--participate");
        assert!(cli(&run, true).contains("Autorrevisión"));
        assert!(cli(&["mode", "plan"], true).contains("coordinate_only"));
    }
    server.join().unwrap();
    assert!(cli(&run, true).contains("sin repetir"));
    assert_eq!(
        fs::read_to_string(root.join("src/lib.rs")).unwrap(),
        original
    );
}

fn accept(listener: &TcpListener) -> std::net::TcpStream {
    listener.set_nonblocking(true).unwrap();
    let start = std::time::Instant::now();
    loop {
        match listener.accept() {
            Ok((socket, _)) => {
                socket.set_nonblocking(false).unwrap();
                return socket;
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    && start.elapsed() < Duration::from_secs(20) =>
            {
                thread::sleep(Duration::from_millis(10))
            }
            Err(e) => panic!("mock listener: {e}"),
        }
    }
}

#[test]
#[ignore = "Uses a local mock HTTP server"]
fn timeout_unloads_and_releases_cross_process_lock() {
    use std::process::Stdio;
    let tmp = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let cli = |db: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_legion"));
        cmd.env("HOME", tmp.path())
            .env_remove("LEGION_API_KEY_FILE")
            .env("LEGION_API_BASE_URL", &url)
            .env("LEGION_LOCAL_TIMEOUT_SECS", "2")
            .env("LEGION_OLLAMA_UNLOAD", "1")
            .arg("--project")
            .arg(tmp.path())
            .arg("--db")
            .arg(tmp.path().join(db))
            .arg("thread");
        cmd
    };
    let turn = |db: &str| {
        let out = cli(db).args(["new", "Test"]).output().unwrap();
        let id: String = serde_json::from_slice(&out.stdout).unwrap();
        let mut cmd = cli(db);
        cmd.args(["send", &id, "ping", "--provider", "api", "--model", "test"])
            .stderr(Stdio::piped())
            .stdout(Stdio::piped());
        cmd
    };
    let mut second = turn("two");
    let first = turn("one").spawn().unwrap();
    let _blocked = accept(&listener);
    let denied = second.output().unwrap();
    assert!(
        String::from_utf8_lossy(&denied.stderr).contains("en curso"),
        "{denied:?}"
    );
    let mut unload = accept(&listener);
    let mut line = String::new();
    BufReader::new(&unload).read_line(&mut line).unwrap();
    assert!(line.starts_with("POST /api/generate "));
    write!(unload, "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").unwrap();
    let result = first.wait_with_output().unwrap();
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("agotado tras 2 s"),
        "{result:?}"
    );
    fs::File::open(tmp.path().join(".legion-local-api.lock"))
        .unwrap()
        .try_lock()
        .unwrap();
}
