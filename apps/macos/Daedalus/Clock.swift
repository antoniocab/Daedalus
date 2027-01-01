import AppKit

// The serial bridge chooses the executable. No caller-supplied path, PID,
// window ID, input string or coordinates cross the native boundary.
enum ClockProbe {
    enum Target: String { case original = "ClockOriginal", corrected = "Clock" }

    static func observe() throws -> Bool {
        try run(.corrected, interact:false) == "visible"
    }

    static func testPair() throws -> Frame {
        let first = try run(.original, interact:true)
        guard first == "01:5" else { return ["original": first] }
        let second = try run(.corrected, interact:true)
        return ["original": first, "corrected":second]
    }

    static func format(_ store:ClockProfile, initial:ClockProfile.State, mode:ClockProfile.Mode) throws -> Frame {
        var current = initial
        var result = "unverified"
        // Restoring opens a fresh process, which must first load and verify
        // the exact state written by the previous one.
        let phases:[ClockProfile.Mode] = mode == .temporary ? [.temporary,.restore,.inspect] : [mode,.inspect]
        do {
            for phase in phases {
                let plan = ClockProfile.Plan(expected:current,mode:phase)
                let reply = try run(.corrected, interact:true, store:store, plan:plan)
                guard let hours = Int(reply) else { result = reply; break }
                let actual = try store.read()
                if phase == .inspect {
                    if actual == current && actual.hours == hours { result = "verified" }
                    else { result = "changed" }
                    break
                }
                let expectedHours = phase == .restore ? current.previous : (phase == .keep12 ? 12 : 24)
                guard actual.hours == expectedHours, actual.hours == hours, actual.revision == plan.revision,
                      actual.previous == (phase == .temporary ? initial.hours : nil) else {
                    result = "changed"
                    break
                }
                current = actual
            }
        } catch { result = "unverified" }
        let final = try store.read()
        if result == "verified" && final != current { result = "changed" }
        return ["status":result,"initial":initial.hours,"hours":final.hours,"pending":final.previous != nil]
    }

    private static func response(_ source: FileHandle) -> String? {
        var fd = pollfd(fd: source.fileDescriptor, events: Int16(POLLIN), revents: 0)
        guard poll(&fd, 1, 2500) > 0, fd.revents & Int16(POLLIN) != 0,
              let line = String(data: source.availableData, encoding: .utf8), line.hasSuffix("\n")
              else { return nil }
        return String(line.dropLast())
    }

    private static func visible(_ child: Process, _ id: CGWindowID) -> Bool {
        guard child.isRunning,
              let rows = CGWindowListCopyWindowInfo(.optionIncludingWindow, id) as? [Frame],
              rows.count == 1, let info = rows.first,
              info[kCGWindowNumber as String] as? CGWindowID == id,
              info[kCGWindowOwnerPID as String] as? pid_t == child.processIdentifier,
              info[kCGWindowIsOnscreen as String] as? Bool == true,
              info[kCGWindowLayer as String] as? Int == 0 else { return false }
        return child.isRunning
    }

    private static func run(_ target: Target, interact: Bool, store:ClockProfile? = nil, plan:ClockProfile.Plan? = nil) throws -> String {
        let child = Process()
        child.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/"+target.rawValue)
        child.environment = [:]
        if let plan, let store {
            child.currentDirectoryURL = store.directory
            child.environment = ["CLOCK_PLAN":try JSONEncoder().encode(plan).base64EncodedString()]
        }
        let output = Pipe()
        child.standardOutput = output
        let source = output.fileHandleForReading
        // A closed child must never deliver SIGPIPE to Daedalus.
        var pair = [Int32](repeating: -1, count:2)
        guard socketpair(AF_UNIX, SOCK_STREAM, 0, &pair) == 0 else { return "unverified" }
        let input = FileHandle(fileDescriptor:pair[0],closeOnDealloc:true)
        defer { close(pair[1]) }
        var yes:Int32 = 1
        guard setsockopt(pair[1],SOL_SOCKET,SO_NOSIGPIPE,&yes,4) == 0 else { return "unverified" }
        child.standardInput = input
        child.arguments = interact ? ["--test-clock"] : []
        try child.run()
        try? input.close()
        defer {
            if child.isRunning {
                child.terminate()
                let deadline = ProcessInfo.processInfo.systemUptime + 1
                while child.isRunning && ProcessInfo.processInfo.systemUptime < deadline {
                    Thread.sleep(forTimeInterval: 0.01)
                }
                if child.isRunning { kill(child.processIdentifier, SIGKILL) }
            }
            child.waitUntilExit()
        }
        guard let line = response(source), let id = CGWindowID(line), id != kCGNullWindowID else { return "unverified" }
        for _ in 0..<12 {
            if visible(child,id) { break }
            Thread.sleep(forTimeInterval: 0.04)
        }
        guard visible(child,id) else { return "unverified" }
        if !interact { return "visible" }
        let deadline = ProcessInfo.processInfo.systemUptime + 15
        var advance:UInt8 = 1
        let steps = plan.map { $0.mode == .inspect ? ["loaded","result"] : ["loaded","saved","result"] }
        for expected in steps ?? ["entered","pressed","result"] {
            var reply:String
            repeat {
                Thread.sleep(forTimeInterval: 0.65)
                guard ProcessInfo.processInfo.systemUptime < deadline else { return "expired" }
                guard visible(child,id), send(pair[1],&advance,1,0) == 1,
                      let answer = response(source) else { return "unverified" }
                reply = answer
            } while reply == "paused"
            if ["stopped","protected","focus","changed"].contains(reply) { return reply }
            if expected == "result" {
                guard (plan == nil ? ["01:5","01:05"] : ["12","24"]).contains(reply), visible(child,id) else { return "unverified" }
                return reply
            }
            guard reply == expected else { return "unverified" }
        }
        return "unverified"
    }
}
