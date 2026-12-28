"""D-016. Run from the repository root with a release build. No live agents."""
import json
import os
from pathlib import Path
import sqlite3
import statistics
import subprocess
import tempfile
import time


BIN = (Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "release" / "legion").resolve()

with tempfile.TemporaryDirectory() as tmp:
    db = Path(tmp) / "test.sqlite3"

    def run(*args, root=tmp):
        return subprocess.check_output([
            BIN, "--db", db, "--project", root, *args
        ]).strip()

    run("remember", "Legion", "persiste", "SQLite")
    run("remember", "SQLite", "decisión", "concurrencia")
    run("remember", "concurrencia", "probada", "D-010")
    other = Path(tmp) / "otro"
    other.mkdir()
    run("remember", "SQLite", "solo_en_otro", "dato aislado", root=other)
    project = str(Path(tmp).resolve())
    with sqlite3.connect(db) as con:
        project = con.execute("SELECT id FROM projects WHERE root=?", (project,)).fetchone()[0]
        con.executemany(
            "INSERT INTO facts(project,source,relation,target) VALUES(?,?,?,?)",
            ((project, f"servicio{i}", "depende", f"servicio{i+1}") for i in range(14997)),
        )
        assert con.execute("SELECT count(*) FROM facts WHERE project=?", (project,)).fetchone()[0] == 15000
    con.close()
    for query in ["¿Por qué SQLite?", "depende"]:
        times = []
        for _ in range(7):
            start = time.perf_counter()
            result = run("recall", query)
            times.append(1000 * (time.perf_counter() - start))
            assert len(result) <= 2048
            rows = json.loads(result)
            if "SQLite" in query:
                assert len(rows) == 3
                assert {r["target"] for r in rows} == {"SQLite", "concurrencia", "D-010"}
            else:
                assert len(rows) == 12
        print(query, len(rows), "relaciones,", len(result), "bytes, mediana",
              round(statistics.median(times), 2), "ms")
