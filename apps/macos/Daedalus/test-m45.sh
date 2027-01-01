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
    /usr/bin/timeout 45 "$app/Contents/MacOS/Daedalus" --smoke --git-test "$@"
    for i in $(seq 1 80); do
        if test ! -S "$dir/profile/host.sock"; then return 0; fi
        sleep 0.1
    done
    exit 1
}
run_phase
echo "OK · hilo al reabrir, rechazo del proyecto inactivo y chat tras denegación"
id=$(python3 -c 'import json,uuid,sys; print(str(uuid.UUID(json.load(open(sys.argv[1]))["active"])).upper())' "$dir/profile/tabs.json")
store="$dir/profile/clock-$id"
mkdir "$store"
file="$store/clock-format.json"
printf '{"hours":24,"previous":12,"revision":"%s"}' "$(uuidgen)" > "$file"
cp "$file" "$dir/pending"
run_phase --restart
cmp "$file" "$dir/pending"
echo "OK · restauración pendiente aislada y sin ejecución al reiniciar"
printf '{' > "$file"
run_phase --missing
test "$(cat "$file")" = "{"
echo "OK · perfil ilegible preservado, aviso local y chat disponible"
