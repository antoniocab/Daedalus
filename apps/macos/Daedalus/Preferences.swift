import Foundation

extension Bridge {
  // All model checks are passive. Credentials remain with the CLI or the host.
  func preferences(_ project: String, _ input: Frame) throws -> Frame {
    _ = try connect()
    func settings(_ operation: Frame) throws -> Frame {
      try authorized(project, nil, ["op": "settings", "project": project, "operation": operation])
    }
    func probe(_ id: String, _ role: String, model: String? = nil) throws -> String {
      var query = ["adapter": id, "role": role]
      query["model"] = model
      let result = try session.call(["op": "provider_check", "query": query])
      guard let status = result["availability"] as? Frame,
        let runtime = status["runtime"] as? String
      else { throw Failure("Proveedor desconocido") }
      return runtime
    }
    guard let uuid = UUID(uuidString: project) else { throw Failure("Proyecto desconocido") }
    let url = profile.appendingPathComponent("models-" + uuid.uuidString + ".json")
    func models() throws -> [String: String] {
      guard FileManager.default.fileExists(atPath: url.path) else { return [:] }
      return try JSONDecoder().decode([String: String].self, from: Data(contentsOf: url))
    }
    switch input["action"] as? String {
    case "models":
      return ["models": try models()]
    case "get":
      var current = try settings(["action": "get"])
      let result = try session.call(["op": "providers"])
      guard let catalog = result["catalog"] as? Frame,
        let profiles = catalog["profiles"] as? [String: Frame]
      else { throw Failure("Catálogo no disponible") }
      var runtime = [String: String]()
      for (id, info) in profiles where info["evidence"] as? String != "pending" {
        let role = info["direct"] as? Bool == true ? "direct" : "chat"
        do { runtime[id] = try probe(id, role) } catch let error as Failure
          where error.reason == "unsupported_role"
        { continue }
      }
      current["profiles"] = profiles
      current["runtime"] = runtime
      current["models"] = try models()
      return current
    case "save_models":
      guard let values = input["models"] as? [String: String], values.count <= 16,
        let expected = input["expected"] as? [String: String], expected == (try models())
      else { throw Failure("task_conflict") }
      for (id, value) in values {
        let ids = value.components(separatedBy: ",").map { $0.trimmingCharacters(in: .whitespaces) }
        guard !ids.contains(""), ids.count <= 16, Set(ids).count == ids.count else {
          throw Failure("Comprueba los identificadores de " + id)
        }
        do { for model in ids { _ = try probe(id, "chat", model: model) } } catch let error as Failure
          where error.reason == "invalid_request"
        {
          throw Failure("ID de modelo no válido para " + id)
        }
      }
      try JSONEncoder().encode(values).write(to: url, options: .atomic)
      return ["models": values]
    case "set_mode":
      let previous = try settings(["action": "get"])
      guard let expected = input["expected"], let original = previous["mode"] as? NSObject,
        original.isEqual(expected), let mode = input["value"] as? Frame
      else { throw Failure("task_conflict") }
      if mode["mode"] as? String == "team" {
        guard let team = mode["team"] as? Frame, let coordinator = team["coordinator"] as? String,
          let workers = team["workers"] as? [String], workers.count <= 16,
          !workers.contains(coordinator), Set(workers).count == workers.count,
          !workers.isEmpty || team["role"] as? String == "participate"
        else { throw Failure("Selecciona al menos un ejecutor") }
        _ = try probe(coordinator, "cycle_coordinator")
        for id in workers { _ = try probe(id, "executor") }
        if team["role"] as? String == "participate" { _ = try probe(coordinator, "executor") }
      }
      return try settings(["action": "set_mode", "value": mode])
    case "effort":
      guard let expected = input["expected"] as? Frame, let value = input["value"] as? Frame
      else { throw Failure("invalid_request") }
      return try settings(["action": "compare_effort", "expected": expected, "value": value])
    default: throw Failure("Acción no disponible")
    }
  }
}
