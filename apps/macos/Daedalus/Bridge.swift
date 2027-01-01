import Foundation

// All access to Session and the set of user-selected roots is serial.
final class Bridge {
    let session = Session()
    private let chatQueue = DispatchQueue(label: "Daedalus.Chat")
    private var chatSocket: Session?
    private var chatProjects = Set<String>()

    // Keep permission-bearing commands on the controller. Never replay a
    // mutation after a failed write, even if the socket disconnected.
    func routeChat(_ input: Frame, reply: @escaping (Any?, String?) -> Void, fallback: @escaping () -> Void) {
        guard input["op"] as? String == "chat", let id = input["project"] as? String,
              let args = input["operation"] as? Frame, let action = args["action"] as? String,
              ["draft","cancel","event","info","next"].contains(action) else { fallback(); return }
        chatQueue.async {
            guard self.chatProjects.contains(id), let channel = self.chatSocket, channel.connected
            else { fallback(); return }
            do {
                let result = try channel.call(["op":"chat","project":id,"operation":args])
                guard result["type"] as? String == "end" || result["project"] as? String == id
                    else { throw Failure("Proyecto incorrecto") }
                DispatchQueue.main.async { reply(result,nil) }
            } catch {
                DispatchQueue.main.async { reply(nil,error.localizedDescription) }
            }
        }
    }
    private var roots: [String: URL] = [:]
    private var terminals: [String:String] = [:]
    let profile: URL
    init(_ profile: URL) { self.profile = profile }

    func connect() throws -> Frame {
        let reconnecting = !session.connected
        if reconnecting { clockTurn = nil; terminals.removeAll(); _ = try session.open(profile: profile, quotaRoots: QuotaRoot.authorized(in:profile)) }
        guard session.controls else {
            session.close()
            throw Failure("El perfil ya tiene un controlador. Cierra la otra ventana y reconecta.")
        }
        if reconnecting {
            let channel = try? session.chatConnection()
            chatQueue.async { self.chatSocket = channel }
        }
        return ["connected": true]
    }

    private struct Tab: Codable {
        let project: String
        let path: String
        var thread: String?
    }
    private func clockStore(_ id:String) throws -> ClockProfile {
        guard let project = UUID(uuidString:id) else { throw Failure("Proyecto inválido") }
        let directory = profile.appendingPathComponent("clock-"+project.uuidString,isDirectory:true)
        guard directory.resolvingSymlinksInPath().standardizedFileURL.path ==
              profile.resolvingSymlinksInPath().appendingPathComponent(directory.lastPathComponent).path
            else { throw Failure("Perfil de Reloj inválido") }
        return ClockProfile(directory:directory)
    }

    private enum ClockMode: String, Codable { case off, review, auto }
    private var clockTurn: (project:String, thread:String, key:String, model:String)?
    private struct Layout: Codable {
        var clockModes: [String:ClockMode]?
        var tabs: [Tab] = []
        var strictChat: Set<String>?
        var active: String?
    }
    private var layout = Layout()
    private var file: URL { profile.appendingPathComponent("tabs.json") }
    private func persist(_ next: Layout) throws {
        try PrivateState.save(next, to: file)
        if let turn = clockTurn, next.active != turn.project ||
           !next.tabs.contains(where: { $0.project == turn.project && $0.thread == turn.thread }) {
            clockTurn = nil
        }
        layout = next
    }

    private func restore() throws -> Frame {
        _ = try connect()
        let saved = try PrivateState.read(file, fallback: Layout())
        var projects = [Frame]()
        var valid = Layout(clockModes:saved.clockModes, strictChat:saved.strictChat)
        for tab in saved.tabs {
            let url = URL(fileURLWithPath:tab.path)
            var directory: ObjCBool = false
            guard FileManager.default.fileExists(atPath:tab.path,isDirectory:&directory), directory.boolValue,
                  url.resolvingSymlinksInPath().standardizedFileURL.path == tab.path,
                  !valid.tabs.contains(where: { $0.project == tab.project }) else { continue }
            do {
                var item = try select(url, expected:tab.project)
                if let thread = tab.thread { item["thread"] = thread }
                projects.append(item)
                valid.tabs.append(tab)
            } catch {
                if !session.connected { throw error }
            }
        }
        valid.active = valid.tabs.first(where: { $0.project == saved.active })?.project ?? valid.tabs.first?.project
        layout = valid
        return ["projects":projects,"active":valid.active ?? "", "skipped":saved.tabs.count - projects.count]
    }

