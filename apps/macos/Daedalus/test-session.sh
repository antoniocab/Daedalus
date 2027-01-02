#!/bin/sh
# Real desktop client and helper, two temporary projects, no external provider.
set -eu
cd "$(dirname "$0")/../../.."
cargo build --offline --locked -p legion-host
dir=$(mktemp -d /tmp/dd-ipc.XXXXXXXX)
dir=$(cd "$dir" && pwd -P)
trap 'rm -rf "$dir"' EXIT
app="$dir/Test.app/Contents"
mkdir -p "$app/MacOS" "$app/Helpers" "$dir/home/.local/bin" "$dir/A" "$dir/B"
cp target/debug/legion-host "$app/Helpers/"
cat > "$dir/home/.local/bin/codex" <<'SH'
#!/bin/sh
set -eu
test "$1" = app-server
read -r init
echo '{"id":1,"result":{}}'
read -r ready
read -r quota
sleep 6
echo '{"id":2,"result":{"accountId":"fixture","rateLimits":{"primary":{"usedPercent":15,"windowDurationMins":300}}}}'
SH
chmod 700 "$dir/home/.local/bin/codex"
cat > "$dir/main.swift" <<'SWIFT'
import Foundation
func run() throws {
    let env = Session.launcherEnvironment(["HOME":"/demo", "PATH":"/custom/bin::.:bin:/custom/bin:/usr/bin"])
    let paths = env["PATH"]!.components(separatedBy:":")
    precondition(paths.prefix(2) == ["/custom/bin","/usr/bin"])
    precondition(Set(paths).count == paths.count && paths.allSatisfy { $0.hasPrefix("/") })
    for path in ["/demo/.cargo/bin", "/demo/.local/bin", "/opt/homebrew/bin", "/usr/local/bin"] {
        precondition(paths.contains(path))
    }
    precondition(Session.responsePolicy(["op":"git"]) == (180, false))
    precondition(Session.responsePolicy(["op":"git_change","confirm":"token"]) == (180, true))
    precondition(Session.responsePolicy(["op":"cycle","operation":["action":"apply"]]) == (180, true))
    precondition(Session.responsePolicy(["op":"cycle","operation":["action":"reconcile"]]) == (180, false))
    precondition(Session.responsePolicy(["op":"cycle","operation":["action":"reconcile","confirm":"token"]]) == (180, true))
    precondition(Session.responsePolicy(["op":"instances","operation":["action":"register"]]) == (35, true))
    precondition(Session.responsePolicy(["op":"usage","refresh":"codex"]) == (35, false))
    precondition(Session.responsePolicy(["op":"session_status"]) == (4, false))
    let dir = URL(fileURLWithPath:CommandLine.arguments[1]).resolvingSymlinksInPath()
    let a = dir.appendingPathComponent("A"), b = dir.appendingPathComponent("B")
    let client = Session()
    defer { client.close() }
    _ = try client.open(profile:dir.appendingPathComponent("profile"), quotaRoots:[a.path])
    try client.select(a)
    let first = client.project!
    try client.select(b, keepTerminals:true)
    let second = client.project!
    func grant(_ project:String, _ permission:String) throws {
        _ = try client.call(["op":"request_permission","project":project,"permission":permission])
    }
    func terminal(_ operation:Frame) throws -> Frame {
        try client.call(["op":"terminal","project":second,"operation":operation])
    }
    try grant(second,"terminal")
    let opened = try terminal(["action":"open","shell":"/bin/sh","rows":24,"cols":80])
    let id = opened["id"] as! String
    func expect(_ command:String, _ needle:String) throws {
        let bytes = Data((command+"\n").utf8).base64EncodedString()
        _ = try terminal(["action":"write","id":id,"bytes":bytes])
        var output = Data()
        for _ in 0..<100 {
            let frame = try terminal(["action":"read","id":id])
            output.append(Data(base64Encoded:frame["bytes"] as! String)!)
            if String(decoding:output,as:UTF8.self).contains(needle) { return }
            Thread.sleep(forTimeInterval:0.02)
        }
        throw Failure("La terminal no devolvió el resultado esperado para " + command)
    }
    // Never ask for an account until PATH points at this exact fixture.
    try expect("command -v codex", dir.appendingPathComponent("home/.local/bin/codex").path)
    print("OK · PATH mínimo y terminal B")
    try grant(first,"register_instance")
    let op:Frame = ["action":"register","alias":"demo","current_account":true,
                    "target":["adapter":"codex","role":"chat"]]
    let result = try client.call(["op":"instances","project":first,"operation":op])
    guard let entries = result["entries"] as? [Frame], entries.first?["account_bound"] as? Bool == true
      else { throw Failure("Falta la cuenta simulada") }
    try grant(second,"terminal")
    try expect("echo shell-$$","shell-\(opened["pid"]!)")
    _ = try terminal(["action":"close","id":id])
    print("OK · registro lento en A, permiso renovado y mismo PID en B")
}
do { try run() } catch { print(error.localizedDescription); exit(1) }
SWIFT
swiftc -module-cache-path "$PWD/target/swift-cache" apps/macos/Shared/Session.swift "$dir/main.swift" -o "$app/MacOS/Test"
env -i HOME="$dir/home" PATH=/usr/bin:/bin:/usr/sbin:/sbin /usr/bin/timeout 30 "$app/MacOS/Test" "$dir"
