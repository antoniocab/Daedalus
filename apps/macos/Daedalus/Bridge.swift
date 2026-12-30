import Foundation

// All access to Session and the set of user-selected roots is serial.
final class Bridge {
    private let session = Session()
    private var roots: [String: URL] = [:]
    let profile: URL
    init(_ profile: URL) { self.profile = profile }

    func connect() throws -> Frame {
        if !session.connected { _ = try session.open(profile: profile) }
        guard session.controls else {
            session.close()
            throw Failure("El perfil ya tiene un controlador. Cierra la otra ventana y reconecta.")
        }
        return ["connected": true]
    }

    func select(_ url: URL) throws -> Frame {
        _ = try connect()
        let root = url.resolvingSymlinksInPath().standardizedFileURL
        try session.select(root)
        guard let id = session.project else { throw Failure("Proyecto desconocido") }
        roots[id] = root
        return ["project": id, "name": root.lastPathComponent, "path": root.path]
    }

    func perform(_ input: Frame) throws -> Frame {
        if input["op"] as? String == "connect" { return try connect() }
        guard let id = input["project"] as? String, roots[id] != nil,
              let op = input["op"] as? String, let args = input["operation"] as? Frame,
              let action = args["action"] as? String else { throw Failure("Solicitud inválida") }
        if op == "forget" {
            roots.removeValue(forKey: id)
            return [:]
        }
        // Never expose arbitrary Legion commands, tickets or an OS shell to the view.
        let permission: String?
        switch (op, action) {
        case ("files", "list"), ("files", "read"): permission = "files"
        case ("git", "status"), ("git", "diff"): permission = "git"
        case ("chat", "send_provider"):
            guard args["context"] == nil, args["history"] as? Bool == false,
                  args["text"] is String else { throw Failure("Solo se admite el mensaje actual") }
            permission = "external_chat"
        case ("chat", let a) where ["info","event","next","create","draft","send_local","cancel"].contains(a):
            permission = nil
        default: throw Failure("Acción no disponible")
        }
        _ = try connect()
        if let permission {
            let grant = try session.call(["op":"request_permission","project":id,"permission":permission])
            guard let active = grant["active"] as? Frame, active["project"] as? String == id,
                  active["permission"] as? String == permission else { throw Failure("Permiso denegado") }
        }
        defer {
            if permission != nil && session.connected {
                _ = try? session.call(["op":"revoke_permission"])
            }
        }
        let result = try session.call(["op":op,"project":id,"operation":args])
        if result["type"] as? String != "end" {
            guard result["project"] as? String == id else { throw Failure("Proyecto incorrecto") }
        }
        return result
    }
}
