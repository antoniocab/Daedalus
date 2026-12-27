"""Deterministic adapter doubles. Only generated inputs, never a provider SDK."""
import json
import os
from pathlib import Path
import sys
import time

base = Path(__file__).parent
agent = sys.argv[1]
message = sys.stdin.read()
if agent == "opencode":
    if message.startswith("Planifica"):
        payload = json.loads(message.split("\n", 1)[1])
        label = payload["objetivo"].split()[-1]
        assert label in ("A", "B")
        assert all(f"// {label}" in text for text in payload["editables"].values())
        result = dict(reason="independientes", tasks=[
            dict(task=f"{label}-{slot}", files=[name], slot=slot, after=[])
            for slot, name in enumerate(("src/lib.rs", "src/b.rs"))])
        mark = f"{label}-plan"
    else:
        assert "diff --git" in message and "prueba superada" in message
        (label,) = [x for x in ("A", "B") if f"// {x}" in message]
        mark = f"{label}-review"
        result = dict(approved=True, review="verificado")
    with (base / "calls").open("a") as out:
        print(mark, file=out)
    print(json.dumps(dict(type="text", part=dict(text=json.dumps(result)))))
else:
    payload = json.loads(message.split("\n", 1)[1])
    assert set(payload) == {"editables", "encargo"}
    mark = payload["encargo"]
    label, slot = mark.split("-")
    assert label in ("A", "B")
    (name,) = payload["editables"]
    assert f"// {label}" in payload["editables"][name]
    assert (agent, name) == [("codex", "src/lib.rs"), ("claude", "src/b.rs")][int(slot)]
    with (base / "calls").open("a") as out:
        print(mark, file=out)
    (base / mark).write_text(str(os.getpid()))
    for _ in range(500):
        if (base / "go").exists():
            break
        time.sleep(.04)
    else:
        sys.exit(1)
    old, new = ("+ 1", "+ 3") if slot == "0" else ("    1","    4" if label == "A" else "    5")
    answer = json.dumps([dict(file=name, before=old, after=new)])
    if agent == "codex":
        Path(sys.argv[sys.argv.index("--output-last-message")+1]).write_text(answer)
    else:
        print(json.dumps(dict(type="assistant", message=dict(model="claude-sonnet-5-5", content=[dict(type="text", text=answer)]))))
        print(json.dumps(dict(type="result", is_error=False, subtype="success", result=answer)))
