#![cfg(unix)]
#![forbid(unsafe_code)]
use legion_protocol::{Request, Response, line, send};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader},
    os::unix::net::UnixStream,
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};
use uuid::Uuid;
mod acceptance;
mod capabilities;
mod cli;
mod desktop;
mod files;
mod git;
mod handshake;
mod instances;
mod permissions;
mod project;
mod providers;
mod recovery;
mod session;
mod streaming;
mod terminal;
#[cfg(target_os = "macos")]
mod tools_acceptance;
mod usage;
mod workspace;

struct Host {
    dir: tempfile::TempDir,
    child: Child,
    ticket: Uuid,
}
struct Client {
    stream: BufReader<UnixStream>,
    request: Uuid,
}

fn launch(path: &Path) -> (Child, Uuid) {
    launch_paced(path, 0)
}
fn launch_paced(path: &Path, ms: u64) -> (Child, Uuid) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_legion-host"))
        .arg("--profile")
        .arg(path)
        .arg("--cabra-delay-ms")
        .arg(ms.to_string())
        .arg("--issue-approval")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut buf = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut buf)
        .unwrap();
    (child, buf.trim().parse().unwrap())
}
fn host() -> Host {
    paced_host(0)
}
fn paced_host(ms: u64) -> Host {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let (child, ticket) = launch_paced(dir.path(), ms);
    Host { dir, child, ticket }
}
impl Host {
    fn restart(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        (self.child, self.ticket) = launch(self.dir.path());
    }
    fn raw(&self) -> Client {
        let socket = UnixStream::connect(self.dir.path().join("host.sock")).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        Client {
            stream: BufReader::new(socket),
            request: Uuid::nil(),
        }
    }
    fn connect(&self) -> Client {
        let mut client = self.raw();
        assert_eq!(client.call(json!({"op":"hello"}))["pid"], self.child.id());
        client
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Client {
    fn call(&mut self, command: Value) -> Value {
        self.version(command, legion_protocol::VERSION)
    }
    fn version(&mut self, command: Value, version: u16) -> Value {
        let mut req = Request::new(serde_json::from_value(command).unwrap());
        req.version = version;
        self.request = req.request;
        send(self.stream.get_mut(), &req).unwrap();
        self.read()
    }
    fn read(&mut self) -> Value {
        let body = line(&mut self.stream).unwrap().unwrap();
        let reply: Response = serde_json::from_slice(&body).unwrap();
        assert_eq!(reply.request, Some(self.request));
        assert_eq!(reply.version, 1);
        serde_json::to_value(reply.result).unwrap()
    }
}
mod relay;
