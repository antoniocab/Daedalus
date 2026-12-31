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

    private static func run(_ target: Target, interact: Bool) throws -> String {
        let child = Process()
        child.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/"+target.rawValue)
        child.environment = [:]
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
        defer { if child.isRunning { child.terminate() } }
        guard let line = response(source), let id = CGWindowID(line), id != kCGNullWindowID else { return "unverified" }
        for _ in 0..<12 {
            if visible(child,id) { break }
            Thread.sleep(forTimeInterval: 0.04)
        }
        guard visible(child,id) else { return "unverified" }
        if !interact { return "visible" }
        let deadline = ProcessInfo.processInfo.systemUptime + 15
        var advance:UInt8 = 1
        for expected in ["entered","pressed","result"] {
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
                guard ["01:5","01:05"].contains(reply), visible(child,id) else { return "unverified" }
                return reply
            }
            guard reply == expected else { return "unverified" }
        }
        return "unverified"
    }
}
