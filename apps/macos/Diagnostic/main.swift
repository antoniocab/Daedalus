import SwiftUI
import AppKit
import Darwin
import Foundation

// Minimal native client for D-017. The connection is retained for the window lifetime.
struct Failure: LocalizedError {
    let reason: String
    init(_ reason: String) { self.reason = reason }
    var errorDescription: String? { reason }
}
struct Hello: Encodable {
    let version = 1
    let request = UUID()
    let command = ["op": "hello"]
}
struct Response: Decodable {
    struct Ready: Decodable {
        let type: String
        let pid: Int
        let capabilities: [String]
    }
    let version: Int
    let request: UUID
    let result: Ready
}

final class Session {
    private var connection: FileHandle?
    private var helper: Process?

    private func connectSocket(_ path: String) throws -> FileHandle? {
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        address.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        let bytes = Array(path.utf8) + [0]
        guard bytes.count <= MemoryLayout.size(ofValue: address.sun_path) else {
            throw Failure("La ruta del socket es demasiado larga.")
        }
        withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: bytes) }
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw Failure("Socket no disponible.") }
        let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        let rc = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        guard rc == 0 else { return nil }
        var timeout = timeval(tv_sec: 4, tv_usec: 0)
        var one: Int32 = 1
        guard setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &timeout, socklen_t(MemoryLayout.size(ofValue: timeout))) == 0,
              setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout.size(ofValue: one))) == 0
        else { throw Failure("No se pudo configurar el canal.") }
        return handle
    }

    // After hello the socket stays quiet. A hangup wakes the client without polling.
    func waitForClose() {
        guard let handle = connection else { return }
        var channel = pollfd(fd: handle.fileDescriptor, events: Int16(POLLIN), revents: 0)
        while poll(&channel, 1, -1) < 0 && errno == EINTR {}
        try? handle.close()
        connection = nil
        helper = nil
    }

    func open(profile: URL) throws -> String {
        let fm = FileManager.default
        try fm.createDirectory(at: profile, withIntermediateDirectories: true,
                               attributes: [.posixPermissions: 0o700])
        let attrs = try fm.attributesOfItem(atPath: profile.path)
        guard attrs[.type] as? FileAttributeType == .typeDirectory,
              (attrs[.ownerAccountID] as? NSNumber)?.uint32Value == geteuid(),
              let mode = attrs[.posixPermissions] as? NSNumber, mode.intValue & 0o077 == 0
        else { throw Failure("El perfil debe ser privado y pertenecer al usuario.") }
        let path = profile.appendingPathComponent("host.sock").path
        for _ in 0..<100 {
            if let handle = try connectSocket(path) {
                connection = handle
                let hello = Hello()
                try handle.write(contentsOf: JSONEncoder().encode(hello) + Data([10]))
                var data = Data()
                while data.count <= 16384, let chunk = try handle.read(upToCount: 1), !chunk.isEmpty {
                    if chunk.first == 10 {
                        let reply = try JSONDecoder().decode(Response.self, from: data)
                        guard reply.version == hello.version, reply.request == hello.request,
                              reply.result.type == "ready" else { throw Failure("Protocolo incompatible.") }
                        return "Legion · PID \(reply.result.pid) · API v\(reply.version)\n\n" +
                            reply.result.capabilities.joined(separator: "\n")
                    }
                    data.append(chunk)
                }
                throw Failure("Respuesta incompleta.")
            }
            if helper == nil {
                let process = Process()
                process.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/legion-host")
                process.arguments = ["--profile", profile.path]
                process.standardInput = FileHandle.nullDevice
                process.standardOutput = FileHandle.nullDevice
                process.standardError = FileHandle.nullDevice
                try process.run()
                helper = process
            }
            Thread.sleep(forTimeInterval: 0.03)
        }
        throw Failure("Legion no respondió al inicio.")
    }
}

let profile = CommandLine.arguments.dropFirst().firstIndex(of: "--profile").flatMap {
    CommandLine.arguments.dropFirst($0 + 1).first
}.map { URL(fileURLWithPath: $0) } ?? FileManager.default.homeDirectoryForCurrentUser
    .appendingPathComponent("Library/Application Support/Daedalus/ipc")
let session = Session()
if CommandLine.arguments.contains("--probe-providers") {
    let rows = try Installation.scan(versions:CommandLine.arguments.contains("--versions"))
    guard rows.count==5,Installation.status(installed:"2.9.9",latest:"2.10.0")=="Estable más reciente",
        Installation.status(installed:"0.1.0-alpha",latest:"0.2.0")=="Canal distinto" else {exit(1)}
    for row in rows {print(row.name,row.origin,row.version ?? "—")}
} else if CommandLine.arguments.contains("--probe") {
    do { print(try session.open(profile: profile)) }
    catch { FileHandle.standardError.write(Data(error.localizedDescription.utf8)); exit(1) }
} else {
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 930, height: 690),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
    window.title = "Daedalus · Diagnóstico local"
    let monitor = Monitor()
    window.contentView = NSHostingView(rootView: Diagnostics(monitor:monitor))
    window.setContentSize(NSSize(width:930,height:690))
    window.center()
    window.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps: true)
    _ = NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification,
        object: window, queue: .main) { _ in NSApplication.shared.terminate(nil) }
    DispatchQueue.global().async {
        for attempt in 0...1 {
            do {
                let message = try session.open(profile: profile)
                DispatchQueue.main.async { monitor.diagnostic = message }
                session.waitForClose()
                let status = attempt == 0 ? "Reconectando con Legion…" : "Legion se ha desconectado. Vuelve a abrir la ventana."
                DispatchQueue.main.async { monitor.diagnostic = status }
            } catch {
                DispatchQueue.main.async { monitor.diagnostic = error.localizedDescription }
                break
            }
        }
    }
    app.run()
}
