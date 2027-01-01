use super::*;
use std::{fs, io::Write, os::unix::fs::PermissionsExt};

pub(super) const FAKE: &str = r#"#!/usr/bin/python3
import sys,json,time,pathlib,os
exe=pathlib.Path(__file__)
name=exe.name
args=sys.argv[1:]
def arg(k):return args[args.index(k)+1]
def emit(**event): print(json.dumps(event),flush=True)
raw=sys.stdin.read()
prompt=json.loads(raw.split('\n',1)[1])
if prompt['message']=='read large':
 (exe.parent/'exact-prompt').write_text(raw)
if prompt['message'] in ('silent','crash','stalled'):
 import subprocess
 subprocess.Popen(['/bin/sh','-c','/bin/sleep 1; echo late > "$1"', 'child', str(exe.parent/'late-child')],
                  stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
if prompt['message']=='stalled':
 import signal
 worker=os.getppid()
 assert worker>1 and os.getpgid(worker)==worker and os.getpgrp()!=worker
 os.kill(worker,signal.SIGSTOP)
 (exe.parent/'stalled').touch()
 time.sleep(1)
 (exe.parent/'late-provider').touch()
 sys.exit(1)
with (exe.parent/'calls').open('a') as f:print(json.dumps(prompt),file=f)
assert not (pathlib.Path.cwd()/'secret.md').exists()
if name=='claude' and prompt['message'] in ('long stop','long finish'):
 for i in range(520):
  emit(type='stream_event',event={'delta':{'type':'text_delta','text':'x'}})
 if prompt['message']=='long stop': time.sleep(20)
 emit(type='result',subtype='success',is_error=False,result='x'*520)
 sys.exit(0)
if prompt['message']=='block':
 for _ in range(500):
  if (exe.parent/'release').exists():break
  time.sleep(.02)
 sys.exit(1)
if prompt['message']=='crash':
 emit(type='item.completed',item={'type':'agent_message','id':'partial','text':'conservado'})
 time.sleep(2)
 (exe.parent/'orphan').touch()
 sys.exit(1)
if prompt['message']=='silent':
 time.sleep(3)
 (exe.parent/'leaked').touch()
 sys.exit(1)
if prompt['message'] in ('short','unfinished'):
 emit(type='text',part={'text':'fragment'})
 if prompt['message']=='short': emit(type='step_finish',part={'reason':'length'})
 sys.exit(0)
if prompt['message']=='bad':
 emit(type='error',error={'code':'rate_limit_exceeded','message':'DO_NOT_PERSIST'})
 sys.exit(1)
if name=='claude':
 assert arg('--model')=='sonnet' and arg('--effort')=='low' and arg('--tools')=='' and '--include-partial-messages' in args
 emit(type='stream_event',event={'delta':{'type':'text_delta','text':'uno'}})
 time.sleep(.35)
 emit(type='result',subtype='success',is_error=False,result='uno dos')
elif name=='opencode':
 assert arg('--format')=='json' and arg('--model')=='opencode-go/test#low' and '--standalone' in args
 assert 'deny' in pathlib.Path('opencode.jsonc').read_text()
 emit(type='text',part={'text':'uno'})
 time.sleep(.35)
 emit(type='text',part={'text':' dos'})
 emit(type='step_finish',part={'reason':'stop'})
elif name=='codex':
 assert '--json' in args and '--ephemeral' in args and arg('--sandbox')=='read-only' and 'model_reasoning_effort="low"' in args
 emit(type='item.completed',item={'type':'reasoning','text':'DO_NOT_PERSIST'})
 emit(type='item.completed',item={'type':'agent_message','id':'a','text':'uno'})
 time.sleep(.35)
 emit(type='item.completed',item={'type':'agent_message','id':'b','text':' dos'})
 emit(type='turn.completed')
else:sys.exit(1)
"#;

fn fixture(n: usize) -> (Host, Vec<String>) {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    for bin in ["codex", "opencode", "claude"] {
        let path = dir.path().join(bin);
        fs::write(&path, FAKE).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fs::write(dir.path().join("secret.md"), "private").unwrap();
    let (child, tickets) = launch_external(dir.path(), n);
    (
        Host {
            dir,
            child,
            ticket: Uuid::nil(),
        },
        tickets,
    )
}

fn run(h: &Host, args: &[&str], proof: Option<&str>, ok: bool) -> Value {
    let mut child = cli::cli(h)
        .arg("--host-profile")
        .arg(h.dir.path())
        .arg("thread")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(ticket) = proof {
        writeln!(child.stdin.take().unwrap(), "{ticket}").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{:?}: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    if out.stdout.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

#[test]
#[ignore = "Unix sockets and simulated provider CLIs"]
fn three_adapters_stream_reconnect_and_share_only_authorized_history() {
    let (h, tickets) = fixture(4);
    let id = run(&h, &["new", "test"], None, true);
    let t = id.as_str().unwrap();
    for (i, (provider, model)) in [
        ("claude", "sonnet"),
        ("opencode", "opencode-go/test"),
        ("codex", "test"),
    ]
    .into_iter()
    .enumerate()
    {
        let key = Uuid::new_v4().to_string();
        let mut args = vec![
            "send",
            t,
            provider,
            "--provider",
            provider,
            "--model",
            model,
            "--effort",
            "low",
            "--key",
            &key,
        ];
        if i == 1 {
            args.push("--history");
        }
        let ack = run(&h, &args, Some(&tickets[i]), true);
        assert_eq!(ack["duplicate"], false);
        if i == 0 {
            run(&h, &args, Some(&tickets[0]), false);
        }
        let mut c = h.raw();
        c.call(json!({"op":"negotiate","requested":{"engine":["workspace","chat"]}}));
        let p = c.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
        let first = c.call(json!({"op":"chat_watch","project":p,"thread":id,"after":ack["seq"]}));
        assert_eq!(first["body"]["text"], "uno", "{first}");
        drop(c);
        let mut reader = h.raw();
        reader.call(json!({"op":"negotiate","requested":{"engine":["chat"]}}));
        let tail =
            reader.call(json!({"op":"chat_watch","project":p,"thread":id,"after":first["seq"]}));
        assert_eq!(tail["body"]["text"], " dos");
        assert_eq!(reader.read()["body"]["kind"], "completed");
        assert_eq!(reader.read()["type"], "end");
        if i == 2 {
            assert_eq!(run(&h, &args, Some(&tickets[3]), true)["duplicate"], true);
        }
    }
    let history = run(&h, &["resume", t], None, true);
    assert_eq!(history["last_seq"], 12);
    assert!(!history.to_string().contains("DO_NOT_PERSIST"));
    let calls = fs::read_to_string(h.dir.path().join("calls"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0]["history"], json!([]));
    assert_eq!(
        calls[1]["history"],
        json!([["user", "claude"], ["assistant", "uno dos"]])
    );
    assert_eq!(calls[2]["history"], json!([]));
}

#[test]
#[ignore = "Unix sockets and simulated provider CLIs"]
fn errors_are_private_and_silent_workers_cancel() {
    let (h, tickets) = fixture(2);
    let id = run(&h, &["new", "test"], None, true);
    let t = id.as_str().unwrap();
    run(
        &h,
        &["send", t, "bad", "--provider", "codex", "--model", "test"],
        Some(&tickets[0]),
        true,
    );
    for _ in 0..100 {
        if run(&h, &["resume", t], None, true)["last_seq"] == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let result = run(&h, &["resume", t], None, true);
    assert_eq!(result["events"][1]["body"]["kind"], "failed");
    assert_eq!(result["events"][1]["body"]["cause"], "quota");
    assert!(!result.to_string().contains("DO_NOT_PERSIST"));
    let ack = run(
        &h,
        &[
            "send",
            t,
            "silent",
            "--provider",
            "claude",
            "--model",
            "sonnet",
        ],
        Some(&tickets[1]),
        true,
    );
    for _ in 0..100 {
        if fs::read_to_string(h.dir.path().join("calls"))
            .unwrap()
            .lines()
            .count()
            == 2
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        fs::read_to_string(h.dir.path().join("calls"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    run(
        &h,
        &["stop", t, "--key", ack["key"].as_str().unwrap()],
        None,
        true,
    );
    std::thread::sleep(Duration::from_millis(3200));
    assert!(!h.dir.path().join("leaked").exists());
    assert!(!h.dir.path().join("late-child").exists());
    assert_eq!(
        run(&h, &["resume", t], None, true)["events"][3]["body"]["kind"],
        "cancelled"
    );
}

#[test]
#[ignore = "Unix sockets and simulated provider CLIs"]
fn external_capability_is_single_turn_and_separate_from_local_chat() {
    let (h, tickets) = fixture(1);
    let mut local = h.raw();
    let hello =
        json!({"op":"negotiate","requested":{"engine":["workspace","chat","external_chat"]}});
    let accepted = local.call(hello.clone());
    assert!(
        !accepted["granted"]["engine"]
            .as_array()
            .unwrap()
            .contains(&json!("external_chat"))
    );
    let p = local.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let t=local.call(json!({"op":"chat","project":p,"operation":{"action":"create","title":"A"}}))["thread"].clone();
    let mut send = json!({"op":"chat","project":p,"operation":{"action":"send_provider","target":{"provider":"codex","model":"test"},"text":"hello","history":false,"key":Uuid::new_v4(),"thread":t}});
    assert_eq!(local.call(send.clone())["code"], "permission_denied");
    let mut client = h.raw();
    let mut auth = hello;
    auth["proof"] = json!(tickets[0]);
    assert_eq!(client.call(auth)["type"], "ready");
    send["operation"]["target"]["model"] = json!("--invalid");
    assert_eq!(client.call(send.clone())["code"], "invalid_request");
    send["operation"]["target"]["model"] = json!("test");
    assert_eq!(client.call(send)["code"], "permission_denied");
    assert!(!h.dir.path().join("calls").exists());
    assert_eq!(
        run(&h, &["resume", t.as_str().unwrap()], None, true)["last_seq"],
        0
    );
}

fn launch_external(path: &Path, n: usize) -> (Child, Vec<String>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_legion-host"))
        .arg("--profile")
        .arg(path)
        .args(std::iter::repeat_n("--issue-chat", n))
        .env("PATH", path)
        .env("HOME", path)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let tickets = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .take(n)
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    assert_eq!(tickets.len(), n);
    (child, tickets)
}

#[test]
#[ignore = "Unix sockets and fake Codex CLI"]
fn host_crash_preserves_external_delta_kills_worker_and_deduplicates() {
    let (mut h, tickets) = fixture(1);
    let id = run(&h, &["new", "interrumpido"], None, true);
    let t = id.as_str().unwrap();
    let key = Uuid::new_v4().to_string();
    let args = [
        "send",
        t,
        "crash",
        "--provider",
        "codex",
        "--model",
        "test",
        "--key",
        &key,
    ];
    let ack = run(&h, &args, Some(&tickets[0]), true);
    let mut reader = h.raw();
    reader.call(json!({"op":"negotiate","requested":{"engine":["workspace","chat"]}}));
    let p = reader.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let delta = reader.call(json!({"op":"chat_watch","project":p,"thread":id,"after":ack["seq"]}));
    assert_eq!(delta["body"]["text"], "conservado");
    h.child.kill().unwrap();
    h.child.wait().unwrap();
    drop(reader);
    let (child, new) = launch_external(h.dir.path(), 2);
    h.child = child;
    let tail = run(&h, &["watch", t, "--after", "2"], None, true);
    assert_eq!(tail["seq"], 3);
    assert_eq!(tail["body"]["kind"], "interrupted");
    assert_eq!(run(&h, &args, Some(&new[0]), true)["duplicate"], true);
    let next = run(
        &h,
        &[
            "send",
            t,
            "again",
            "--provider",
            "codex",
            "--model",
            "test",
            "--effort",
            "low",
            "--history",
        ],
        Some(&new[1]),
        true,
    );
    assert_eq!(next["seq"], 4);
    let out = cli::cli(&h)
        .args(["thread", "watch", t, "--after", "3"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let events = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(events.last().unwrap()["body"]["kind"], "completed");
    let calls = fs::read_to_string(h.dir.path().join("calls")).unwrap();
    assert_eq!(calls.lines().count(), 2);
    let prompt: Value = serde_json::from_str(calls.lines().last().unwrap()).unwrap();
    assert_eq!(prompt["history"], json!([]));
    std::thread::sleep(Duration::from_millis(2100));
    assert!(!h.dir.path().join("orphan").exists());
    assert!(!h.dir.path().join("late-child").exists());
    h.restart();
    let all = run(&h, &["resume", t], None, true);
    assert_eq!(all["last_seq"], 7);
    assert_eq!(all["events"][1]["body"]["text"], "conservado");
}

#[test]
#[ignore = "Unix sockets and both debug binaries"]
fn discovery_uses_host_path_without_starting_an_adapter() {
    let (h, _) = fixture(1);
    let mut c = h.raw();
    c.call(json!({"op":"negotiate","requested":{"engine":["providers"],"permissions":{}}}));
    for (id, model) in [
        ("claude", "sonnet"),
        ("codex", "test"),
        ("opencode", "opencode-go/test"),
    ] {
        let path = h.dir.path().join(id);
        fs::write(
            &path,
            r#"#!/bin/sh
echo called > "${0%/*}/calls"
exit 1
"#,
        )
        .unwrap();
        let reply=c.call(json!({"op":"provider_check","query":{"adapter":id,"role":"chat","model":model,"effort":"low"}}));
        assert_eq!(
            reply["availability"],
            json!({"runtime":"located","model":"unverified"}),
            "{reply}"
        );
    }
    let missing =
        c.call(json!({"op":"provider_check","query":{"adapter":"antigravity","role":"direct"}}));
    assert_eq!(missing["availability"]["runtime"], "missing");
    assert!(!h.dir.path().join("calls").exists());
    assert!(!h.dir.path().join("legion.sqlite3").exists());
}

#[test]
#[ignore = "Unix sockets and simulated provider CLIs"]
fn missing_cli_rejects_before_recording_a_turn() {
    let (h, tickets) = fixture(1);
    fs::rename(h.dir.path().join("claude"), h.dir.path().join("disabled")).unwrap();
    let mut c = h.raw();
    c.call(json!({"op":"negotiate","requested":{"engine":["workspace","chat","external_chat"]},"proof":tickets[0]}));
    let p = c.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let t=c.call(json!({"op":"chat","project":p,"operation":{"action":"create","title":"A"}}))["thread"].clone();
    let reply=c.call(json!({"op":"chat","project":p,"operation":{"action":"send_provider","target":{"provider":"claude","model":"sonnet"},"text":"hello","history":false,"key":Uuid::new_v4(),"thread":t}}));
    assert_eq!(reply["code"], "provider_unavailable", "{reply}");
    assert_eq!(
        run(&h, &["resume", t.as_str().unwrap()], None, true)["last_seq"],
        0
    );
    assert!(!h.dir.path().join("calls").exists());
}

#[test]
#[ignore = "Unix sockets and simulated provider CLIs"]
fn project_turn_requires_explicit_opt_in_and_takes_the_saved_model() {
    let (h, tickets) = fixture(1);
    let status = cli::cli(&h)
        .arg("--host-profile")
        .arg(h.dir.path())
        .args(["mode", "direct", "claude", "--model", "sonnet"])
        .output()
        .unwrap();
    assert!(status.status.success());
    let id = run(&h, &["new", "profile"], None, true);
    let t = id.as_str().unwrap();
    run(
        &h,
        &[
            "send",
            t,
            "test",
            "--provider",
            "project",
            "--effort",
            "low",
        ],
        None,
        false,
    );
    assert!(!h.dir.path().join("calls").exists());
    run(
        &h,
        &[
            "send",
            t,
            "test",
            "--provider",
            "project",
            "--effort",
            "low",
        ],
        Some(&tickets[0]),
        true,
    );
    let out = cli::cli(&h)
        .arg("--host-profile")
        .arg(h.dir.path())
        .args(["thread", "watch", t, "--after", "0"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let saved = run(&h, &["resume", t], None, true);
    assert_eq!(saved["events"][0]["body"]["provider"], "claude/sonnet#low");
    assert_eq!(saved["events"][3]["body"]["kind"], "completed");
    assert_eq!(
        fs::read_to_string(h.dir.path().join("calls"))
            .unwrap()
            .lines()
            .count(),
        1
    );
}

#[test]
#[ignore = "Unix sockets and simulated provider CLIs"]
fn project_relay_shares_only_the_selected_turn_context() {
    let (h, tickets) = fixture(4);
    let id = run(&h, &["new", "relay"], None, true);
    let thread = id.as_str().unwrap();
    let command = || {
        let mut c = cli::cli(&h);
        c.arg("--host-profile").arg(h.dir.path());
        c
    };
    let key = Uuid::new_v4().to_string();
    for (i, (agent, model, summary)) in [
        ("opencode", "opencode-go/test", "initial private message"),
        ("claude", "sonnet", "approved summary only"),
        ("codex", "test", "review the result"),
    ]
    .into_iter()
    .enumerate()
    {
        let mode = if i == 0 {
            vec![
                "mode",
                "team",
                "--coordinator",
                "opencode",
                "--worker",
                "claude",
            ]
        } else {
            vec!["mode", "direct", agent]
        };
        assert!(command().args(mode).output().unwrap().status.success());
        let next = Uuid::new_v4().to_string();
        let mut args = vec![
            "send",
            thread,
            summary,
            "--provider",
            "project",
            "--model",
            model,
            "--effort",
            "low",
            "--key",
            &key,
        ];
        if i == 1 {
            // Same thread and key cannot be relaunched against a new target.
            run(&h, &args, Some(&tickets[3]), false);
        }
        if i > 0 {
            args.pop();
            args.push(&next);
        }
        let ack = run(&h, &args, Some(&tickets[i]), true);
        assert_eq!(ack["duplicate"], false);
        let after = ack["seq"].to_string();
        let output = command()
            .args(["thread", "watch", thread, "--after", &after])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("completed"));
    }
    let calls = fs::read_to_string(h.dir.path().join("calls"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[1]["message"], "approved summary only");
    for call in &calls[1..] {
        assert_eq!(call["history"], json!([]));
        assert!(!call.to_string().contains("initial private message"));
    }
    let saved = run(&h, &["resume", thread], None, true);
    assert_eq!(saved["last_seq"], 12);
    assert_eq!(
        saved["events"][0]["body"]["provider"],
        "opencode-go/test#low"
    );
    assert_eq!(saved["events"][4]["body"]["provider"], "claude/sonnet#low");
    assert_eq!(saved["events"][8]["body"]["provider"], "codex/test#low");
}

#[test]
#[ignore = "Unix socket, standalone host with a simulated provider"]
fn standalone_chat_without_cli() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let path = dir.path();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    let host = path.join("legion-host");
    fs::copy(env!("CARGO_BIN_EXE_legion-host"), &host).unwrap();
    assert!(!path.join("legion").exists());
    fs::write(path.join("codex"), FAKE).unwrap();
    fs::set_permissions(path.join("codex"), fs::Permissions::from_mode(0o700)).unwrap();
    let mut child = Command::new(host)
        .arg("--profile")
        .arg(path)
        .arg("--issue-chat")
        .env("PATH", path)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let ticket = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap()
        .parse()
        .unwrap();
    let h = Host { dir, child, ticket };
    let mut c = h.raw();
    c.call(json!({"op":"negotiate","proof":h.ticket,"requested":{"engine":["workspace","chat","external_chat"]}}));
    let p = c.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let t = c.call(
        json!({"op":"chat","project":p,"operation":{"action":"create","title":"standalone"}}),
    )["thread"]
        .clone();
    let ack=c.call(json!({"op":"chat","project":p,"operation":{"action":"send_provider","target":{"provider":"codex","model":"test","effort":"low"},"text":"hello","history":false,"key":Uuid::new_v4(),"thread":t}}));
    let first = c.call(json!({"op":"chat_watch","project":p,"thread":t,"after":ack["seq"]}));
    assert_eq!(first["body"]["text"], "uno", "{first}");
    assert_eq!(c.read()["body"]["text"], " dos");
    assert_eq!(c.read()["body"]["kind"], "completed");
    assert_eq!(c.read()["type"], "end");
    let actual: Value =
        serde_json::from_slice(&fs::read(h.dir.path().join("calls")).unwrap()).unwrap();
    assert_eq!(
        actual,
        json!({"message":"hello","history":[],"sources":[],"files":[]})
    );
}

#[test]
#[ignore = "Unix sockets and four isolated simulated workers"]
fn saturated_project_disconnect_and_worker_failures_leave_peer_available() {
    use streaming::chat;
    let (h, tickets) = fixture(4);
    let other = tempfile::tempdir().unwrap();
    let mut observer = h.raw();
    let hello =
        json!({"op":"negotiate","requested":{"engine":["workspace","chat","external_chat"]}});
    observer.call(hello.clone());
    let a = observer.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let b = observer.call(json!({"op":"project_open","root":other.path()}))["project"].clone();
    let create = |client: &mut Client, p: &Value| {
        client.call(chat(p, json!({"action":"create","title":"isolated"})))["thread"].clone()
    };
    let mut threads = vec![];
    for ticket in tickets {
        let mut c = h.raw();
        let mut auth = hello.clone();
        auth["proof"] = json!(ticket);
        c.call(auth);
        let t = create(&mut c, &a);
        let send = chat(
            &a,
            json!({"action":"send_provider","target":{"provider":"codex","model":"test"},"text":"block","history":false,"key":Uuid::new_v4(),"thread":t}),
        );
        assert_eq!(c.call(send)["duplicate"], false);
        threads.push(t);
        // Drop the sending connection while its worker is still alive.
    }
    let pending = create(&mut observer, &a);
    let local = |p: &Value, t: &Value| {
        chat(
            p,
            json!({"action":"send_local","thread":t,"key":Uuid::new_v4(),"text":"hello"}),
        )
    };
    let retry = local(&a, &pending);
    assert_eq!(observer.call(retry.clone())["code"], "profile_busy");
    let peer = create(&mut observer, &b);
    assert_eq!(observer.call(local(&b, &peer))["duplicate"], false);
    let wait = |c: &mut Client, p: &Value, t: &Value, kind: &str| {
        let mut after = 1;
        for _ in 0..250 {
            let frame = c.call(chat(p, json!({"action":"event","thread":t,"after":after})));
            if frame["body"]["kind"] == kind {
                return;
            }
            if let Some(seq) = frame["seq"].as_u64() {
                after = seq;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("missing {kind}");
    };
    wait(&mut observer, &b, &peer, "completed");
    fs::write(h.dir.path().join("release"), "").unwrap();
    for t in threads {
        wait(&mut observer, &a, &t, "failed");
    }
    assert_eq!(observer.call(retry)["duplicate"], false);
    wait(&mut observer, &a, &pending, "completed");
}

#[test]
#[ignore = "Unix socket and fake OpenCode CLI"]
fn attachment_consent_binds_the_exact_turn_and_does_not_persist_contents() {
    let (h, tickets) = fixture(4);
    let id = run(&h, &["new", "files"], None, true);
    let t = id.as_str().unwrap();
    let dir = h.dir.path();
    let path = dir.join("notes.md");
    let sentinel = "ATTACHMENT_ONLY_947";
    fs::write(&path, sentinel).unwrap();
    let key = Uuid::new_v4().to_string();
    let base = [
        "send",
        t,
        "--provider",
        "opencode",
        "--model",
        "opencode-go/test",
        "--effort",
        "low",
        "--key",
        &key,
    ];
    let send = |extra: &[&str], ticket: Option<&str>, ok| {
        let mut args = base.to_vec();
        args.extend_from_slice(extra);
        run(&h, &args, ticket, ok)
    };
    let wait = |ack: &Value| {
        let out = cli::cli(&h)
            .arg("--host-profile")
            .arg(dir)
            .args(["thread", "watch", t, "--after", &ack["seq"].to_string()])
            .output()
            .unwrap();
        assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("completed"));
    };
    let draft = || {
        let info = run(&h, &["resume", t], None, true);
        run(
            &h,
            &[
                "draft",
                t,
                "read notes",
                "--attach",
                "notes.md",
                "--revision",
                info["draft_revision"].as_str().unwrap(),
            ],
            None,
            true,
        )
    };
    draft();
    let preview = send(&["--preview"], None, true);
    assert!(!preview.to_string().contains(sentinel));
    assert!(!preview.to_string().contains("notes.md"));
    // A reference alone needs neither file access nor a readable path.
    fs::remove_file(&path).unwrap();
    let ack = run(&h, &base[..base.len() - 2], Some(&tickets[0]), true);
    wait(&ack);
    fs::write(&path, sentinel).unwrap();
    draft();
    let before = run(&h, &["resume", t], None, true);
    assert_eq!(before["events"][0]["body"]["shared_files"], false);
    let preview = send(&["--share-files", "--preview"], None, true);
    let prompt = preview["prompt"].as_str().unwrap();
    assert!(prompt.contains(sentinel));
    let proof = preview["confirmation"].as_str().unwrap();
    let confirmed = ["--share-files", "--confirm-context", proof];
    send(&["--share-files"], None, false);
    send(&confirmed, None, false);
    fs::write(&path, "changed").unwrap();
    send(&confirmed, Some(&tickets[1]), false);
    fs::write(&path, sentinel).unwrap();
    send(
        &["--history", "--share-files", "--confirm-context", proof],
        Some(&tickets[2]),
        false,
    );
    assert_eq!(before, run(&h, &["resume", t], None, true));
    assert_eq!(
        fs::read_to_string(dir.join("calls"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    let ack = send(&confirmed, Some(&tickets[3]), true);
    wait(&ack);
    let events = run(&h, &["resume", t], None, true);
    assert!(!events.to_string().contains(sentinel));
    assert_eq!(
        events["events"][ack["seq"].as_u64().unwrap() as usize - 1]["body"]["shared_files"],
        true
    );
    let history = send(&["next", "--preview", "--history"], None, true);
    assert!(!history.to_string().contains(sentinel));
    let calls = fs::read_to_string(dir.join("calls"))
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["files"], json!([]));
    assert_eq!(
        calls[1],
        serde_json::from_str::<Value>(prompt.split_once('\n').unwrap().1).unwrap()
    );
    assert_eq!(
        calls[1]["files"],
        json!([{"path":"notes.md","text":sentinel}])
    );
    send(
        &[
            "next",
            "--attach",
            "../notes.md",
            "--preview",
            "--share-files",
        ],
        None,
        false,
    );
    send(
        &["next", "--attach", ".env", "--preview", "--share-files"],
        None,
        false,
    );
    std::os::unix::fs::symlink(&path, dir.join("link")).unwrap();
    send(
        &["next", "--attach", "link", "--preview", "--share-files"],
        None,
        false,
    );
    for bytes in [vec![0xff], vec![0], vec![b'a'; 8193]] {
        fs::write(&path, bytes).unwrap();
        send(
            &["next", "--attach", "notes.md", "--preview", "--share-files"],
            None,
            false,
        );
    }
}

#[test]
#[ignore = "Unix socket and fake Codex CLI"]
fn attachment_confirmation_needs_a_ticket_and_replays_only_identical_inputs() {
    let (h, tickets) = fixture(4);
    let session = |ticket: Option<&String>| {
        let mut c = h.raw();
        c.call(json!({"op":"negotiate","proof":ticket,"requested":{"engine":["workspace","chat","external_chat"]}}));
        c
    };
    let mut c = session(Some(&tickets[0]));
    let project = c.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let thread = c.call(
        json!({"op":"chat","project":project,"operation":{"action":"create","title":"turn"}}),
    )["thread"]
        .clone();
    let mut request = json!({"op":"chat","project":project,"operation":{
        "action":"send_provider","target":{"provider":"codex","model":"test","effort":"low"},
        "text":"hello","key":Uuid::new_v4(),"thread":thread,"history":false,"preview":true,
        "context":{"attachments":["file.txt"],"files":[{"path":"file.txt","text":"confirmed"}]}
    }});
    let draft=c.call(streaming::chat(&project,json!({"action":"draft","thread":thread,"revision":Uuid::nil(),"text":"hello","attachments":[]})));
    assert!(draft["revision"].is_string(), "{draft}");
    request["operation"]["draft_revision"] = draft["revision"].clone();
    let preview = c.call(request.clone());
    assert_eq!(preview["type"], "chat_preview");
    request["operation"]["preview"] = json!(false);
    assert_eq!(
        session(Some(&tickets[1])).call(request.clone())["code"],
        "invalid_request"
    );
    request["operation"]["context"]["confirmation"] = preview["confirmation"].clone();
    assert_eq!(
        session(None).call(request.clone())["code"],
        "permission_denied"
    );
    let ack = c.call(request.clone());
    assert_eq!(ack["duplicate"], false, "{ack}");
    let info = c.call(streaming::chat(
        &project,
        json!({"action":"info","thread":thread}),
    ));
    assert_eq!(info["text"], "");
    assert_ne!(info["draft_revision"], draft["revision"]);
    assert_eq!(c.call(request.clone())["code"], "permission_denied");
    assert_eq!(
        session(Some(&tickets[2])).call(request.clone())["duplicate"],
        true
    );
    request["operation"]["context"]["files"][0]["text"] = json!("changed");
    assert_eq!(
        session(Some(&tickets[3])).call(request)["code"],
        "task_conflict"
    );
    c.call(json!({"op":"chat_watch","project":project,"thread":thread,"after":ack["seq"]}));
    while c.read()["type"] != "end" {}
    assert_eq!(
        fs::read_to_string(h.dir.path().join("calls"))
            .unwrap()
            .lines()
            .count(),
        1
    );
}

#[test]
#[ignore = "Unix sockets and simulated provider CLIs"]
fn cancellation_stops_provider_tree_even_when_worker_is_suspended() {
    let (h, tickets) = fixture(1);
    let id = run(&h, &["new", "stalled"], None, true);
    let t = id.as_str().unwrap();
    let ack = run(
        &h,
        &[
            "send",
            t,
            "stalled",
            "--provider",
            "codex",
            "--model",
            "test",
        ],
        Some(&tickets[0]),
        true,
    );
    let stalled = h.dir.path().join("stalled");
    for _ in 0..250 {
        if stalled.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(stalled.exists(), "worker did not suspend");
    run(
        &h,
        &["stop", t, "--key", ack["key"].as_str().unwrap()],
        None,
        true,
    );
    std::thread::sleep(Duration::from_millis(1400));
    assert_eq!(
        run(&h, &["resume", t], None, true)["events"][1]["body"]["kind"],
        "cancelled"
    );
    assert!(!h.dir.path().join("late-provider").exists());
    assert!(!h.dir.path().join("late-child").exists());
}

#[test]
#[ignore = "Unix sockets and simulated provider CLIs"]
fn attachment_frame_boundaries_preserve_exact_consent() {
    let (h, tickets) = fixture(2);
    let id = run(&h, &["new", "limits"], None, true);
    let t = id.as_str().unwrap();
    let dir = h.dir.path();
    let prior = "historial \"citado\" 🐐".repeat(60);
    let ack = run(&h, &["send", t, &prior], None, true);
    let out = cli::cli(&h)
        .args(["thread", "watch", t, "--after", &ack["seq"].to_string()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let base = [
        "send",
        t,
        "read large",
        "--history",
        "--provider",
        "opencode",
        "--model",
        "opencode-go/test",
        "--effort",
        "low",
        "--attach",
        "one.md",
        "--attach",
        "two.md",
        "--share-files",
    ];
    let preview = |ok| {
        let mut args = base.to_vec();
        args.push("--preview");
        run(&h, &args, None, ok)
    };
    let one = "ñ".repeat(3900);
    let two = format!("{}{}", "\\\"\n🐐".repeat(300), "x".repeat(5700));
    assert_eq!((one.len(), two.len()), (7800, 7800));
    fs::write(dir.join("one.md"), &one).unwrap();
    fs::write(dir.join("two.md"), &two).unwrap();
    let before = run(&h, &["resume", t], None, true);
    let allowed = preview(true);
    let prompt = allowed["prompt"].as_str().unwrap();
    assert!(prompt.len() > legion_protocol::MAX_FRAME);
    let expected: Value = serde_json::from_str(prompt.split_once('\n').unwrap().1).unwrap();
    assert_eq!(expected["history"][0][1], prior);
    assert_eq!(
        expected["files"],
        json!([{"path":"one.md","text":one},{"path":"two.md","text":two}])
    );
    // A prompt over the model limit can still fit the transport. Reject it
    // without appending a turn or leaving unread pages on this connection.
    let mut c = h.raw();
    c.call(json!({"op":"negotiate","requested":{"engine":["workspace","chat"]}}));
    let p = c.call(json!({"op":"project_open","root":dir}))["project"].clone();
    let info = json!({"op":"chat","project":p,"operation":{"action":"info","thread":t}});
    let initial = c.call(info.clone());
    let mut req=Request::new(serde_json::from_value(json!({
        "op":"chat","project":p,"operation":{
            "action":"send_provider","target":{"provider":"opencode","model":"opencode-go/test"},
            "text":"read large","history":true,"key":Uuid::new_v4(),"thread":t,"preview":true,
            "context":{"attachments":["two.md"],"files":[{"path":"two.md","text":"\u{1}".repeat(7800)}]}
        }
    })).unwrap());
    req.pages = true;
    c.request = req.request;
    c.stream
        .get_mut()
        .write_all(&req.encode().unwrap())
        .unwrap();
    assert_eq!(c.read()["code"], "invalid_request");
    assert_eq!(c.call(info), initial);
    let mut args = base.to_vec();
    args.extend([
        "--confirm-context",
        allowed["confirmation"].as_str().unwrap(),
    ]);
    fs::write(dir.join("two.md"), "x".repeat(7800)).unwrap();
    run(&h, &args, Some(&tickets[0]), false);
    fs::write(dir.join("two.md"), "x".repeat(8193)).unwrap();
    preview(false);
    fs::write(dir.join("two.md"), "\u{1}".repeat(7800)).unwrap();
    preview(false);
    assert_eq!(before, run(&h, &["resume", t], None, true));
    assert!(!dir.join("calls").exists());
    fs::write(dir.join("two.md"), &two).unwrap();
    let ack = run(&h, &args, Some(&tickets[1]), true);
    let result = cli::cli(&h)
        .args(["thread", "watch", t, "--after", &ack["seq"].to_string()])
        .output()
        .unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("completed")
    );
    assert_eq!(
        fs::read_to_string(dir.join("exact-prompt")).unwrap(),
        prompt
    );
    assert_eq!(
        serde_json::from_str::<Value>(&fs::read_to_string(dir.join("calls")).unwrap()).unwrap(),
        expected
    );
}

#[test]
#[ignore = "Unix socket and loopback Ollama simulator"]
fn cancelled_hosted_api_unloads_before_releasing_lease() {
    check_hosted_unload(true);
}

#[test]
#[ignore = "Unix socket and loopback Ollama simulator"]
fn completed_hosted_api_unloads_before_releasing_lease() {
    check_hosted_unload(false);
}

fn check_hosted_unload(cancel: bool) {
    use std::{
        io::Read,
        net::{TcpListener, TcpStream},
        time::Instant,
    };
    fn request(listener: &TcpListener) -> (TcpStream, String, Value) {
        let start = Instant::now();
        let mut socket = loop {
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        && start.elapsed() < Duration::from_secs(5) =>
                {
                    std::thread::sleep(Duration::from_millis(20))
                }
                Err(e) => panic!("missing local request: {e}"),
            }
        };
        socket.set_nonblocking(false).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut reader = BufReader::new(&mut socket);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let mut size = None;
        for header in reader.by_ref().lines() {
            let header = header.unwrap().to_ascii_lowercase();
            if header.is_empty() {
                break;
            }
            if let Some(len) = header.strip_prefix("content-length:") {
                size = Some(len.trim().parse::<usize>().unwrap());
            }
        }
        let mut bytes = vec![0; size.unwrap()];
        reader.read_exact(&mut bytes).unwrap();
        (socket, line, serde_json::from_slice(&bytes).unwrap())
    }
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_legion-host"))
        .arg("--profile")
        .arg(dir.path())
        .arg("--issue-chat")
        .env_clear()
        .env("HOME", dir.path())
        .env("PATH", dir.path())
        .env(
            "LEGION_API_BASE_URL",
            format!("http://{}/v1", listener.local_addr().unwrap()),
        )
        .env("LEGION_OLLAMA_UNLOAD", "1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let ticket = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    let h = Host {
        dir,
        child,
        ticket: Uuid::nil(),
    };
    let id = run(&h, &["new", "ollama"], None, true);
    let t = id.as_str().unwrap();
    let ack = run(
        &h,
        &["send", t, "ping", "--provider", "api", "--model", "test"],
        Some(&ticket),
        true,
    );
    let (mut pending, line, _) = request(&listener);
    assert!(line.starts_with("POST /v1/chat/completions "));
    if cancel {
        run(
            &h,
            &["stop", t, "--key", ack["key"].as_str().unwrap()],
            None,
            true,
        );
    } else {
        let reply=json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"ok"}}]}).to_string();
        write!(
            pending,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
            reply.len()
        )
        .unwrap();
    }
    let (mut unload, line, body) = request(&listener);
    assert!(line.starts_with("POST /api/generate "));
    assert_eq!(body, json!({"model":"test","keep_alive":0,"stream":false}));
    let lease = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(h.dir.path().join(".legion-local-api.lock"))
        .unwrap();
    assert!(matches!(
        lease.try_lock(),
        Err(fs::TryLockError::WouldBlock)
    ));
    unload
        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        .unwrap();
    let start = Instant::now();
    while lease.try_lock().is_err() {
        assert!(start.elapsed() < Duration::from_secs(4));
        std::thread::sleep(Duration::from_millis(20));
    }
    let result = cli::cli(&h)
        .args(["thread", "watch", t, "--after", &ack["seq"].to_string()])
        .output()
        .unwrap();
    let expected = if cancel { "cancelled" } else { "completed" };
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains(expected),
        "{result:?}"
    );
    assert!(listener.accept().is_err(), "unexpected repeated unload");
}

#[test]
#[ignore = "Unix host and synthetic attachment"]
fn attachment_warning_keeps_the_preview_machine_readable() {
    let (h, _) = fixture(1);
    let id = run(&h, &["new", "warning"], None, true);
    let dir = h.dir.path();
    fs::create_dir(dir.join(".kube")).unwrap();
    fs::write(dir.join(".kube/config"), "synthetic-only-213").unwrap();
    let preview = cli::cli(&h)
        .arg("--host-profile")
        .arg(dir)
        .args([
            "thread",
            "send",
            id.as_str().unwrap(),
            "read",
            "--provider",
            "codex",
            "--model",
            "test",
            "--attach",
            ".kube/config",
            "--share-files",
            "--preview",
        ])
        .output()
        .unwrap();
    let warning = String::from_utf8_lossy(&preview.stderr);
    assert!(preview.status.success(), "{warning}");
    assert!(warning.contains("credenciales") && warning.contains("texto completo"));
    assert!(!warning.contains("synthetic-only-213") && !warning.contains(".kube"));
    let data: Value = serde_json::from_slice(&preview.stdout).unwrap();
    assert!(
        data["prompt"]
            .as_str()
            .unwrap()
            .contains("synthetic-only-213")
    );
    assert!(data["confirmation"].is_string());
    assert!(!dir.join("calls").exists());
}

#[test]
#[ignore = "Unix sockets and simulated provider CLIs"]
fn incomplete_chat_preserves_deltas_but_only_complete_answers_enter_history() {
    let (h, tickets) = fixture(3);
    let id = run(&h, &["new", "limits"], None, true);
    let t = id.as_str().unwrap();
    for (ticket, (text, end)) in tickets.iter().zip([
        ("short", "truncated"),
        ("unfinished", "failed"),
        ("opencode", "completed"),
    ]) {
        let ack = run(
            &h,
            &[
                "send",
                t,
                text,
                "--provider",
                "opencode",
                "--model",
                "opencode-go/test",
                "--effort",
                "low",
                "--history",
            ],
            Some(ticket),
            true,
        );
        let cursor = ack["seq"].as_i64().unwrap();
        let out = cli::cli(&h)
            .arg("--host-profile")
            .arg(h.dir.path())
            .args(["thread", "watch", t, "--after", &cursor.to_string()])
            .output()
            .unwrap();
        assert!(out.status.success());
        let r = run(
            &h,
            &["resume", t, "--after", &cursor.to_string()],
            None,
            true,
        );
        let events = r["events"].as_array().unwrap();
        let last = &events.last().unwrap()["body"];
        assert_eq!(last["kind"], end, "{r}");
        if end != "completed" {
            assert_eq!(events[0]["body"]["text"], "fragment");
        }
        if end == "failed" {
            assert_eq!(last["cause"], "incomplete");
        }
    }
    let log = fs::read_to_string(h.dir.path().join("calls")).unwrap();
    for line in log.lines() {
        assert_eq!(
            serde_json::from_str::<Value>(line).unwrap()["history"],
            json!([])
        );
    }
}

#[test]
#[ignore = "Unix sockets and simulated provider CLIs"]
fn selected_turns_need_consent_and_exclude_unselected_messages() {
    let (h, tickets) = fixture(6);
    let id = run(&h, &["new", "selection"], None, true);
    let other = run(&h, &["new", "other"], None, true);
    let mut c = h.raw();
    c.call(json!({"op":"negotiate","proof":tickets[0],"requested":{"engine":["workspace","chat","external_chat","memory"]}}));
    let project = c.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let keys = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    for (key, text) in keys.iter().zip(["first", "PRIVATE", "last"]) {
        let ack=c.call(json!({"op":"chat","project":project,"operation":{"action":"send_local","thread":id,"key":key,"text":text}}));
        assert_eq!(ack["type"], "chat_accepted", "{ack}");
        c.call(json!({"op":"chat_watch","project":project,"thread":id,"after":ack["seq"]}));
        while c.read()["type"] != "end" {}
    }
    let mut request = json!({"op":"chat","project":project,"operation":{
        "action":"send_provider","target":{"provider":"codex","model":"test","effort":"low"},
        "text":"now","key":Uuid::new_v4(),"thread":id,"history":false,"preview":true,
        "context":{"selected":[keys[2],keys[0]]}
    }});
    let history_only = c.call(request.clone());
    assert!(history_only["prompt"].as_str().unwrap().contains("first"));
    let fact = c.call(json!({"op":"memory","project":project,"operation":{"action":"remember","source":"Daedalus","relation":"uses","target":"Legion"}}));
    assert!(fact["id"].is_number(), "{fact}");
    request["operation"]["context"]["recall"] = json!("Daedalus");
    request["operation"]["context"]["attachments"] = json!(["note.md"]);
    request["operation"]["context"]["files"] =
        json!([{"path":"note.md","text":"approved snapshot"}]);
    let mut restricted = h.raw();
    restricted.call(json!({"op":"negotiate","requested":{"engine":["workspace","chat"]}}));
    assert_eq!(
        restricted.call(request.clone())["code"],
        "permission_denied"
    );
    let preview = c.call(request.clone());
    let prompt = preview["prompt"].as_str().expect("preview");
    assert!(prompt.contains("approved snapshot") && prompt.contains("Daedalus"));
    assert!(!prompt.contains("PRIVATE"));
    assert!(prompt.find("first").unwrap() < prompt.find("last").unwrap());
    for (field, value) in [
        ("thread", other),
        ("history", json!(true)),
        ("context", json!({"selected":[keys[0],keys[0]]})),
        ("context", json!({"selected":[Uuid::new_v4()]})),
    ] {
        let mut bad = request.clone();
        bad["operation"][field] = value;
        assert_eq!(c.call(bad)["code"], "invalid_request");
    }
    request["operation"]["preview"] = json!(false);
    assert_eq!(c.call(request.clone())["code"], "invalid_request");
    request["operation"]["context"]["confirmation"] = preview["confirmation"].clone();
    let mut changed = request.clone();
    changed["operation"]["context"]["selected"] = json!([keys[1]]);
    let send = |i: usize, req: Value| {
        let mut client = h.raw();
        client.call(json!({"op":"negotiate","proof":tickets[i],"requested":{"engine":["workspace","chat","external_chat","memory"]}}));
        client.call(req)
    };
    assert_eq!(send(1, changed)["code"], "task_conflict");
    let mut changed = request.clone();
    changed["operation"]["context"]["files"][0]["text"] = json!("changed");
    assert_eq!(send(3, changed)["code"], "task_conflict");
    let mut changed = request.clone();
    changed["operation"]["target"]["model"] = json!("other");
    assert_eq!(send(4, changed)["code"], "task_conflict");
    let added = c.call(json!({"op":"memory","project":project,"operation":{"action":"remember","source":"Daedalus","relation":"uses","target":"SQLite"}}));
    assert_eq!(send(5, request.clone())["code"], "task_conflict");
    c.call(
        json!({"op":"memory","project":project,"operation":{"action":"forget","id":added["id"]}}),
    );
    let ack = send(2, request);
    assert_eq!(ack["duplicate"], false, "{ack}");
    c.call(json!({"op":"chat_watch","project":project,"thread":id,"after":ack["seq"]}));
    while c.read()["type"] != "end" {}
    let actual = fs::read_to_string(h.dir.path().join("calls")).unwrap();
    assert!(!actual.contains("PRIVATE"));
    assert_eq!(
        serde_json::from_str::<Value>(&actual).unwrap(),
        serde_json::from_str::<Value>(prompt.lines().last().unwrap()).unwrap()
    );
}

#[test]
#[ignore = "Unix socket and simulated Claude CLI"]
fn long_stream_reconnect_stop_and_select_completed_turn() {
    use streaming::chat;
    let (h, tickets) = fixture(2);
    let connect = |ticket: Option<&String>| {
        let mut c = h.raw();
        c.call(json!({"op":"negotiate","proof":ticket,"requested":{"engine":["workspace","chat","external_chat"]}}));
        c
    };
    let mut c = connect(None);
    let p = c.call(json!({"op":"project_open","root":h.dir.path()}))["project"].clone();
    let t = c.call(chat(&p, json!({"action":"create","title":"long"})))["thread"].clone();
    let target = json!({"provider":"claude","model":"sonnet","effort":"low"});
    let info = || chat(&p, json!({"action":"info","thread":t}));
    for (i, text) in ["long stop", "long finish"].into_iter().enumerate() {
        let key = Uuid::new_v4();
        let ack=connect(Some(&tickets[i])).call(chat(&p,json!({"action":"send_provider","target":target,"thread":t,"key":key,"history":false,"text":text})));
        assert_eq!(ack["type"], "chat_accepted", "{ack}");
        let start = ack["seq"].as_i64().unwrap();
        let mut new_client = connect(None);
        let deadline = std::time::Instant::now() + Duration::from_secs(12);
        let snapshot = loop {
            let frame = new_client.call(info());
            if frame["last_seq"].as_i64().unwrap() >= start + 520 + i as i64 {
                break frame;
            }
            assert!(std::time::Instant::now() < deadline, "{frame}");
            std::thread::sleep(Duration::from_millis(40));
        };
        assert_eq!(snapshot["replay_after"], start - 1, "{snapshot}");
        let first = new_client.call(chat(
            &p,
            json!({"action":"event","thread":t,"after":snapshot["replay_after"]}),
        ));
        assert_eq!(first["body"]["request"], json!(key));
        if i == 0 {
            assert_eq!(snapshot["active_request"], json!(key));
            let stop = new_client.call(chat(&p, json!({"action":"cancel","thread":t,"key":key})));
            assert_ne!(stop["type"], "error", "{stop}");
            assert!(new_client.call(info())["active_request"].is_null());
        } else {
            assert!(snapshot["active_request"].is_null());
            let preview=new_client.call(chat(&p,json!({"action":"send_provider","thread":t,"target":target,"key":Uuid::new_v4(),"text":"next","preview":true,"history":false,"context":{"selected":[key]}})));
            let prompt = preview["prompt"]
                .as_str()
                .unwrap_or_else(|| panic!("{preview}"));
            assert!(prompt.contains("long finish") && prompt.contains(&"x".repeat(520)));
            assert!(!prompt.contains("long stop"));
        }
    }
    assert_eq!(
        fs::read_to_string(h.dir.path().join("calls"))
            .unwrap()
            .lines()
            .count(),
        2
    );
}