    func select(_ url: URL, expected: String? = nil) throws -> Frame {
        _ = try connect()
        let root = url.resolvingSymlinksInPath().standardizedFileURL
        try session.select(root, keepTerminals:true)
        guard let id = session.project else { throw Failure("Proyecto desconocido") }
        if let expected {
            guard id == expected else { throw Failure("El proyecto ha cambiado.") }
        } else {
            var next = layout
            if !next.tabs.contains(where: { $0.project == id }) {
                next.tabs.append(Tab(project:id,path:root.path))
            }
            next.active = id
            try persist(next)
        }
        roots[id] = root
        chatQueue.async { self.chatProjects.insert(id) }
        return ["project": id, "name": root.lastPathComponent, "path": root.path]
    }

    func desktopTarget(_ input: Frame) throws -> DesktopTarget {
        guard input["op"] as? String == "desktop", let id = input["project"] as? String,
              let root = roots[id], let args = input["operation"] as? Frame,
              let action = args["action"] as? String, let path = args["path"] as? String
        else { throw Failure("Proyecto no disponible.") }
        let result = try perform(input)
        guard result["type"] as? String == "desktop_target",
              result["capability"] as? String == action, result["path"] as? String == path,
              let device = result["device"] as? NSNumber, let inode = result["inode"] as? NSNumber
        else { throw Failure("Destino incorrecto.") }
        return DesktopTarget(root:root, path:path, device:device.uint64Value, inode:inode.uint64Value,
                             reveal:action == "reveal")
    }

    private func terminalCommand(_ project:String, _ args:Frame) throws -> Frame {
        guard let action = args["action"] as? String,
              ["open","write","read","interrupt","resize","processes","stop_job","close"].contains(action)
        else { throw Failure("Operación de terminal inválida.") }
        if action == "open" {
            guard terminals[project] == nil else { throw Failure("Ya hay una terminal activa.") }
        } else {
            guard session.connected else { terminals.removeAll(); throw Failure("not_active") }
            guard let id = args["id"] as? String, terminals[project] == id else { throw Failure("not_active") }
        }
        do {
            let result = try authorized(project,"terminal",["op":"terminal","project":project,"operation":args])
            guard let id = result["id"] as? String, action == "open" || id == terminals[project]
            else { throw Failure("Terminal incorrecta.") }
            terminals[project] = action == "close" ? nil : id
            return result
        } catch {
            if !session.connected || error.localizedDescription == "not_active" { terminals[project] = nil }
            throw error
        }
    }

