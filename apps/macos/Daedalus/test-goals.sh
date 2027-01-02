#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
dir=$(mktemp -d /tmp/dd-m36.XXXXXXXX)
trap 'rm -rf "$dir"' EXIT
app="$dir/Test.app"
cp -R "${DAEDALUS_APP:-target/Daedalus.app}" "$app"
swiftc -D GOAL_FIXTURE -module-cache-path "$PWD/target/swift-cache" apps/macos/Shared/Session.swift apps/macos/Daedalus/*.swift -o "$app/Contents/MacOS/Daedalus"
codesign --force --sign - "$app"
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
git init -q -b main "$dir/base"
git -C "$dir/base" config user.name Fixture
git -C "$dir/base" config user.email fixture@example.invalid
git -C "$dir/base" commit -q --allow-empty -m base
git -C "$dir/base" worktree add -q -b feature "$dir/A"
mkdir -p "$dir/A/src" "$dir/A/tests" "$dir/bin"
cp piloto/ciclo/Cargo.toml piloto/ciclo/Cargo.lock "$dir/A/"
cat > "$dir/A/src/lib.rs" <<'RS'
pub fn value() -> u8 { 1 }
#[test] fn check() { assert_eq!(value(), 3); }
RS
printf '%s\n' '#[test] fn old() { assert_eq!(reloj_legion::value(), 3); }' > "$dir/A/tests/value.rs"
echo '// ONLY_CONTEXT' > "$dir/A/src/contract.rs"
git -C "$dir/A" add .
git -C "$dir/A" commit -qm fixture
cat > "$dir/bin/opencode" <<'PY'
#!/usr/bin/python3
import sys,pathlib,json
exe=pathlib.Path(__file__)
msg=sys.stdin.read()
with (exe.parent/'calls').open('a') as f:print(exe.name,file=f)
if exe.name=='opencode':
 if msg.startswith('Responde al mensaje actual.'):
  assert sys.argv[sys.argv.index('--model')+1]=='opencode/test-free#low',sys.argv
  payload=json.loads(msg.splitlines()[-1])
  if payload['message']=='/computer comprobar Reloj':
   assert "LEGION_OBSERVE_CLOCK" in msg
   answer="LEGION_OBSERVE_CLOCK"
  else:
   assert payload==dict(message='Eco de aceptación',history=[],files=[],sources=[]),payload
   answer="Eco verificado"
  print(json.dumps(dict(type='text',part=dict(text=answer))))
  print(json.dumps(dict(type='step_finish',part=dict(reason='stop'))))
  sys.exit(0)
 if 'Planifica sin herramientas' in msg:
  assert sys.argv[sys.argv.index('--model')+1]=='opencode/test-free#low',sys.argv
  assert json.loads(msg.splitlines()[-1])['paralelismo']==2
  reply=dict(reason='dependent',tasks=[dict(task='fix',files=['src/lib.rs'],after=[],slot=0),dict(task='tests',files=['tests/value.rs','tests/extra.rs'],after=[0],slot=0)])
 else:
  assert sys.argv[sys.argv.index('--model')+1]=='opencode/test-free#high',sys.argv
  review=json.loads(msg.splitlines()[-1])
  assert json.loads(review['plan'])['tasks'][1]['after']==[0]
  assert 'ONLY_CONTEXT' in review['contexto']['src/contract.rs']
  assert '{ 1 }' in review['originales']['src/lib.rs'] and 'src/lib.rs' in review['diff'] and review['pruebas']
  assert any(line.startswith('+') and line[1:].strip() in ('3','pub fn value() -> u8 { 3 }') for line in review['diff'].splitlines())
  reply=dict(approved=True,review='verified')
 print(json.dumps(dict(type='text',part=dict(text=json.dumps(reply)))))
else:
 assert 'model_reasoning_effort="medium"' in sys.argv,sys.argv
 data=json.loads(msg.splitlines()[-1])
 inputs=data['solo_lectura']
 assert 'ONLY_CONTEXT' in inputs['contexto']['src/contract.rs']
 if data['encargo']=='fix':
  assert not inputs['dependencias'] and list(data['editables'])==['src/lib.rs']
  edits=[dict(file='src/lib.rs',before='{ 1 }',after='{ 3 }')]
 else:
  assert '{ 3 }' in inputs['dependencias']['src/lib.rs'] and 'src/lib.rs' not in data['editables']
  edits=[dict(file='tests/value.rs',before='fn old()',after='fn value()'),dict(file='tests/extra.rs',before='',after='#[test] fn extra() { assert_eq!(reloj_legion::value(), 3); }')]
 pathlib.Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text(json.dumps(edits))
PY
cp "$dir/bin/opencode" "$dir/bin/codex"
cat > "$dir/bin/claude" <<'SH'
#!/bin/sh
echo unexpected >> "$(dirname "$0")/calls"
exit 1
SH
chmod 700 "$dir/bin/claude"
chmod 700 "$dir/bin/opencode" "$dir/bin/codex"
export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export PATH="$dir/bin:$PATH" HOME="$dir" DAEDALUS_TEST_DIR="$dir" CARGO_NET_OFFLINE=true GIT_CONFIG_NOSYSTEM=1
export LEGION_CLAUDE_USAGE_FILE="$dir/usage.json"
printf '{"rate_limits":{"five_hour":{"used_percentage":83,"resets_at":%s},"seven_day":{"used_percentage":35,"resets_at":%s}}}' "$(($(date +%s)+18000))" "$(($(date +%s)+604800))" > "$LEGION_CLAUDE_USAGE_FILE"
chmod 600 "$LEGION_CLAUDE_USAGE_FILE"
run_goal() {
    /usr/bin/timeout 105 "$app/Contents/MacOS/Daedalus" --smoke --goal-test --compact-test "$@"
}
run_goal "$@" > "$dir/review.log" || { cat "$dir/review.log"; exit 1; }
cat "$dir/review.log"
for action in show approve apply; do
    grep -q "revisión nativa · $action" "$dir/review.log"
done
grep -q 'fn value()' "$dir/A/tests/value.rs"
grep -q 'fn extra()' "$dir/A/tests/extra.rs"
cargo test --manifest-path "$dir/A/Cargo.toml" --locked --offline --quiet
sleep 2
touch -t 202501010000 "$LEGION_CLAUDE_USAGE_FILE"
run_goal --restart
test "$(cat "$dir/bin/calls")" = "$(printf 'opencode\nopencode\nopencode\nopencode\ncodex\ncodex\nopencode')"
echo "OK · Reloj, permiso separado, restauración temporal y formato permanente"
echo "OK · un Enter, una llamada sin contexto, modelo y esfuerzo verificados"
echo "OK · cuotas por perfil, 5 horas, 7 días, caducidad y autorización del planificador"
echo "OK · /goal, dos tareas dependientes, contexto de lectura, revisión del coordinador, aprobación, aplicación y recuperación sin repetir llamadas"
