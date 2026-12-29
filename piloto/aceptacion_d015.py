"""D-015: self-contained disaster recovery test. No network or live agents."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
from uuid import uuid4

BIN = (Path(os.environ.get("CARGO_TARGET_DIR","target")) / "release" / "legion").resolve()


def git(path, *args):
    return subprocess.check_output(["git", "-C", path, "-c", "core.hooksPath=/dev/null",
                                    "-c", "commit.gpgsign=false", *args])


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work).resolve()
    source, neighbor, restored, fork, dest = [tmp / n / "app" for n in ("one", "two", "new", "fork", "archive")]
    db, clean = tmp / "old.sqlite3", tmp / "new.sqlite3"
    for folder in (source, neighbor, restored, fork, dest):
        folder.mkdir(parents=True)

    def cli(*args, root=source, database=db, fail=None):
        p = subprocess.run([BIN, "--project", root, "--db", database, *args],
                           capture_output=True, text=True, timeout=60)
        if fail:
            assert p.returncode and fail in p.stderr, (args, p.stdout, p.stderr)
        else:
            assert p.returncode == 0, (args, p.stdout, p.stderr)
        return p.stdout

    def write(text):
        (source / "file.txt").write_text(text)

    git(source, "init", "-q", "-b", "main")
    write("inicial\n")
    git(source, "add", "file.txt")
    git(source, "-c", "user.name=Test", "-c", "user.email=test@example.invalid", "commit", "-qm", "base")
    git(source, "branch", "feature")
    git(source, "tag", "v1")
    write("preparado\n")
    git(source, "add", "file.txt")
    write("pendiente\n")
    (source / "nuevo.txt").write_text("extra")
    (source / ".env").write_text("PRIVATE=yes")
    (source / ".daedalus").mkdir()
    (source / ".daedalus/legion.json").write_text('{"depends":{}}')

    cli("remember", "Legion", "motivo", "memoria aislada")
    cli("remember", "Legion", "motivo", "vecino", root=neighbor)
    cli("goal", "add", "seguir probando")
    cli("mode", "direct", "claude", "--model", "sonnet")
    cli("effort", "manual", "--effort", "low")
    ids = {path: uid for uid, path in json.loads(cli("backup", "list"))}
    assert ids[str(source)] != ids[str(neighbor)]
    with sqlite3.connect(db) as con:
        con.execute("INSERT INTO delegation_policy(project,mode) VALUES (?, 'auto')", (ids[str(source)],))
        def goal(state):
            number = con.execute("INSERT INTO goals(project, kind, objective, state) VALUES (?, 'cycle', ?, ?)",
                               (ids[str(source)], state, state)).lastrowid
            con.execute("INSERT INTO goal_links(project,goal,uuid) VALUES(?,?,?)",
                        (ids[str(source)], number, str(uuid4())))
            return number
        review = str(goal("review"))
        goal("running")
        paused = goal("paused")
        con.execute("INSERT INTO cycle_checkpoints(goal,phase) VALUES (?, 'quota')", (paused,))
        con.execute("INSERT INTO quota_schedule(goal,wake) VALUES (?, 1)", (paused,))
        goal("queued")
        receipt = dict(base="obsolete", task="test", result=dict(
            plan="plan", review="ok", evidence="ok", diff="stale patch", attempt=1))
        con.execute("INSERT INTO events(goal,state,detail) VALUES (?, 'review', ?)", (review, json.dumps(receipt)))

    def approval(**opts):
        return cli("cycle", "show", review, **opts).split("cycle approve ")[1].split()[1]

    old_token = approval()
    key, wrong = tmp / "secret.daedalus-key", tmp / "wrong.daedalus-key"
    for file in key, wrong:
        cli("backup", "keygen", file)
    assert key.stat().st_mode & 0o077 == 0
    code = ["--code", "--extra", "nuevo.txt"]
    create = ["backup", "create", dest, "--key-file", key]
    cli("backup", "preview", *code)
    alias = tmp / "key-alias"
    alias.symlink_to(key)
    rejected = subprocess.run([BIN, "--project", source, "--db", db, "backup", "create",
                               dest, "--key-file", alias], capture_output=True, timeout=30)
    assert rejected.returncode and not list(dest.iterdir())
    # Exercise decoded multiline fields without putting a credential in the repository.
    config = source / ".daedalus/legion.json"
    previous = config.read_bytes()
    marker = "gh" + "p_" + "abcdefghijklmno1234567890ABCDEFGHIJK"
    config.write_text(json.dumps({"note": "fixture\n" + marker + "\nend"}))
    cli("backup", "preview", fail="Gitleaks")
    config.write_bytes(previous)
    cli(*create, "--code", "--extra", ".env", fail="sensible")
    cli(*create, "--code", "--extra", "../otro", fail="sensible")
    cli(*create, *code)
    pack, = dest.glob("*.daedalus")
    initial = pack.read_bytes()
    assert b"memoria aislada" not in initial and b"pendiente" not in initial
    assert "vecino" not in cli("backup", "inspect", pack, "--key-file", key)
    broken = tmp / "broken"
    for data, reason in [(initial[:-6], "dañada"), (initial[:8] + b"\xff" + initial[9:], "versión"),
                         (initial[:-1] + bytes([initial[-1] ^ 1]), "dañada")]:
        broken.write_bytes(data)
        cli("backup", "restore", broken, "--key-file", key, "--code", root=restored, database=clean, fail=reason)
    cli("backup", "restore", pack, "--key-file", wrong, root=restored, database=clean, fail="incorrecta")
    assert not list(restored.iterdir())
    cli("backup", "create", tmp / "offline", "--key-file", key, fail="desconectado")
    assert pack.read_bytes() == initial
    print("OK · cifrado, clave errónea, versión, destino, integridad y rutas")
    restore = ["backup", "restore", pack, "--key-file", key, "--code"]
    cli(*restore, root=neighbor, fail="contiene datos")
    assert "vecino" in cli("recall", "Legion", root=neighbor)
    notice = cli(*restore, root=restored, database=clean)
    assert "Delegación manual" in notice and "--issue-cycle run" in notice
    with sqlite3.connect(clean) as con:
        assert not con.execute("SELECT 1 FROM delegation_policy").fetchall()
    assert "ya importada" in cli(*restore, root=restored, database=clean)
    assert "memoria aislada" in cli("recall", "Legion", root=restored, database=clean)
    assert "vecino" not in cli("recall", "Legion", root=restored, database=clean)
    assert cli("mode", "show") == cli("mode", "show", root=restored, database=clean)
    assert cli("effort", "show") == cli("effort", "show", root=restored, database=clean)
    for args in [("show-ref",), ("diff", "--cached"), ("diff",)]:
        assert git(source, *args) == git(restored, *args)
    assert not (restored / ".env").exists()
    assert (restored / "nuevo.txt").read_text() == "extra"
    assert (restored / ".daedalus/legion.json").read_text() == '{"depends":{}}'
    assert ids[str(source)] in cli("backup", "list", root=restored, database=clean)
    opts = dict(root=restored, database=clean)
    new_token = approval(**opts)
    assert old_token != new_token
    cli("cycle", "approve", review, old_token, fail="La huella o la base cambió desde la revisión", **opts)
    cli("cycle", "approve", review, new_token, fail="base cambió", **opts)
    with sqlite3.connect(clean) as con:
        assert con.execute("SELECT state FROM goals ORDER BY id").fetchall() == [
            ("paused",), ("review",), ("failed",), ("failed",), ("failed",)]
        assert con.execute("SELECT count(*) FROM quota_schedule").fetchone()[0] == 0
        assert con.execute("SELECT count(*) FROM cycle_checkpoints").fetchone()[0] == 0
        assert con.execute("SELECT count(*) FROM events WHERE state='failed' AND detail LIKE '%clave nueva%'").fetchone()[0] == 3
        assert con.execute("SELECT count(*) FROM events WHERE detail LIKE 'Interrumpida%'").fetchone()[0] == 4
    other = tmp / "other"
    other.mkdir()
    git(other, "init", "-q")
    git(other, "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
        "commit", "--allow-empty", "-qm", "otra base")
    different = subprocess.run([BIN, "--project", other, "--db", tmp / "other.sqlite3", *restore[:-1]],
                               capture_output=True, text=True, check=True)
    assert "HEAD distinto" in different.stderr
    assert not git(other, "status", "--porcelain")
    print("OK · tareas interrumpidas, aprobación renovada y base incompatible")
    cli(*restore, root=fork, fail="UUID ya existe")
    cli(*restore, "--fork", root=fork)
    cli("remember", "fork", "solo", "local", root=fork)
    assert cli("recall", "fork").strip() == "[]"
    print("OK · UUID, bifurcación, historial Git, índice, directorio de trabajo y restauración idempotente")
    cli(*create, "--all")
    manual, = dest.glob("legion-all-*.daedalus")
    cli(*create, "--all", "--scheduled")
    assert "reciente" in cli(*create, "--all", "--scheduled")
    multi, = dest.glob("legion-auto-all-*.daedalus")
    assert manual.exists()
    third = tmp / "third"
    third.mkdir()
    cmd = ["backup", "restore", multi, "--key-file", key]
    cli(*cmd, root=third, database=clean, fail="Selecciona")
    cli(*cmd, "--id", ids[str(neighbor)], root=third, database=clean)
    assert "vecino" in cli("recall", "Legion", root=third, database=clean)
    moved = tmp / "renamed"
    third.rename(moved)
    cli("backup", "move", ids[str(neighbor)], root=moved, database=clean)
    assert "vecino" in cli("recall", "Legion", root=moved, database=clean)
    with sqlite3.connect(clean) as con:
        assert con.execute("SELECT count(*) FROM effort_settings").fetchone()[0] == 1
        assert con.execute("pragma integrity_check").fetchone()[0] == "ok"
        assert not con.execute("pragma foreign_key_check").fetchall()
    print("OK · lote, selección, intervalo, traslado y aislamiento")
