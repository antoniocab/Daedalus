#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
app=${DAEDALUS_APP:-target/Daedalus.app}
DAEDALUS_TEST_DIR=$(mktemp -d /tmp/dd-m32.XXXXXXXX)
export DAEDALUS_TEST_DIR
trap 'rm -rf "$DAEDALUS_TEST_DIR"' EXIT
run() {
    /usr/bin/timeout 45 "$app/Contents/MacOS/Daedalus" --smoke "$@"
}
run > "$DAEDALUS_TEST_DIR/first.log"
cat "$DAEDALUS_TEST_DIR/first.log"
grep -q 'vista previa con historial' "$DAEDALUS_TEST_DIR/first.log"
test -s "$DAEDALUS_TEST_DIR/profile/tabs.json"
if grep -q 'Borrador' "$DAEDALUS_TEST_DIR/profile/tabs.json"; then exit 1; fi
sleep 2
run --restart
echo "OK · reinicio de Daedalus"
mv "$DAEDALUS_TEST_DIR/A" "$DAEDALUS_TEST_DIR/moved"
sleep 2
run --missing
test ! -e "$DAEDALUS_TEST_DIR/A"
echo "OK · carpeta ausente"
