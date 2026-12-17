"""D-017.2-B1. Real process exclusion in a private temporary directory. No agents."""
import fcntl
import json
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import tempfile
import time
import uuid

BIN = Path(__file__).resolve().parents[1] / "target/release"
CLI = BIN / "legion"
HOST = BIN / "legion-host"


def run(*args, busy=False):
    p = subprocess.run(args, timeout=6, capture_output=True, text=True)
    if busy:
        assert p.returncode and "profile_busy" in p.stderr, (args, p)
    else:
        assert p.returncode == 0, (args, p.stderr)
    return p.stdout


def wait_until(check):
    for _ in range(150):
        if check():
            return
        time.sleep(0.02)
    raise AssertionError("Tiempo agotado")


def other_owner(lock):
    if not lock.exists():
        return False
    with lock.open("rb") as f:
        try:
            fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return True
    return False


with tempfile.TemporaryDirectory(dir="/tmp") as work:
    root = Path(work)
    db = root / "state.sqlite3"
    profile = root / "one"
    lock = root / "state.sqlite3-legion.lock"
    alias = root / "alias.sqlite3"
    cli = [CLI, "--project", root, "--db"]
    host = [HOST, "--profile", profile, "--db", db]
    owner = subprocess.Popen(host)
    try:
        wait_until(lambda: (profile / "host.sock").exists())
        with socket.socket(socket.AF_UNIX) as client:
            client.settimeout(4)
            client.connect(str(profile / "host.sock"))
            hello = dict(version=1, request=str(uuid.uuid4()), command=dict(op="hello"))
            client.sendall(json.dumps(hello).encode() + b"\n")
            assert json.loads(client.makefile("rb").readline())["result"]["pid"] == owner.pid
            run(*cli, db, "goal", "list", busy=True)
            run(*cli, db, "backup", "list", busy=True)
            run(*cli, profile / "diagnostics.sqlite3", "goal", "list", busy=True)
            assert not db.exists() and not (profile / "diagnostics.sqlite3").exists()
            run(*cli, root / "other.sqlite3", "goal", "list")
            run(*cli, db, "doctor")
            run(HOST, "--profile", root / "two", "--db", db, busy=True)
            assert not (root / "two/host.sock").exists()
    finally:
        owner.kill()
        owner.wait(timeout=4)
    run(*cli, db, "goal", "add", "queda guardado")
    alias.symlink_to(db)
    print("OK · host exclusivo antes de abrir SQLite, bases independientes y SIGKILL")

    # Keep a real CLI between acquiring its lease and migrating the schema.
    with sqlite3.connect(db) as hold:
        hold.execute("BEGIN EXCLUSIVE")
        pending = subprocess.Popen([*cli, alias, "goal", "list"], stdout=subprocess.PIPE)
        try:
            wait_until(lambda: other_owner(lock))
            run(*host, busy=True)
            run(*cli, db, "ipc", "--profile", profile, busy=True)
            assert pending.poll() is None
        finally:
            hold.rollback()
            out, _ = pending.communicate(timeout=6)
        assert pending.returncode == 0 and b"queda guardado" in out
    print("OK · CLI primero, ruta alternativa y rechazo inmediato del host")

    before = db.read_bytes()
    run(*cli, db, "ipc", "--profile", profile)
    run(*cli, alias, "goal", "list", busy=True)
    assert db.read_bytes() == before
    wait_until(lambda: not (profile / "host.sock").exists())
    assert "queda guardado" in run(*cli, db, "goal", "list")
    print("OK · arranque desde CLI, liberación automática y datos intactos")

    # Two distinct socket profiles race for the same database.
    with tempfile.TemporaryDirectory(dir="/tmp") as race:
        racers = [subprocess.Popen([HOST, "--profile", Path(race) / n, "--db", db],
                                   stderr=subprocess.PIPE) for n in ("a", "b")]
        try:
            wait_until(lambda: any(p.poll() is not None for p in racers))
            assert sum(p.poll() is None for p in racers) == 1
            loser, = [p for p in racers if p.poll() is not None]
            assert loser.returncode == 75 and b"profile_busy" in loser.stderr.read()
        finally:
            for p in racers:
                if p.poll() is None:
                    p.terminate()
                p.wait(timeout=4)
    print("OK · dos perfiles simultáneos, un único propietario")

    # Real default layout, but never the developer's HOME.
    env = dict(os.environ, HOME=str(root), XDG_DATA_HOME=str(root / "data"))
    default = [CLI, "--project", root]
    subprocess.run([*default, "ipc"], env=env, timeout=6, check=True, stdout=subprocess.DEVNULL)
    p = subprocess.run([*default, "goal", "list"], env=env, timeout=6, capture_output=True)
    assert p.returncode and b"profile_busy" in p.stderr, p
    wait_until(lambda: not list(root.glob("Library/Application Support/Daedalus/ipc/host.sock")) and not (root / "data/Daedalus/ipc/host.sock").exists())
    subprocess.run([*default, "goal", "list"], env=env, timeout=6, check=True, stdout=subprocess.DEVNULL)
    print("OK · perfil y base predeterminados con HOME temporal")
