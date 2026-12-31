#!/bin/sh
# Only a disposable, re-signed test copy receives the synthetic Git race.
set -eu
cd "$(dirname "$0")/../../.."
dir=$(mktemp -d /tmp/dd-m395.XXXXXXXX)
trap 'rm -rf "$dir"' EXIT
app="$dir/Test.app"
cp -R "${DAEDALUS_APP:-target/Daedalus.app}" "$app"
swiftc -D GOAL_FIXTURE -module-cache-path "$PWD/target/swift-cache" apps/macos/Shared/Session.swift apps/macos/Daedalus/*.swift -o "$app/Contents/MacOS/Daedalus"
cp apps/desktop/acceptance.js "$app/Contents/Resources/smoke.js"
codesign --force --sign - "$app"
export HOME="$dir" DAEDALUS_TEST_DIR="$dir" GIT_CONFIG_NOSYSTEM=1
repo="$dir/A"
db="$dir/profile/legion.sqlite3"
git init -q -b main "$repo"
printf base > "$repo/README.md"
git -C "$repo" add README.md
git -C "$repo" -c user.name=Tester -c user.email=test@example.invalid -c core.hooksPath=/dev/null commit -qm base
run_phase() {
    /usr/bin/timeout 60 "$app/Contents/MacOS/Daedalus" --smoke "$@"
    sleep 2
    test -s "$db"
    test ! -S "$dir/profile/host.sock"
}
run_phase --git-test
test "$(git -C "$repo" show HEAD:README.md)" = base
test "$(git -C "$repo" show :README.md)" = "A externo"
git -C "$repo" diff --exit-code -- README.md
echo "OK · rechazo de adjunto cambiado, índice parcial, cancelación y cambio concurrente"
# Abort after the graph writes but before SQLite removes the thread.
sqlite3 "$db" "CREATE TRIGGER acceptance_abort BEFORE DELETE ON chat_sessions BEGIN SELECT RAISE(ABORT,'acceptance rollback'); END;"
run_phase --restart --git-test --goal-test
test "$(sqlite3 "$db" 'SELECT count(*) FROM facts')" = 4
test "$(sqlite3 "$db" 'SELECT count(*) FROM fact_threads')" = 5
sqlite3 "$db" "DROP TRIGGER acceptance_abort;"
echo "OK · restauración tras reinicio y rollback del borrado"
run_phase --restart --git-test
run_phase --missing --git-test
test -z "$(sqlite3 "$db" 'PRAGMA foreign_key_check')"
test "$(sqlite3 "$db" 'SELECT count(*) FROM fact_threads')" = 1
test "$(sqlite3 "$db" "SELECT count(*) FROM facts_search WHERE facts_search MATCH 'Descartar OR Pendiente'")" = 0
test "$(sqlite3 "$db" "SELECT count(*) FROM facts_search WHERE facts_search MATCH 'Compartida OR Conservar'")" = 2
echo "OK · memoria, búsqueda y adjuntos tras borrado parcial y reinicio"
