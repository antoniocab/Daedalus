#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
dir=$(mktemp -d /tmp/dd-stability.XXXXXXXX)
trap 'rm -rf "$dir"' EXIT
app="$dir/Test.app"
cp -R "${DAEDALUS_APP:-target/Daedalus.app}" "$app"
cp apps/desktop/stability.js "$app/Contents/Resources/smoke.js"
codesign --force --sign - "$app"
export HOME="$dir" DAEDALUS_TEST_DIR="$dir" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
git init -q -b main "$dir/A"
git -C "$dir/A" config user.name Fixture
git -C "$dir/A" config user.email fixture@example.invalid
printf A >"$dir/A/README.md"
git -C "$dir/A" add README.md
printf '#!/bin/sh\nsleep 2\n' >"$dir/A/.git/hooks/pre-commit"
chmod 700 "$dir/A/.git/hooks/pre-commit"
mkdir -m 700 "$dir/profile"
for name in tabs quota-roots; do printf '{' >"$dir/profile/$name.json"; done
python3 - "$dir/A" <<'PY'
from pathlib import Path
import sys
for i in range(3000): (Path(sys.argv[1])/f"item-{i:04}").touch()
PY
run() {
    /usr/bin/timeout 45 "$app/Contents/MacOS/Daedalus" --smoke --git-test --failed-terminal "$@"
    for i in $(seq 1 80); do
        if test ! -S "$dir/profile/host.sock"; then return 0; fi
        sleep 0.1
    done
    exit 1
}
run
id=$(python3 -c 'import json,uuid,sys; print(str(uuid.UUID(json.load(open(sys.argv[1]))["active"])).upper())' "$dir/profile/tabs.json")
printf '{' > "$dir/profile/models-$id.json"
run --restart
python3 - "$dir/profile" <<'PY'
from pathlib import Path
import sys
p=Path(sys.argv[1])
for name in ["tabs","quota-roots","models-*"]:
    [file]=p.glob(name+".json.corrupt-*")
    assert file.read_text()=="{" and file.stat().st_mode & 0o777==0o600
assert (p/"tabs.json").stat().st_mode & 0o777==0o600
print("OK · copias privadas, pestañas recuperadas y permisos de cuota revocados")
PY
