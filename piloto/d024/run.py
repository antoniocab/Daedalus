"""macOS acceptance. Only temporary projects, no account, no external requests."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import sqlite3
import subprocess as sp
import tempfile
import time
from uuid import UUID, uuid4

HERE = Path(__file__).resolve().parent
GUARD = '(version 1)(allow default)(deny network-outbound (remote ip "*:*") (with send-signal SIGKILL))'
CLI = Path(os.environ.get("CARGO_TARGET_DIR", HERE.parents[1] / "target")).resolve() / "release"


def output(*args):
    return sp.check_output(args, text=True, timeout=5)


def sample(pid):
    # Filter by ancestry, never collect command lines, file names or addresses.
    table = {}
    for line in output("/bin/ps", "-axo", "pid=,ppid=,rss=,%cpu=,time=").splitlines():
        p, parent, rss, cpu, clock = line.split()
        table[int(p)] = int(parent), int(rss), float(cpu), clock
    group = {pid}
    while True:
        new = {p for p, row in table.items() if row[0] in group} - group
        if not new:
            break
        group.update(new)
    # A short-lived child can exit between ps and lsof (partial result, exit 1).
    result = sp.run(["/usr/sbin/lsof", "-nP", "-p", ",".join(map(str, group)), "-Fpft"],
                    text=True, capture_output=True, timeout=5)
    assert result.returncode in (0,1)
    data = result.stdout
    assert f"p{pid}" in data.splitlines()
    assert not any(t in data.splitlines() for t in ("tIPv4", "tIPv6")), "Unexpected IP socket"
    fds = sum(line.startswith("f") and line[1:].isdigit() for line in data.splitlines())
    assert fds > 0
    return group, dict(rss_kib=sum(table[p][1] for p in group),
                       cpu_pct=round(sum(table[p][2] for p in group), 2),
                       processes=len(group), fds=fds, host_cpu=table[pid][3])


def check_dead(pids):
    for pid in pids:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            continue
        raise AssertionError(f"surviving process {pid}")


def seed_graph(tmp, db, env, count):
    # Populate only the disposable catalog, while the host is offline.
    root = tmp / "A"
    root.mkdir()
    sp.run([CLI/"legion", "--db", db, "--project", root, "mode", "direct", "codex"],
           env=env, check=True, stdout=sp.DEVNULL, timeout=15)
    with sqlite3.connect(db) as conn:
        project, = conn.execute("SELECT id FROM projects").fetchone()
        conn.executemany("INSERT INTO facts(project,source,relation,target) VALUES (?,?,?,?)",
                         ((project, f"fixture{i}", "links", f"node{i}") for i in range(count)))


def run(tmp, rounds, interactive, facts=0):
    start = time.monotonic()
    profile, db = tmp/"ipc", tmp/"catalog.sqlite3"
    profile.mkdir(mode=0o700)
    env = dict(PATH=str(tmp), HOME=str(tmp), TMPDIR=str(tmp), LANG="en_US.UTF-8")
    probe = sp.run(["/usr/bin/sandbox-exec", "-p", GUARD, "/usr/bin/nc", "-z", "-w", "1", "127.0.0.1", "1"], env=env)
    assert probe.returncode == -signal.SIGKILL, "IP guard failed calibration"
    shutil.copy(HERE/"agent.py", tmp)
    for name in ("codex", "claude", "opencode"):
        path = tmp/name
        path.write_text(f"""#!/bin/sh
