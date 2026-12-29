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
typealias Frame = [String:Any]

// Confined to a serial queue. Only the launching process receives the
// bootstrap ticket. Never persist it or retry a mutation after an I/O error.
final class Session {
    private var connection: FileHandle?
    private var helper: Process?
    private var launcherProfile: URL?
    private var renewal: FileHandle?
    private var proofs: FileHandle?
    private(set) var controls = false
    private(set) var project: String?
    private(set) var title = ""
    private var threadID: String?
    private(set) var lastSeq = 0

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

    var connected: Bool { connection != nil }

    func close() {
        try? connection?.close()
        connection = nil
        controls = false
    }

    // Only the launching process owns the private pipe pair. A replacement
    // socket must belong to that same helper before it receives a fresh proof.
    private func controllerProof(_ handle: FileHandle, profile: URL, first: Bool) throws -> String? {
        guard let helper, helper.isRunning, launcherProfile == profile,
              let renewal, let proofs else { return nil }
        var pid: pid_t = 0
        var size = socklen_t(MemoryLayout.size(ofValue: pid))
        guard getsockopt(handle.fileDescriptor, SOL_LOCAL, LOCAL_PEERPID, &pid, &size) == 0,
              pid == helper.processIdentifier else { throw Failure("El auxiliar ha cambiado.") }
        if !first { try renewal.write(contentsOf:Data("renew\n".utf8)) }
        var event = pollfd(fd:proofs.fileDescriptor,events:Int16(POLLIN),revents:0)
        guard poll(&event,1,4000) > 0 else {throw Failure("Tiempo de autorización agotado.")}
        let value = String(decoding:proofs.availableData,as:UTF8.self).trimmingCharacters(in:.whitespacesAndNewlines)
        guard let uuid = UUID(uuidString:value) else {throw Failure("Sin autorización de escritorio.")}
        return uuid.uuidString
    }

    func call(_ command: Frame) throws -> Frame {
        guard let handle = connection else { throw Failure("Sin conexión.") }
        let id = UUID()
        let request: Frame = ["version":1,"request":id.uuidString,"command":command]
        let bytes = try JSONSerialization.data(withJSONObject:request)
        guard bytes.count <= 16384 else { throw Failure("Mensaje demasiado largo.") }
        var result: Frame
        do {
            try handle.write(contentsOf:bytes + Data([10]))
            var data = Data()
            var buffer = [UInt8](repeating:0,count:4096)
            while data.last != 10 && data.count <= 16384 {
                let n = Darwin.recv(handle.fileDescriptor,&buffer,4096,0)
                if n < 0 && errno == EINTR { continue }
                guard n > 0 else { throw Failure("Conexión interrumpida.") }
                data.append(contentsOf:buffer.prefix(n))
            }
            guard data.count <= 16385, data.last == 10,
                  let reply = try JSONSerialization.jsonObject(with:data) as? Frame,
                  reply["version"] as? Int == 1, let key = reply["request"] as? String,
                  UUID(uuidString:key) == id, let payload = reply["result"] as? Frame
            else { throw Failure("Respuesta incompatible.") }
            result = payload
        } catch { close(); throw error }
        if let code = result["code"] as? String { throw Failure(code) }
        return result
    }

    func select(_ url: URL) throws {
        if controls { _ = try call(["op":"revoke_permission"]) }
        let reply = try call(["op":"project_open","root":url.path])
        guard let id = reply["project"] as? String else { throw Failure("Proyecto desconocido.") }
        project = id
        threadID = nil
        lastSeq = 0
    }

    func startTest() throws {
        guard let project else {throw Failure("Selecciona un proyecto.")}
        let created = try call(["op":"chat","project":project,"operation":["action":"create","title":"Diagnóstico local"]])
        guard let id = created["thread"] as? String else {throw Failure("Hilo desconocido.")}
        threadID = id
        lastSeq = 0
        let send:Frame = ["action":"send_local","key":UUID().uuidString,"thread":id,"text":"Prueba local de continuidad"]
        _ = try call(["op":"chat","project":project,"operation":send])
    }

