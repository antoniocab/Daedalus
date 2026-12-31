import AppKit

// Run on the serial bridge queue. Neither the command nor the WebView supplies
// a path, PID, window number, input event or text to inspect.
enum ClockProbe {
    static func observe() throws -> Bool {
        let child = Process()
        child.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/Clock")
        child.environment = [:]
        child.standardInput = FileHandle.nullDevice
        let pipe = Pipe()
        child.standardOutput = pipe
        try child.run()
        defer { if child.isRunning { child.terminate() } }
        let source = pipe.fileHandleForReading
        var fd = pollfd(fd: source.fileDescriptor, events: Int16(POLLIN), revents: 0)
        guard poll(&fd, 1, 2500) > 0, fd.revents & Int16(POLLIN) != 0,
              let line = String(data: source.availableData, encoding: .utf8), line.hasSuffix("\n"),
              let id = CGWindowID(line.dropLast()), id != kCGNullWindowID else { return false }
        for _ in 0..<12 {
            guard child.isRunning else { return false }
            if let rows = CGWindowListCopyWindowInfo(.optionIncludingWindow, id) as? [Frame],
               rows.count == 1, let info = rows.first,
               info[kCGWindowNumber as String] as? CGWindowID == id,
               info[kCGWindowOwnerPID as String] as? pid_t == child.processIdentifier,
               info[kCGWindowIsOnscreen as String] as? Bool == true,
               info[kCGWindowLayer as String] as? Int == 0, child.isRunning { return true }
            Thread.sleep(forTimeInterval: 0.04)
        }
        return false
    }
}
