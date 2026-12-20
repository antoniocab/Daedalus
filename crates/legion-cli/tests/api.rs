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
    let key = dir.path().join("key");
    fs::write(&key, "test-only\n").unwrap();
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1/", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        for text in [
            json!({"worker":"api","task":"Corrige el valor"}),
            json!([{"file":"src/lib.rs","before":"{ 1 }","after":"{ 2 }"}]),
            json!({"approved":true,"review":"Correcto"}),
        ] {
            let (mut socket, _) = listener.accept().unwrap();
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
            assert_eq!(headers[0], "post /v1/chat/completions http/1.1");
            assert!(headers.contains(&"authorization: bearer test-only".to_owned()));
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
            assert_eq!(body["stop"], json!(["<end>"]));
            let reply=json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":text.to_string()}}]}).to_string();
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",reply.len(),reply).unwrap();
        }
    });
    let cli = |args: &[&str], ok: bool| {
        let out = Command::new(env!("CARGO_BIN_EXE_legion"))
            .env("LEGION_API_BASE_URL", &url)
            .env("LEGION_API_STOP", "<end>")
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
    cli(
        &["mode", "team", "--coordinator", "api", "--worker", "api"],
        true,
    );
    cli(&run, false);
    cli(
        &["mode", "team", "--coordinator", "api", "--participate"],
        true,
    );
    assert!(cli(&run, true).contains("cycle approve"));
    server.join().unwrap();
    assert!(cli(&run, true).contains("sin repetir"));
    assert_eq!(
        fs::read_to_string(root.join("src/lib.rs")).unwrap(),
        original
    );
}