exec /usr/bin/sandbox-exec -p '{GUARD}' /usr/bin/python3 '{tmp}/agent.py' {name} "$@"
""")
        path.chmod(0o700)
    if facts:
        seed_graph(tmp, db, env, facts)
    grants = ["run"]*6 + ["approve"]*2 + ["apply"]*3
    args = [CLI/"legion-host", "--profile", profile, "--db", db]
    for grant in grants*rounds:
        args.extend(["--issue-cycle", grant])
    log = tmp/"stderr"
    with log.open("wb") as err:
        host = sp.Popen(args, stdout=sp.PIPE, stderr=err, env=env, text=True)
    observed = set()
    samples, rests, decisions = [], [], []
    def measure():
        group, metrics = sample(host.pid)
        observed.update(group)
        metrics["db_kib"] = db.stat().st_size // 1024
        samples.append(metrics)
        return metrics

    hold = None
    try:
        tickets = {g:[] for g in grants}
        for grant in grants*rounds:
            tickets[grant].append(str(UUID(host.stdout.readline().strip())))
        all_tickets = [t for group in tickets.values() for t in group]
        # Keep the host alive during manual review, even if the user takes minutes.
        hold = socket.socket(socket.AF_UNIX)
        hold.settimeout(4)
        hold.connect(str(profile/"host.sock"))
        hello = dict(version=1,request=str(uuid4()),command=dict(op="hello"))
        hold.sendall(json.dumps(hello).encode()+b"\n")
        with hold.makefile("rb") as stream:
            assert json.loads(stream.readline(16385))["result"]["pid"] == host.pid

        def call(label, *cmd, permission=None, failure=None):
            proof = tickets[permission].pop() if permission else ""
            args = [CLI/"legion", "--db", db, "--project", tmp/label, "--host-profile", profile, *cmd]
            result = sp.run(args, text=True, capture_output=True, env=env, input=proof+"\n", timeout=15)
            if failure:
                assert result.returncode and failure in result.stderr, (cmd[1], result.returncode)
            elif result.returncode:
                raise RuntimeError(f"{label} {cmd[:2]}: {result.stderr[:220]}")
            return result.stdout

        def contents(label):
            return [(tmp/label/"src"/name).read_text() for name in ("lib.rs","b.rs")]

        for label in "AB":
            root = tmp/label
            (root/"src").mkdir(parents=True)
            for name in ("Cargo.toml", "Cargo.lock"):
                shutil.copy(HERE.parent/"ciclo"/name,root)
            call(label, "mode","team","--coordinator","opencode","--worker","codex","--worker","claude")
            call(label, "cycle","policy","auto",permission="run")
        time.sleep(.5)
        rests.append(measure())
        for n in range(rounds):
            if facts:
                key = f"fixture{n * facts // rounds}"
                hits = json.loads(call("A", "recall", key))
                assert hits and hits[0]["source"] == key
            cancel = n == rounds-1
            ids, originals, proofs = {}, {}, {}
            for name in ["go","calls","A-0","A-1","B-0","B-1"]:
                (tmp/name).unlink(missing_ok=True)
            for label, expected in zip("AB",(7,8)):
                folder = tmp/label/"src"
                (folder/"lib.rs").write_text(f"// {label}\nmod b;\npub fn value() -> u8 {{\n    b::value() + 1\n}}\n#[test]\nfn check() {{\n    assert_eq!(value(), {expected});\n}}\n")
                (folder/"b.rs").write_text(f"// {label}\npub fn value() -> u8 {{\n    1\n}}\n")
                originals[label] = contents(label)
                args = ["cycle","run",f"Corrige ambas funciones {label}","--key",f"same-{n}",
                        "--file","src/lib.rs","--file","src/b.rs","--coordinator-model","opencode-go/test",
                        "--worker","codex","--worker-model","test","--agent","claude/sonnet","--call-budget","4"]
                item = json.loads(call(label,*args,permission="run"))
                ids[label] = str(item["id"])
                duplicate = json.loads(call(label,*args,permission="run"))
                assert duplicate["duplicate"] and duplicate["id"] == item["id"]
            children = [tmp/f"{label}-{i}" for label in "AB" for i in range(2)]
            deadline = time.monotonic()+12
            while not all(p.exists() and p.stat().st_size for p in children):
                if time.monotonic()>deadline:
                    raise RuntimeError("no concurrent workers: "+str([json.loads(call(k,"history",v))[-1]["detail"][:120] for k,v in ids.items()]))
                measure()
                time.sleep(.1)
            pids = {int(p.read_text()) for p in children}
            live, metrics = sample(host.pid)
            samples.append(metrics)
            observed.update(live)
            assert len(pids)==4 and pids <= live
            if cancel:
                call("A","cycle","cancel",ids["A"],permission="run")
                # No cooperative release until both cancelled providers are gone.
                cancelled = {int(p.read_text()) for p in children[:2]}
                deadline = time.monotonic() + 5
                while True:
                    try:
                        check_dead(cancelled)
                        break
                    except AssertionError:
                        if time.monotonic() >= deadline:
                            raise
                        time.sleep(.05)
                live, _ = sample(host.pid)
                assert pids - cancelled <= live, "cancellation crossed project boundary"
                for label, state in (("A", "cancelled"), ("B", "running")):
                    assert json.loads(call(label, "history", ids[label]))[-1]["state"] == state
            (tmp/"go").touch()
            for label, goal in ids.items():
                target = "cancelled" if cancel and label=="A" else "review"
                deadline = time.monotonic()+90
                while True:
                    event = json.loads(call(label,"history",goal))[-1]
                    if event["state"]==target:
                        break
                    assert event["state"]=="running" and time.monotonic()<deadline, event["detail"][:150]
                    measure()
                    time.sleep(.15)
                assert contents(label)==originals[label]
                if target=="review":
                    shown=call(label,"cycle","show",goal)
                    assert "prueba superada" in shown and "verificado" in shown
                    proofs[label]=shown.split(f"cycle approve {goal} ")[1].splitlines()[0]
                    if interactive and not n:
                        print(shown.split("¿Apruebas")[0],flush=True)
            expected_calls = [f"{k}-{op}" for k in "AB" for op in ("plan","0","1","review") if not(cancel and k=="A" and op=="review")]
            assert Counter((tmp/"calls").read_text().splitlines())==Counter(expected_calls)
            accepted = "B" if cancel else "A"
            if interactive and not n:
                answer = input("¿Aplicar A y rechazar B en los proyectos temporales? [yes] ")
                if answer.strip() != "yes":
                    raise SystemExit("Ensayo detenido sin aplicar cambios.")
            for label,goal in ids.items():
                if label==accepted:
                    token=proofs[label]
                    call(label,"cycle","authorize",goal,token,permission="approve")
                    assert contents(label)==originals[label]
                    call(label,"cycle","apply",goal,token,permission="apply")
                    call(label,"cycle","apply",goal,token,permission="apply",failure="not_active")
                    expected=[originals[label][0].replace("+ 1","+ 3"), originals[label][1].replace("    1\n","    4\n" if label=="A" else "    5\n")]
                    assert contents(label)==expected,contents(label)
                    assert sum(e["state"]=="applied" for e in json.loads(call(label,"history",goal)))==1
                else:
                    if not cancel:
                        call(label,"cycle","reject",goal,permission="approve")
                    assert contents(label)==originals[label]
                    assert json.loads(call(label,"history",goal))[-1]["state"]==("cancelled" if cancel else "rejected")
            decisions.append("cancel A / apply B" if cancel else "apply A / reject B")
            time.sleep(.6)
            check_dead(pids)
            rests.append(measure())
            assert rests[-1]["processes"]==1
            print(f"Round {n+1}: {decisions[-1]}",flush=True)
        # Separate growth from reads and connection churn from new durable history.
        for _ in range(100):
            call("B", "history", ids["B"])
        time.sleep(.6)
        after_reads = measure()
        assert after_reads["db_kib"] == rests[-1]["db_kib"]
        assert after_reads["processes"] == 1
    finally:
        if hold is not None:
            hold.close()
        if host.poll() is None:
            host.terminate()
        host.wait(timeout=5)
    check_dead(observed)
    with sqlite3.connect(f"file:{db}?mode=ro",uri=True) as conn:
        assert conn.execute("PRAGMA integrity_check").fetchall()==[("ok",)]
        assert not conn.execute("PRAGMA foreign_key_check").fetchall()
        assert conn.execute("SELECT COUNT(*) FROM projects").fetchone()[0]==2
        records="\n".join(conn.iterdump())+log.read_text()
        assert not any(t in records for t in all_tickets)
        counts = dict(conn.execute("SELECT state,COUNT(*) FROM goals GROUP BY state"))
        assert counts == {"applied":rounds,"cancelled":1,"rejected":rounds-1}
        assert log.stat().st_size == 0
    return dict(seed_facts=facts, seconds=round(time.monotonic()-start,2),goals=counts,decisions=decisions, after_reads=after_reads, samples=len(samples),idle=rests,
                peak={k:max(m[k] for m in samples) for k in ("rss_kib","cpu_pct","processes","fds")},stderr_bytes=log.stat().st_size)


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--rounds",type=int,default=5)
    parser.add_argument("--facts", type=int, default=0, choices=(0, 20000))
    parser.add_argument("--interactive",action="store_true")
    opts=parser.parse_args()
    if not __debug__ or not 2<=opts.rounds<=50:
        parser.error("Use normal Python and 2–50 rounds")
    with tempfile.TemporaryDirectory(dir="/tmp") as work:
        print(json.dumps(run(Path(work).resolve(),opts.rounds,opts.interactive,opts.facts),indent=2))
