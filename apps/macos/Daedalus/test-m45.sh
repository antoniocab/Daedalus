#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
dir=$(mktemp -d /tmp/dd-m45.XXXXXXXX)
trap 'rm -rf "$dir"' EXIT
app="$dir/Test.app"
cp -R "${DAEDALUS_APP:-target/Daedalus.app}" "$app"
cp apps/desktop/acceptance-m45.js "$app/Contents/Resources/smoke.js"
codesign --force --sign - "$app"
export HOME="$dir" DAEDALUS_TEST_DIR="$dir" GIT_CONFIG_NOSYSTEM=1
run_phase() {
    /usr/bin/timeout 45 "$app/Contents/MacOS/Daedalus" --smoke --probe-session --git-test "$@"
    for i in $(seq 1 80); do
        if test ! -S "$dir/profile/host.sock"; then return 0; fi
        sleep 0.1
    done
    exit 1
}
run_phase
echo "OK · hilo al reabrir, rechazo del proyecto inactivo y chat tras denegación"
id=$(python3 -c 'import json,uuid,sys; print(str(uuid.UUID(json.load(open(sys.argv[1]))["active"])).upper())' "$dir/profile/tabs.json")
# Only seed the disposable B thread while its host is shut down.
python3 - "$dir/profile" <<'PYTHON'
import json, pathlib, sqlite3, sys, uuid
profile = pathlib.Path(sys.argv[1])
project = json.loads((profile / "tabs.json").read_text())["active"]
with sqlite3.connect(profile / "legion.sqlite3") as db:
    [(thread,)] = db.execute("SELECT id FROM chat_sessions WHERE project=?", (project,))
    user = dict(kind="user", request=str(uuid.uuid4()), provider="cabra",
                message=dict(text="Turno largo", attachments=[]), history=False,
                shared_files=False, revision=None)
    events = [user] + [dict(kind="delta", text="ñ") for _ in range(520)] + [dict(kind="completed")]
    db.executemany("INSERT INTO chat_events(project,session,seq,body) VALUES(?,?,?,?)",
                   [(project,thread,n,json.dumps(body)) for n,body in enumerate(events,1)])
    draft = dict(text="Borrador CLI", attachments=["notes.md"], revision=str(uuid.uuid4()))
    db.execute("UPDATE chat_sessions SET draft=? WHERE project=? AND id=?",
               (json.dumps(draft),project,thread))
PYTHON
store="$dir/profile/clock-$id"
mkdir "$store"
file="$store/clock-format.json"
printf '{"hours":24,"previous":12,"revision":"%s"}' "$(uuidgen)" > "$file"
cp "$file" "$dir/pending"
run_phase --restart
echo "OK · recuperación de 520 fragmentos y retirada de adjuntos heredados"
cmp "$file" "$dir/pending"
echo "OK · restauración pendiente aislada y sin ejecución al reiniciar"
printf '{' > "$file"
run_phase --missing
test "$(cat "$file")" = "{"
echo "OK · perfil ilegible preservado, aviso local y chat disponible"
