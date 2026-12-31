import Foundation

// Only pass a previously confirmed directory to a newly launched host.
struct QuotaRoot: Codable, Equatable {
  let path: String
  let device: UInt64
  let inode: UInt64

  init(_ url: URL) throws {
    let attrs = try FileManager.default.attributesOfItem(atPath: url.path)
    guard url.resolvingSymlinksInPath().standardizedFileURL.path == url.path,
      attrs[.type] as? FileAttributeType == .typeDirectory,
      let dev = attrs[.systemNumber] as? NSNumber, let ino = attrs[.systemFileNumber] as? NSNumber
    else { throw Failure("Carpeta de proyecto no disponible") }
    path = url.path
    device = dev.uint64Value
    inode = ino.uint64Value
  }

  static func file(_ profile: URL) -> URL { profile.appendingPathComponent("quota-roots.json") }
  static func load(_ profile: URL) throws -> [String: QuotaRoot] {
    let url = file(profile)
    guard FileManager.default.fileExists(atPath: url.path) else { return [:] }
    return try JSONDecoder().decode([String: QuotaRoot].self, from: Data(contentsOf: url))
  }
  static func authorized(in profile: URL) -> [String] {
    guard let grants = try? load(profile) else { return [] }
    return grants.values.compactMap { grant in
      (try? QuotaRoot(URL(fileURLWithPath: grant.path))) == grant ? grant.path : nil
    }
  }
}

extension Bridge {
  func usage(_ project: String, _ root: URL, _ args: Frame, _ confirm: (String) -> Bool) throws
    -> Frame
  {
    let sources = [
      "codex": "Codex · consulta la sesión activa mediante Codex App Server.",
      "opencode": "OpenCode Go · consulta el servicio de uso con la clave configurada en Legion.",
      "claude": "Claude Code · lee el archivo local de estado configurado en Legion.",
    ]
    func instances(_ operation: Frame, _ permission: String) throws -> Frame {
      try authorized(
        project, permission, ["op": "instances", "project": project, "operation": operation])
    }
    let action = args["action"] as? String
    var command: Frame = ["op": "usage", "project": project]
    var grants = try QuotaRoot.load(profile)
    let identity = try QuotaRoot(root)
    switch action {
    case "read": break
    case "instances": return try instances(["action": "list"], "instances")
    case "refresh":
      guard let source = args["source"] as? String, let label = sources[source] else {
        throw Failure("invalid_request")
      }
      guard
        confirm(
          "Actualizar cuota · \(root.path)\n\n\(label)\n\nUna sola lectura. No se envían mensajes ni código."
        )
      else { return ["cancelled": true] }
      command["refresh"] = source
    case "register":
      guard let id = args["source"] as? String, sources[id] != nil,
        let alias = args["alias"] as? String
      else { throw Failure("invalid_request") }
      var target = ["adapter": id, "role": "chat"]
      if id == "opencode" {
        guard let model = args["model"] as? String, model.hasPrefix("opencode-go/") else {
          throw Failure("Usa opencode-go/ seguido del modelo.")
        }
        target["model"] = model
      }
      return try instances(
        ["action": "register", "alias": alias, "target": target], "register_instance")
    case "remove":
      guard let id = args["id"] as? String,
        let entries = try instances(["action": "list"], "instances")["entries"] as? [Frame],
        let entry = entries.first(where: { $0["id"] as? String == id }),
        let alias = entry["alias"] as? String
      else { throw Failure("Instancia desconocida") }
      guard
        confirm(
          "Quitar instancia · \(root.path)\n\nSe eliminará el alias \(alias) del proyecto. No se cerrará la sesión del proveedor."
        )
      else { return ["cancelled": true] }
      return try instances(["action": "remove", "id": id], "remove_instance")
    case "scheduler":
      guard let enabled = args["enabled"] as? Bool else { throw Failure("invalid_request") }
      let message =
        enabled
        ? "Autorizar al iniciar Legion\n\nLos objetivos con gestión de cuota podrán consultar saldos y reanudarse en segundo plano, incluso después de cerrar la ventana. Pueden consumir cuota."
        : "Retirar autorización al iniciar Legion\n\nEl host actual conserva su permiso hasta detenerse. Pausa o cancela los objetivos que no deban reanudarse."
      guard confirm(message + "\n\n" + root.path) else { return ["cancelled": true] }
      guard try QuotaRoot(root) == identity else { throw Failure("project_identity_conflict") }
      _ = try authorized(project, "usage", command)
      grants[project] = enabled ? identity : nil
      try JSONEncoder().encode(grants).write(to: QuotaRoot.file(profile), options: .atomic)
      return ["enabled": enabled]
    default: throw Failure("invalid_request")
    }
    var result = try authorized(project, action == "refresh" ? "refresh_usage" : "usage", command)
    result["enabled"] = grants[project] == identity
    return result
  }
}
