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
        pending.removeAll()
        pages = false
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

    private var pages = false
    private var pending = Data()

    // JSONSerialization on macOS strips an initial U+FEFF inside strings.
    // Decode document bytes and page boundaries without losing that character.
    private struct TextPayload: Decodable {
        struct Document: Decodable { let text: String }
        let chunk: String?
        let result: Document?
    }

    private func receive(_ handle: FileHandle, _ id: UUID, paged: Bool) throws -> Frame {
        func checked(_ data: Data) throws -> Frame {
            guard var frame = try JSONSerialization.jsonObject(with:data) as? Frame,
                  frame["version"] as? Int == 1, let key = frame["request"] as? String,
                  UUID(uuidString:key) == id else { throw Failure("Respuesta incompatible.") }
            if frame["chunk"] != nil {
                frame["chunk"] = try JSONDecoder().decode(TextPayload.self, from:data).chunk
            } else if var result = frame["result"] as? Frame, result["type"] as? String == "document" {
                result["text"] = try JSONDecoder().decode(TextPayload.self, from:data).result?.text
                frame["result"] = result
            }
            return frame
        }
        var assembled = Data()
        var total: Int?
        var buffer = [UInt8](repeating:0,count:4096)
        while true {
            while !pending.contains(10) {
                guard pending.count <= 16384 else { throw Failure("Trama demasiado larga.") }
                let n = Darwin.recv(handle.fileDescriptor,&buffer,4096,0)
                if n < 0 && errno == EINTR { continue }
                guard n > 0 else { throw Failure("Conexión interrumpida.") }
                pending.append(contentsOf:buffer.prefix(n))
            }
            let line = pending.prefix { $0 != 10 }
            guard line.count <= 16384 else { throw Failure("Trama demasiado larga.") }
            pending.removeFirst(line.count + 1)
            let frame = try checked(line)
            if total == nil, let result = frame["result"] as? Frame { return result }
            guard paged, let size = frame["total"] as? Int, (16385...1048576).contains(size),
                  size == (total ?? size), frame["offset"] as? Int == assembled.count,
                  let chunk = frame["chunk"] as? String, (1...8000).contains(chunk.utf8.count),
                  assembled.count + chunk.utf8.count <= size else { throw Failure("Página IPC inválida.") }
            total = size
            assembled.append(contentsOf:chunk.utf8)
            if assembled.count == size {
                guard let result = try checked(assembled)["result"] as? Frame else { throw Failure("Respuesta incompleta.") }
                return result
            }
        }
    }

    // Encode the whole request before writing. Legion measures offsets in UTF-8 bytes.
    private func encode(_ request: Frame, id: UUID, paged: Bool) throws -> Data {
        let bytes = try JSONSerialization.data(withJSONObject: request, options: .withoutEscapingSlashes)
        if bytes.count <= 16384 { return bytes + Data([10]) }
        guard paged, bytes.count <= 1048576 else { throw Failure("Mensaje demasiado largo.") }
        var wire = Data()
        var start = 0
        while start < bytes.count {
            var end = min(start + 8000, bytes.count)
            while end < bytes.count && bytes[end] & 0xC0 == 0x80 { end -= 1 }
            let chunk = String(decoding: bytes[start..<end], as: UTF8.self)
            let page: Frame = ["version":1, "request":id.uuidString, "offset":start,
                               "total":bytes.count, "chunk":chunk]
            let line = try JSONSerialization.data(withJSONObject: page, options: .withoutEscapingSlashes)
            guard line.count <= 16384 else { throw Failure("Página IPC demasiado larga.") }
            wire.append(line)
            wire.append(10)
            start = end
        }
        return wire
    }

    static func responsePolicy(_ command: Frame) -> (seconds: Int, mutation: Bool) {
        let op = command["op"] as? String
        let operation = command["operation"] as? Frame
        let action = operation?["action"] as? String
        let patch = op == "cycle" && (action == "apply" || action == "reconcile")
        let registration = op == "instances" && action == "register"
        let mutation = (op == "git_change" && command["confirm"] != nil)
            || (patch && (action == "apply" || operation?["confirm"] != nil))
            || (op == "files" && action == "save") || registration
        // Git may run several 10 s reads plus a 90 s hook or push. Account
        // probes can take 15 s. Keep ordinary interactive calls short.
        if op == "git" || op == "git_change" || patch { return (180, mutation) }
        else if registration || (op == "usage" && command["refresh"] != nil) { return (35, mutation) }
        return (4, mutation)
    }

    func call(_ command: Frame) throws -> Frame {
        guard let handle = connection else { throw Failure("Sin conexión.") }
        let id = UUID()
        let paged = pages && (["files","usage"].contains(command["op"] as? String ?? "") ||
            (command["op"] as? String == "memory" &&
             ["notebook","delete_thread"].contains((command["operation"] as? Frame)?["action"] as? String ?? "")) ||
            (command["op"] as? String == "git_change" && command["confirm"] == nil &&
             (command["change"] as? Frame)?["action"] as? String == "discard") ||
            (command["operation"] as? Frame)?["action"] as? String == "send_provider")
        var request: Frame = ["version":1,"request":id.uuidString,"command":command]
        if paged { request["pages"] = true }
        let wire = try encode(request, id:id, paged:paged)
        let (seconds, mutation) = Self.responsePolicy(command)
        func timeout(_ seconds: Int) -> Bool {
            var value = timeval(tv_sec:seconds, tv_usec:0)
            return setsockopt(handle.fileDescriptor, SOL_SOCKET, SO_RCVTIMEO, &value,
                              socklen_t(MemoryLayout<timeval>.size)) == 0
        }
        if seconds != 4 && !timeout(seconds) { throw Failure("No se pudo ajustar el tiempo de espera.") }
        defer { if seconds != 4 && connected && !timeout(4) { close() } }
        var result: Frame
        do {
            try handle.write(contentsOf:wire)
            result = try receive(handle,id,paged:paged)
        } catch {
            close()
            if mutation { throw Failure("operation_uncertain") }
            throw error
        }
        if let code = result["code"] as? String { throw Failure(code) }
        return result
    }

    func select(_ url: URL, keepTerminals: Bool = false) throws {
        if controls { _ = try call(["op":keepTerminals ? "release_permission" : "revoke_permission"]) }
        let reply = try call(["op":"project_open","root":url.path])
        guard let id = reply["project"] as? String else { throw Failure("Proyecto desconocido.") }
        project = id
        threadID = nil
        lastSeq = 0
    }

    // A second socket to the same helper, without a controller ticket.
    func chatConnection() throws -> Session {
        guard controls, let helper, helper.isRunning, let profile = launcherProfile,
              let handle = try connectSocket(profile.appendingPathComponent("host.sock").path)
        else { throw Failure("Chat sin conexión.") }
        var pid: pid_t = 0
        var size = socklen_t(MemoryLayout.size(ofValue: pid))
        guard getsockopt(handle.fileDescriptor, SOL_LOCAL, LOCAL_PEERPID, &pid, &size) == 0,
              pid == helper.processIdentifier else { throw Failure("El auxiliar ha cambiado.") }
        let chat = Session()
        chat.connection = handle
        let hello = try chat.call(["op":"negotiate","requested":["engine":["chat"]]])
        guard let caps = hello["capabilities"] as? [String], caps.contains("chat.draft"),
              !caps.contains("session.request_permission") else { throw Failure("Canal de chat incompatible.") }
        return chat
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

    // Finder starts apps with a minimal PATH. Preserve explicit search order
    // without evaluating shell startup files or searching the project directory.
    static func launcherEnvironment(_ inherited: [String:String]) -> [String:String] {
        var env = inherited
        var paths = (inherited["PATH"] ?? "").split(separator: ":").map(String.init)
        paths += ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]
        if let home = inherited["HOME"], home.hasPrefix("/"), !home.contains(":") {
            paths += [".local/bin", ".cargo/bin", ".opencode/bin", ".npm-global/bin", ".bun/bin"]
                .map { home + "/" + $0 }
        }
        paths += ["/opt/homebrew/bin", "/opt/homebrew/sbin", "/usr/local/bin", "/usr/local/sbin"]
        var seen = Set<String>()
        env["PATH"] = paths.filter { $0.hasPrefix("/") && seen.insert($0).inserted }.joined(separator: ":")
        return env
    }

    func open(profile: URL, quotaRoots: [String] = []) throws -> String {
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
                var hello:Frame = ["op":"negotiate","requested":["engine":["workspace","chat","memory","tasks","session_control","settings","providers"]]]
                if let proof { hello["proof"] = proof }
                let ready = try call(hello)
                guard let pid = ready["pid"] as? Int, let caps = ready["capabilities"] as? [String],
                      caps.contains("session.status") else {
                    close()
                    throw Failure("Host incompatible. Actualiza Legion.")
                }
                pages = ready["pages"] as? Bool == true
                controls = caps.contains("session.request_permission")
                title = "Legion · PID \(pid) · API v1"
                return title + "\n" + caps.joined(separator:" · ")
            }
            if helper == nil {
                let process = Process()
                process.environment = Self.launcherEnvironment(ProcessInfo.processInfo.environment)
                process.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/legion-host")
                process.arguments = ["--profile", profile.path, "--issue-desktop", "--renew-desktop"]
                for root in quotaRoots { process.arguments?.append(contentsOf:["--quota-root",root]) }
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
