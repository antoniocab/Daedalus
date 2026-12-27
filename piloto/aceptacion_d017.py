"""D-017 · Real Unix sockets, isolated profile. No external agents, credentials or user databases."""
import json
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
from uuid import uuid4

BIN = Path(__file__).resolve().parents[1] / "target/release"
APP = BIN.parent / "DaedalusDiagnostic.app/Contents/MacOS/DaedalusDiagnostic"


def uid():
    return str(uuid4())


def wait_for(predicate):
    for _ in range(150):
        if predicate():
            return
        time.sleep(0.03)
    raise AssertionError("Tiempo agotado")


class Client:
    def __init__(self):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(4)
        self.socket.connect(str(endpoint))
        self.reader = self.socket.makefile("rb")

    def close(self):
        self.reader.close()
        self.socket.close()

    def call(self, op, version=1, **args):
        self.request = uid()
        message = dict(version=version, request=self.request, command=dict(op=op, **args))
        self.socket.sendall(json.dumps(message).encode() + b"\n")
        return self.read()

    def read(self):
        msg = json.loads(self.reader.readline())
        assert msg["version"] == 1
        assert msg["request"] == self.request or msg["result"].get("code") == "invalid_request"
        return msg["result"]

    def hello(self):
        info = self.call("hello")
        assert info["type"] == "ready" and "diagnostic.watch" in info["capabilities"]
        return info["pid"]

    def events(self, project, task, after=0):
        item = self.call("watch", project=project, task=task, after=after)
        while item["type"] != "end":
            assert item["type"] == "event" and item["project"] == project and item["task"] == task
            assert item["seq"] > after and item["time_ms"] > 0
            after = item["seq"]
            yield item
            item = self.read()


def ready(pid):
    try:
        client = Client()
    except (FileNotFoundError, ConnectionRefusedError):
        return False
    try:
        return client.hello() == pid
    finally:
        client.close()


def launch():
    child = subprocess.Popen([BIN / "legion-host", "--profile", profile])
    children.append(child)
    return child


def probe():
    # The diagnostic bundle has no dependency on a command interpreter or toolchain.
    return subprocess.check_output([APP, "--probe", "--profile", profile],
                                   env={**os.environ, "PATH": "/nonexistent"}, text=True, timeout=9)


with tempfile.TemporaryDirectory(dir="/tmp") as work:
    profile = Path(work) / "ipc"
    endpoint = profile / "host.sock"
    db = profile / "diagnostics.sqlite3"
    children = []
    project, other, thread, task = (uid() for _ in range(4))
    job = dict(project=project, thread=thread, task=task)
    try:
        profile.mkdir(mode=0o755)
        profile.chmod(0o755)
        denied = subprocess.run([BIN / "legion-host", "--profile", profile], capture_output=True, timeout=3)
        assert denied.returncode and b"0700" in denied.stderr
        profile.chmod(0o700)
        pair = [launch(), launch()]
        wait_for(lambda: endpoint.exists() and any(p.poll() == 0 for p in pair))
        owner, = [p for p in pair if p.poll() is None]
        assert endpoint.stat().st_mode & 0o077 == 0
        a, b = Client(), Client()
        assert a.hello() == b.hello() == owner.pid
        cli = json.loads(subprocess.check_output([BIN / "legion", "ipc", "--profile", profile]))
        assert cli["result"]["pid"] == owner.pid
        for op, version, expected in [("hello", 2, "incompatible_version"),
                                      ("start", 1, "hello_required"), ("approve", 1, "invalid_request")]:
            x = Client()
            if op == "approve":
                x.hello()
            assert x.call(op, version, **(job if op == "start" else {}))["code"] == expected
            x.close()
        assert not db.exists()
        print("OK · propietario único, permisos, negociación y denegación sin escrituras")
        assert not a.call("start", **job)["duplicate"]
        assert b.call("start", **job)["duplicate"]
        assert b.call("start", **{**job, "thread": uid()})["code"] == "task_conflict"
        assert b.call("watch", project=other, task=task, after=0)["code"] == "unknown_task"
        first = a.call("watch", project=project, task=task, after=0)
        assert first["state"] == "running" and first["thread"] == thread
        a.close()
        a = Client()
        a.hello()
        assert not b.call("start", **{**job, "project": other})["duplicate"]
        assert b.call("cancel", project=other, task=task)["type"] == "accepted"
        events = list(a.events(project, task, first["seq"]))
        assert [e["state"] for e in events] == ["checking", "completed"]
        assert list(b.events(other, task))[-1]["state"] == "cancelled"
        assert list(b.events(project, task, events[-1]["seq"])) == []
        print("OK · dos proyectos, deduplicación, cancelación y reconexión por secuencia")
        interrupted = {**job, "task": uid()}
        assert not a.call("start", **interrupted)["duplicate"]
        owner.kill()
        owner.wait(timeout=3)
        a.close()
        b.close()
        new = launch()
        wait_for(lambda: endpoint.exists() and new.poll() is None and
                 ready(new.pid))
        c = Client()
        assert c.hello() == new.pid
        assert c.call("start", **interrupted)["duplicate"]
        states = [e["state"] for e in c.events(project, interrupted["task"])]
        assert states.count("running") == 1 and states[-1] == "interrupted"
        assert c.call("start", **job)["duplicate"]
        assert c.call("start", **{**job, "task": uid()})["type"] == "accepted"
        c.close()
        assert new.wait(timeout=6) == 0 and not endpoint.exists()
        with sqlite3.connect(db) as con:
            assert con.execute("SELECT state FROM events ORDER BY seq DESC LIMIT 1").fetchone()[0] == "completed"
        print("OK · caída, recuperación sin repetir, trabajo en segundo plano y cierre")
        if sys.platform == "darwin":
            assert "API v1" in probe()
            wait_for(lambda: not endpoint.exists())
            print("OK · cliente Swift y auxiliar integrado sin herramientas en PATH")
            print(subprocess.check_output([APP, "--probe-session", "--profile", profile],
                                          env={**os.environ, "PATH": "/nonexistent"},
                                          text=True, timeout=12).strip())
            wait_for(lambda: not endpoint.exists())
            if "--window" in sys.argv:
                host = launch()
                wait_for(lambda: ready(host.pid))
                window = subprocess.Popen([APP, "--profile", profile])
                children.append(window)
                # The window must hold the original connection beyond the idle timeout.
                time.sleep(3)
                assert window.poll() is None and host.poll() is None
                host.kill()
                host.wait(timeout=3)
                def replacement():
                    try:
                        connection = Client()
                    except (ConnectionRefusedError, FileNotFoundError):
                        return False
                    try:
                        return connection.hello() != host.pid
                    finally:
                        connection.close()
                wait_for(replacement)
                window.terminate()
                window.wait(timeout=4)
                wait_for(lambda: not endpoint.exists())
                print("OK · ventana AppKit, reinicio del auxiliar y salida sin proceso residente")
    finally:
        for proc in children:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=3)