    func perform(_ input: Frame, chooseShell: ((String)->String?)? = nil, review: ((PatchReview) -> Bool)? = nil, confirm: ((String) -> Bool)? = nil) throws -> Frame {
        if input["op"] as? String == "restore" { return try restore() }
        if input["op"] as? String == "connect" { return try connect() }
        guard let id = input["project"] as? String, roots[id] != nil,
              let op = input["op"] as? String, let args = input["operation"] as? Frame,
              let action = args["action"] as? String else { throw Failure("Solicitud inválida") }
        if ["focus","thread","forget"].contains(op), let index = layout.tabs.firstIndex(where: { $0.project == id }) {
            var next = layout
            if op == "forget" {
                if let terminal = terminals[id] {
                    do { _ = try terminalCommand(id, ["action":"close","id":terminal]) }
                    catch where terminals[id] == nil { /* Already disconnected. */ }
                }
                next.tabs.remove(at:index)
                if next.active == id { next.active = next.tabs.last?.project }
            } else if op == "focus" {
                next.active = id
            } else if action == "clear" {
                next.tabs[index].thread = nil
            } else {
                guard let thread = args["thread"] as? String, UUID(uuidString:thread) != nil else { throw Failure("Hilo inválido") }
                next.tabs[index].thread = thread
            }
            try persist(next)
            if op == "forget" {
                roots.removeValue(forKey:id)
                chatQueue.async { self.chatProjects.remove(id) }
            }
            return [:]
        }
        // Never expose arbitrary Legion commands, tickets or an OS shell to the view.
        var operation = args
        let permission: String?
        switch (op, action) {
        case ("computer", "profile"):
            let current = layout.clockModes?[id] ?? .review
            guard let raw = args["mode"] as? String else {
                do {
                    let state = try clockStore(id).read()
                    return ["mode":current.rawValue,"pending":state.previous != nil]
                } catch {
                    return ["mode":current.rawValue,"unreadable":true]
                }
            }
            guard layout.active == id, let mode = ClockMode(rawValue:raw), let root = roots[id],
                  let confirm else { throw Failure("Perfil no disponible") }
            if mode == .auto && current != .auto && !confirm(root.path) {
                return ["mode":current.rawValue]
            }
            clockTurn = nil
            var next = layout
            var modes = layout.clockModes ?? [:]
            modes[id] = mode
            next.clockModes = modes
            try persist(next)
            return ["mode":mode.rawValue]
        case ("computer", "clock_format"), ("computer", "test_clock"), ("computer", "observe_clock"), ("computer", "agent_clock"):
            guard let confirm, let root = roots[id], layout.active == id,
                  let thread = args["thread"] as? String,
                  layout.tabs.contains(where: { $0.project == id && $0.thread == thread })
                  else { throw Failure("Selecciona el chat activo para la prueba.") }
            let info = try authorized(id,nil,["op":"chat","project":id,"operation":["action":"info","thread":thread]])
            guard info["archived"] as? Bool == false else { throw Failure("Selecciona el chat activo para la prueba.") }
            let mode = layout.clockModes?[id] ?? .review
            guard mode != .off else { return ["status":"off"] }
            var prompt = root.path
            let nonce = UUID().uuidString.lowercased()
            var probe:Frame = ["action":action,"nonce":nonce]
            if action == "clock_format" {
                guard let raw = args["mode"] as? String, let adjustment = ClockProfile.Mode(rawValue:raw),
                      adjustment != .inspect else { throw Failure("Ajuste inválido") }
                let store = try clockStore(id)
                guard let initial = try? store.read() else { return ["status":"unreadable","unreadable":true] }
                if initial.previous != nil && adjustment != .restore {
                    return ["status":"pending","pending":true,"hours":initial.hours]
                }
                if adjustment == .restore && initial.previous == nil { return ["status":"clean"] }
                let target = adjustment == .restore || adjustment == .keep12 ? 12 : 24
                if initial.hours == target { return ["status":"unchanged","hours":target] }
                let purpose = adjustment == .temporary ? "Se comprobará el cambio tras reabrir y se restaurará el valor previo." :
                    (adjustment == .restore ? "Se recuperará el formato previo al ensayo interrumpido." : "Se conservará este formato en el perfil de ensayo del proyecto.")
                guard confirm("Reloj · \(initial.hours) h → \(target) h\n" + purpose + "\nSolo afecta a Reloj, sin modificar macOS.\n\nProyecto · " + prompt)
                    else { return ["status":"denied","pending":initial.previous != nil] }
                probe["mode"] = raw
                let grant = try authorized(id,adjustment.persistent ? "persist_clock" : "temporary_clock",[
                    "op":"desktop","project":id,"operation":probe
                ])
                guard grant["type"] as? String == "clock_format_granted", grant["mode"] as? String == raw,
                      grant["nonce"] as? String == nonce else { throw Failure("Permiso inválido") }
                try FileManager.default.createDirectory(at:store.directory,withIntermediateDirectories:true,attributes:[.posixPermissions:0o700])
                return try ClockProbe.format(store,initial:initial,mode:adjustment)
            }
            if action == "test_clock" {
                // Automatic observation never authorizes input.
                guard confirm(prompt) else { return ["status":"denied"] }
                let grant = try authorized(id,"test_clock",[
                    "op":"desktop","project":id,"operation":probe
                ])
                guard grant["type"] as? String == "clock_test_granted",
                      grant["nonce"] as? String == nonce else { throw Failure("Permiso inválido") }
                return try ClockProbe.testPair()
            }
            if action == "agent_clock" {
                guard let turn = clockTurn, turn.project == id, turn.thread == thread,
                      args["key"] as? String == turn.key else { throw Failure("Solicitud caducada") }
                clockTurn = nil
                prompt += "\nModelo · " + turn.model
                probe["thread"] = thread
                probe["key"] = turn.key
            }
            guard mode == .auto || confirm(prompt) else { return ["status":"denied"] }
            let grant = try authorized(id, "observe_clock", [
                "op":"desktop", "project":id, "operation":probe
            ])
            guard grant["type"] as? String == "clock_observation_granted",
                  grant["nonce"] as? String == nonce else { throw Failure("Permiso inválido") }
            return ["status":try ClockProbe.observe() ? "visible" : "unverified"]
        case ("usage", _):
            guard let confirm, let root = roots[id] else { throw Failure("permission_denied") }
            return try usage(id, root, args, confirm)
        case ("preferences", _):
            return try preferences(id, args)
        case ("goal", _):
            guard let confirm, let review, let root = roots[id] else { throw Failure("permission_denied") }
            return try goal(id,args,root,review,confirm)
        case ("terminal", "open"):
            guard let root = roots[id], let chooseShell, args["shell"] == nil else { throw Failure("permission_denied") }
            guard let shell = chooseShell(root.path) else { return ["cancelled":true] }
            operation["shell"] = shell
            return try terminalCommand(id,operation)
        case ("terminal", _): return try terminalCommand(id,args)
        case ("files", "list"), ("files", "read"): permission = "files"
        case ("files", "save"): permission = "file_write"
        case ("desktop", "open_external"), ("desktop", "reveal"): permission = action
        case ("git", "status"), ("git", "diff"): permission = "git"
        case ("memory", let a) where ["notebook","decide","revise","forget","delete_thread"].contains(a):
            permission = nil
        case ("chat", "archive"): permission = nil
        case ("chat", "strict"):
            if let value = args["enabled"] as? Bool {
                var next = layout
                var strict = next.strictChat ?? []
                if value { strict.insert(id) } else { strict.remove(id) }
                next.strictChat = strict
                try persist(next)
            }
            return ["enabled":layout.strictChat?.contains(id) == true]
        case ("chat", "send_provider"):
            guard let confirm, args["context"] == nil, args["history"] as? Bool == false,
                  args["text"] is String, let ids = operation.removeValue(forKey:"selected") as? [String],
                  let paths = operation.removeValue(forKey:"paths") as? [String],
                  let recall = operation.removeValue(forKey:"recall") as? String,
                  paths.count <= 8, ids.count <= 20 else { throw Failure("Selección inválida") }
            clockTurn = nil
            if (args["text"] as? String)?.hasPrefix("/computer ") == true {
                guard ids.isEmpty, paths.isEmpty, recall.isEmpty else {
                    throw Failure("Computer Use requiere un mensaje sin contexto adicional")
                }
                guard layout.clockModes?[id] != .off, layout.active == id,
                      let thread = args["thread"] as? String,
                      layout.tabs.contains(where: { $0.project == id && $0.thread == thread }),
                      let key = args["key"] as? String, let target = args["target"] as? Frame,
                      let model = target["model"] as? String else { throw Failure("Computer Use desactivado o chat inactivo") }
                clockTurn = (id,thread,key,model)
            }
            operation["preview"] = false
            let extra = !ids.isEmpty || !paths.isEmpty || !recall.isEmpty
            if extra || layout.strictChat?.contains(id) == true {
                var context:Frame = ["selected":ids]
                if !recall.isEmpty { context["recall"] = recall }
                var revisions = [(String,String)]()
                if !paths.isEmpty {
                    var files = [[String:String]]()
                    for path in paths {
                        let file = try authorized(id,"files",["op":"files","project":id,"operation":["action":"read","path":path]])
                        guard let text = file["text"] as? String, text.utf8.count <= 8192, let revision = file["revision"] as? String else {
                            throw Failure("Cada adjunto debe ser texto de hasta 8 KiB.")
                        }
                        revisions.append((path,revision))
                        files.append(["path":path,"text":text])
                    }
                    context["attachments"] = paths
                    context["files"] = files
                }
                var preview = operation
                preview["preview"] = true
                if extra { preview["context"] = context }
                let result = try authorized(id,nil,["op":"chat","project":id,"operation":preview])
                guard result["type"] as? String == "chat_preview",
                      let prompt = result["prompt"] as? String, let proof = result["confirmation"] as? String
                      else { throw Failure("No se pudo preparar el envío") }
                guard confirm(prompt) else { return ["cancelled":true] }
                // The host binds the authorized snapshot. Check that the selected
                // project files still match it after the native review closes.
                for (path, revision) in revisions {
                    let current = try authorized(id,"files",["op":"files","project":id,"operation":["action":"read","path":path]])
                    guard current["revision"] as? String == revision else {
                        throw Failure("El adjunto cambió durante la revisión. Revisa el contexto y vuelve a enviar.")
                    }
                }
                if extra {
                    context["confirmation"] = proof
                    operation["context"] = context
                }
            }
            // Smoke runs never dispatch a message to an installed provider.
            if CommandLine.arguments.contains("--smoke") {
                #if GOAL_FIXTURE
                // Only the isolated acceptance build can reach the mock CLI.
                if CommandLine.arguments.contains("--goal-test"), !extra,
                   let target = args["target"] as? Frame,
                   target["provider"] as? String == "opencode",
                   target["model"] as? String == "opencode/test-free",
                   ["Eco de aceptación", "/computer comprobar Reloj"].contains(args["text"] as? String ?? ""),
                   let dir = ProcessInfo.processInfo.environment["DAEDALUS_TEST_DIR"],
                   ProcessInfo.processInfo.environment["PATH"]?.hasPrefix(dir + "/bin:") == true,
                   FileManager.default.isExecutableFile(atPath:dir + "/bin/opencode") {
                    return try authorized(id,"external_chat",["op":"chat","project":id,"operation":operation])
                }
                #endif
                print("OK · envío directo sin ventana")
                return ["cancelled":true]
            }
            permission = "external_chat"
        case ("chat", let a) where ["info","event","next","create","draft","send_local","cancel","clear"].contains(a):
            permission = nil
        default: throw Failure("Acción no disponible")
        }
        return try authorized(id,permission,["op":op,"project":id,"operation":operation])
    }

