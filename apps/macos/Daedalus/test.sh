#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
app=${DAEDALUS_APP:-target/Daedalus.app}
sh apps/macos/Daedalus/test-m45.sh
sh apps/macos/Daedalus/test-stability.sh
sh apps/macos/Daedalus/test-clock.sh
sh apps/macos/Daedalus/test-goals.sh
sh apps/macos/Daedalus/test-lifecycle.sh
DAEDALUS_TEST_DIR=$(mktemp -d /tmp/dd-m35.XXXXXXXX)
export DAEDALUS_TEST_DIR
trap 'rm -rf "$DAEDALUS_TEST_DIR"' EXIT
run() {
    /usr/bin/timeout 75 "$app/Contents/MacOS/Daedalus" --smoke "$@"
}
repo="$DAEDALUS_TEST_DIR/A"
remote="$DAEDALUS_TEST_DIR/remote.git"
export HOME="$DAEDALUS_TEST_DIR" GIT_CONFIG_NOSYSTEM=1
git init -q -b main "$repo"
git init -q --bare -b main "$remote"
git -C "$repo" config user.name "Daedalus Smoke"
git -C "$repo" config user.email smoke@example.invalid
git -C "$repo" config commit.gpgsign false
git -C "$repo" config core.hooksPath /dev/null
git -C "$repo" remote add origin "$remote"
run --git-test > "$DAEDALUS_TEST_DIR/first.log"
test "$(git -C "$repo" rev-parse HEAD)" = "$(git -C "$remote" rev-parse refs/heads/main)"
test "$(git -C "$remote" ls-tree --name-only main)" = README.md
test "$(git -C "$remote" show main:README.md)" = "A externo"
test "$(git -C "$remote" log -1 --format=%s)" = "Daedalus smoke"
echo "OK · índice, commit y publicación en remoto local"
cat "$DAEDALUS_TEST_DIR/first.log"
for action in open choose reveal; do
    grep -q "destino autorizado · $action README.md" "$DAEDALUS_TEST_DIR/first.log"
done
test "$(grep -c 'envío directo sin ventana' "$DAEDALUS_TEST_DIR/first.log")" = 1
grep -q 'revisión completa de descarte paginada' "$DAEDALUS_TEST_DIR/first.log"
grep -q 'modo estricto' "$DAEDALUS_TEST_DIR/first.log"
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
