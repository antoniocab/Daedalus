"""Run from the Daedalus root. Agents are fixtures, language runners are real."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve()
fixture = Path(__file__).with_name("d014")
agent = r'''#!/usr/bin/python3
import sys,json,pathlib
msg=sys.stdin.read()
if pathlib.Path(__file__).name=="opencode":
    if "revisor final" in msg:
        assert "python:backend" in msg and "node:frontend" in msg and "rust:core" in msg
        assert "#1 python3=2" in msg and "#2 cargo=1" in msg and "#1 node=2" in msg
        result={"approved":True,"review":"Correcto"}
    elif "índices enteros" in msg:
        result=[0,1,2]
    else:
        result={"worker":"codex","task":"Corrige los importes"}
    print(json.dumps({"type":"text","text":json.dumps(result)}))
else:
    result=[{"file":"frontend/src/total.js","before":"total / 10)","after":"total / 100)"},
            {"file":"backend/src/total.py","before":"sum(items) + 1","after":"sum(items)"},
            {"file":"core/amounts/src/lib.rs","before":"|&n| u64::from(n) + 1","after":"|&gen|u64::from(gen)"}]
    pathlib.Path(sys.argv[sys.argv.index("--output-last-message")+1]).write_text(json.dumps(result))
'''


def run(*args, failure=None):
    out = subprocess.run([binary, "--project", project, "--db", tmp / "local.sqlite3", *args],
                         env=dict(os.environ, PATH=str(tmp)), capture_output=True, text=True, timeout=180)
    if failure:
        assert out.returncode and failure in out.stderr, (args, out.stdout, out.stderr)
    else:
        assert not out.returncode, (args, out.stdout, out.stderr)
    return out.stdout


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    project = tmp / "app"
    shutil.copytree(fixture, project, ignore=shutil.ignore_patterns("target"))
    for name in ("opencode", "codex"):
        (tmp / name).write_text(agent)
        (tmp / name).chmod(0o700)
    for name, count in (("frontend/src/total.js", 1), ("backend/src/total.py", 2), ("core/src/lib.rs", 3)):
        assert len(json.loads(run("discover", "--file", name))) == count
    for flags in [[], ["--verification", "manual"], ["--verification", "assisted", "--advisor", "opencode/mock"]]:
        result = run("verify", *flags)
        print(*flags or ["auto"], *result.splitlines()[-3:], sep=" | ")
        assert "#1 python3=2" in result
        assert ("#2 node=2" if "manual" in flags else "#1 node=2") in result
        assert ("#1 cargo=1" if "manual" in flags else "#2 cargo=1") in result
        if "assisted" in flags:
            assert "6 comandos" not in result and "5 comandos" in result and result.count("2 comandos") == 2
    tests = project / "backend/tests/test_total.py"
    original = tests.read_text()
    tests.write_text("")
    run("verify", failure="Sin pruebas")
    expected = """import unittest

class Mixed(unittest.TestCase):
    @unittest.skip("fixture")
    def test_skip(self):
        pass

    @unittest.expectedFailure
    def test_expected(self):
        self.fail()
"""
    tests.write_text(expected)
    run("verify", "--file", "backend/src/total.py", failure="Sin pruebas superadas")
    tests.write_text(expected + original)
    mixed = run("verify", "--file", "backend/src/total.py")
    assert "python:backend · 2 pruebas superadas" in mixed and "#1 python3=2" in mixed
    tests.write_text(original)
    config = project / ".daedalus/legion.json"
    good = config.read_text()
    manual = json.loads(good)
    python_commands = manual["verification"]["python:backend"]["commands"]
    python_commands.append(["python3", "-c", "print('auxiliary')"])
    config.write_text(json.dumps(manual))
    flags = ["--file", "backend/src/total.py", "--verification", "manual"]
    plan = {c["id"]: c for c in json.loads(run("discover", *flags))}
    backend = plan["python:backend"]
    assert backend["checks"] == ["unittest", "unknown"]
    assert len(backend["warnings"]) == 1 and "#2" in backend["warnings"][0]
    assert plan["node:frontend"]["checks"] == ["auxiliary", "node_test"]
    result = run("verify", *flags)
    assert "#1 python3=2, #2 python3 · alcance desconocido" in result
    python_commands.pop(0)
    config.write_text(json.dumps(manual))
    run("verify", *flags, failure="Sin pruebas verificables")
    print("OK · omisiones y fallos esperados excluidos, alcance desconocido sin crédito de pruebas")
    config.write_text(good.replace('"python3"', '"legion-missing-001"'))
    run("verify", "--verification", "manual", failure="Comando no permitido")
    # Probe only with discover. Never execute an optional tool installed on the host.
    for tool in ("vitest", "jest", "gradle", "mvn", "deno", "bun", "dotnet", "pnpm", "ruff", "ctest"):
        config.write_text(good.replace('"python3"', json.dumps(tool)))
        missing = f"Herramienta ausente · {tool}"
        plan = json.loads(run("discover", "--verification", "manual"))
        if any(missing in component["problems"] for component in plan):
            run("verify", "--verification", "manual", failure=missing)
            break
    else:
        raise AssertionError("El piloto necesita una herramienta permitida ausente")
    config.write_text(good)
    a = project / "backend/src/total.py"
    b = project / "frontend/src/total.js"
    a.write_text(a.read_text().replace("sum(items)", "sum(items) + 1"))
    run("verify", failure="python:backend")
    b.write_text(b.read_text().replace("total / 100)", "total / 10)"))
    run("verify", failure="node:frontend")
    # Exercise inherited edition resolution in the same multi-language cycle.
    # The identifier gen is valid in 2021 but reserved in 2024.
    core = project / "core"
    member = core / "amounts"
    member.mkdir()
    (core / "src").rename(member / "src")
    (member / "Cargo.toml").write_text(
        (core / "Cargo.toml").read_text().split("[workspace]")[0]
        .replace('edition = "2024"', "edition.workspace = true")
    )
    (core / "Cargo.toml").write_text(
        '[workspace]\nmembers = ["amounts"]\nresolver = "2"\n[workspace.package]\nedition = "2021"\n'
    )
    rust = member / "src/lib.rs"
    rust.write_text(rust.read_text().replace("u64::from(n)", "u64::from(n) + 1"))
    run("mode", "team", "--coordinator", "opencode", "--worker", "codex")
    result = run("cycle", "run", "Corrige los importes", "--file", "backend/src/total.py",
                 "--file", "frontend/src/total.js", "--file", "core/amounts/src/lib.rs",
                 "--coordinator-model", "opencode/mock", "--worker", "codex", "--worker-model",
                 "mock", "--attempts", "1", "--verification", "assisted", "--key", "mix")
    assert "cycle approve" in result and "sum(items) + 1" in a.read_text() and "total / 10)" in b.read_text()
    assert "u64::from(n) + 1" in rust.read_text()
    print("OK · ciclo mixto con edición 2021 heredada y revisión pendiente en copia temporal")