    // Only the native client holds the confirmation. Ask for the mutation grant
    // after the review dialog, never while waiting for the user.
    func gitChange(_ input: Frame, approve: (URL, String, Frame) -> Bool) throws -> Frame {
        guard let id = input["project"] as? String, let root = roots[id],
              let change = input["operation"] as? Frame, let action = change["action"] as? String,
              ["stage","unstage","discard","commit","publish"].contains(action) else { throw Failure("Operación Git inválida.") }
        var command: Frame = ["op":"git_change","project":id,"change":change]
        let preview = try authorized(id,"git",command)
        guard preview["type"] as? String == "git_review", let review = preview["review"] as? Frame,
              let reviewed = review["change"] as? Frame, NSDictionary(dictionary:change).isEqual(to:reviewed),
              let proof = review["confirmation"] as? String else { throw Failure("Revisión Git inválida.") }
        guard approve(root,action,review) else { return ["cancelled":true] }
        command["confirm"] = proof
        let result = try authorized(id,action,command)
        guard result["type"] as? String == "git_changed" else { throw Failure("operation_uncertain") }
        return result
    }

    func authorized(_ id:String, _ permission:String?, _ command:Frame) throws -> Frame {
        _ = try connect()
        if let permission {
            let grant = try session.call(["op":"request_permission","project":id,"permission":permission])
            guard let active = grant["active"] as? Frame, active["project"] as? String == id,
                  active["permission"] as? String == permission else { throw Failure("Permiso denegado") }
        }
        defer {
            if permission != nil && session.connected {
                do { _ = try session.call(["op":"release_permission"]) } catch { session.close() }
            }
        }
        var result = try session.call(command)
        // The host drops the snapshot on release. Consume all pages before
        // returning the grant, without interleaving another project's request.
        if command["op"] as? String == "git", var operation = command["operation"] as? Frame {
            var entries = [Frame]()
            var patch = ""
            let listing = operation["action"] as? String == "status"
            var offset = 0
            var revision: String?
            while true {
                guard result["project"] as? String == id else { throw Failure("Proyecto incorrecto") }
                if listing, let rows = result["changes"] as? [Frame] {
                    entries.append(contentsOf:rows)
                    guard entries.count <= 100_000 else { throw Failure("git_limit") }
                } else if !listing, let part = result["patch"] as? String {
                    patch += part
                    guard patch.utf8.count <= 2_097_152 else { throw Failure("git_limit") }
                } else { throw Failure("Respuesta Git no válida") }
                if result["next"] == nil || result["next"] is NSNull { break }
                guard let next = result["next"] as? Frame, let index = next["offset"] as? Int,
                      index > offset, index == (listing ? entries.count : patch.utf8.count),
                      let token = next["revision"] as? String, revision == nil || revision == token
                else { throw Failure("Página Git no válida") }
                revision = token
                offset = index
                operation["cursor"] = next
                result = try session.call(["op":"git","project":id,"operation":operation])
            }
            if listing { result["changes"] = entries } else { result["patch"] = patch }
        }
        if result["type"] as? String != "end" && !(result["type"] as? String == "accepted" && command["op"] as? String == "cycle") {
            guard result["project"] as? String == id else { throw Failure("Proyecto incorrecto") }
        }
        return result
    }
}