    // Reading a cursor is safe to repeat. Sending a turn is always explicit.
    func resume() throws -> String? {
        guard let project, let threadID else {return nil}
        for _ in 0..<32 {
            let op:Frame = ["action":"event","thread":threadID,"after":lastSeq]
            let frame = try call(["op":"chat","project":project,"operation":op])
            if frame["type"] as? String == "end" { break }
            guard frame["thread"] as? String == threadID, frame["project"] as? String == project,
                  frame["seq"] as? Int == lastSeq + 1, let body = frame["body"] as? Frame,
                  let kind = body["kind"] as? String else {throw Failure("Secuencia incorrecta.")}
            lastSeq += 1
            if ["completed","failed","cancelled"].contains(kind) {
                self.threadID = nil
                return "Cabra · \(kind) · \(lastSeq) eventos"
            }
        }
        return "Cabra · \(lastSeq) eventos"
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
        if helper?.isRunning != true {
            helper = nil
            renewal = nil
            proofs = nil
            launcherProfile = nil
        }
        var first = false
        for _ in 0..<100 {
            if let handle = try connectSocket(path) {
                let proof = try controllerProof(handle,profile:profile,first:first)
                connection = handle
                var hello:Frame = ["op":"negotiate","requested":["engine":["workspace","chat","tasks","session_control"]]]
                if let proof { hello["proof"] = proof }
                let ready = try call(hello)
                guard let pid = ready["pid"] as? Int, let caps = ready["capabilities"] as? [String],
                      caps.contains("session.status") else {
                    close()
                    throw Failure("Host incompatible. Actualiza Legion.")
                }
                controls = caps.contains("session.request_permission")
                title = "Legion · PID \(pid) · API v1"
                return title + "\n" + caps.joined(separator:" · ")
            }
            if helper == nil {
                let process = Process()
                process.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/legion-host")
                process.arguments = ["--profile", profile.path, "--issue-desktop", "--renew-desktop"]
                if CommandLine.arguments.contains("--probe-session") {
                    process.arguments?.append(contentsOf:["--cabra-delay-ms","300"])
                }
                let commands = Pipe(), replies = Pipe()
                process.standardInput = commands
                process.standardOutput = replies
                process.standardError = FileHandle.nullDevice
                guard fcntl(commands.fileHandleForWriting.fileDescriptor,F_SETNOSIGPIPE,1) != -1
                    else { throw Failure("Tubería privada no disponible.") }
                try process.run()
                helper = process
                launcherProfile = profile
                renewal = commands.fileHandleForWriting
                proofs = replies.fileHandleForReading
                first = true
            }
            Thread.sleep(forTimeInterval: 0.03)
        }
        close(); throw Failure("Legion no respondió al inicio.")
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
} else if CommandLine.arguments.contains("--probe-session") {
    guard CommandLine.arguments.contains("--profile") else {exit(2)}
    do {
        let first = try session.open(profile:profile)
        guard session.controls else {throw Failure("La prueba requiere un perfil nuevo.")}
        let repo = profile.appendingPathComponent("temporary-project")
        try FileManager.default.createDirectory(at:repo,withIntermediateDirectories:false)
        try session.select(repo)
        guard let id = session.project else {exit(1)}
        let grant = try session.call(["op":"request_permission","project":id,"permission":"apply"])
        guard grant["active"] is Frame else {exit(1)}
        _ = try session.call(["op":"background","enabled":true])
        try session.startTest()
        _ = try session.resume()
        let cursor = session.lastSeq
        session.close()
        _ = try session.open(profile:profile)
        let recovered = try session.call(["op":"session_status"])
        guard first.hasPrefix(session.title), session.controls, cursor > 0,
              recovered["active"] is NSNull, recovered["background"] as? Bool == true,
              try session.call(["op":"background","enabled":false])["background"] as? Bool == false
              else {exit(1)}
        for _ in 0..<50 {
            if let state = try session.resume(), state.contains("completed"), session.lastSeq > cursor {
                print("OK · mismo PID, control y cursor recuperados sin heredar permisos")
                session.close()
                exit(0)
            }
            Thread.sleep(forTimeInterval:0.03)
        }
        exit(1)
    } catch {print(error.localizedDescription);exit(1)}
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
    monitor.start()
    app.run()
}
