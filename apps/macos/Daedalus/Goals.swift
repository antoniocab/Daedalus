import Foundation

extension Bridge {
  func goal(_ project: String, _ args: Frame, _ root: URL, _ review: (PatchReview) -> Bool, _ confirm: (String) -> Bool) throws -> Frame {
    guard let action = args["action"] as? String, let thread = args["thread"] as? String,
      UUID(uuidString: thread) != nil
    else { throw Failure("Hilo inválido") }
    func send(_ op: String, _ fields: Frame, _ grant: String? = nil) throws -> Frame {
      var command = fields
      command["op"] = op
      command["project"] = project
      return try authorized(project, grant, command)
    }
    func cycle(_ operation: Frame, _ permission: String? = nil) throws -> Frame {
      try send("cycle", ["operation": operation], permission)
    }
    func status(_ id: Int) throws -> Frame {
      let result = try send("goal_status", ["goal": id])
      guard result["goal"] as? Int == id, let view = result["view"] as? Frame,
        view["thread"] as? String == thread
      else { throw Failure("Objetivo de otro hilo") }
      return result
    }
    if action == "setup" || action == "run" {
      let settings = try send("settings", ["operation": ["action": "get"]])
      let mode = settings["mode"] as? Frame
      if action == "setup" { return settings }
      let providers = ["opencode", "codex", "claude", "api"]
      guard let task = args["task"] as? String, !task.isEmpty,
        let files = args["files"] as? [String], !files.isEmpty,
        files.allSatisfy({ !$0.isEmpty && !$0.contains("\n") && !$0.contains("\r") }),
        let key = args["key"] as? String, UUID(uuidString: key) != nil,
        let coordinator = args["coordinator"] as? String, providers.contains(coordinator),
        let worker = args["worker"] as? String, providers.contains(worker),
        let planner = args["planner"] as? String, let model = args["model"] as? String,
        let reviewer = args["reviewAdapter"] as? String, providers.contains(reviewer),
        let reviewModel = args["reviewModel"] as? String,
        let coordinatorEffort = args["coordinatorEffort"] as? String,
        let workerEffort = args["workerEffort"] as? String,
        let reviewEffort = args["reviewEffort"] as? String,
        [coordinatorEffort, workerEffort, reviewEffort].allSatisfy({ ["auto","low","medium","high","default"].contains($0) }),
        [planner, model, reviewModel].allSatisfy({ !$0.isEmpty && !$0.contains(where: \.isWhitespace) }),
        let budget = args["budget"] as? Int, (3...10).contains(budget)
      else { throw Failure("Comprueba los modelos, archivos y presupuesto") }
      let context = args["context"] as? [String] ?? []
      let recall = (args["recall"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
      let delegation = args["delegation"] as? String ?? "auto"
      let parallel = args["parallel"] as? Int ?? 1
      guard ["auto", "propose", "adaptive"].contains(delegation), (1...4).contains(parallel),
        context.allSatisfy({ !$0.isEmpty && !$0.contains("\n") && !$0.contains("\r") }),
        !recall.contains("\n"), !recall.contains("\r")
      else { throw Failure("Comprueba la delegación y el contexto") }
      let verification = args["verification"] as? String ?? "auto"
      guard ["auto", "manual", "assisted"].contains(verification) else { throw Failure("Verificación desconocida") }
      if let mode {
        guard let team = mode["team"] as? Frame, let leader = team["coordinator"] as? String,
          let workers = team["workers"] as? [String],
          coordinator == leader || workers.contains(coordinator),
          reviewer == leader || workers.contains(reviewer),
          worker == leader || workers.contains(worker),
          (worker != coordinator && worker != leader) || team["role"] as? String == "participate"
        else { throw Failure("El equipo no coincide con la configuración del proyecto") }
      }
      let info = try send("chat", ["operation": ["action": "info", "thread": thread]])
      if let previous = info["cycle_goal"] as? Int {
        let current = try status(previous)
        guard let state = current["state"] as? String,
          ["applied", "rejected", "cancelled", "failed"].contains(state)
        else { throw Failure("Ya existe un objetivo pendiente en este hilo") }
      }
      let quota = args["quota"] as? String ?? ""
      let cost = args["cost"] as? Int ?? 100
      let important = args["important"] as? Bool == true
      var quotaNotice = "Cuota · control manual"
      if !quota.isEmpty {
        let policies = ["balanced":"Equilibrada", "saving":"Ahorro", "night":"Nocturna"]
        guard let label = policies[quota], (1...10000).contains(cost) else { throw Failure("invalid_request") }
        let snapshot = try usage(project, root, ["action":"read"], confirm)
        guard snapshot["enabled"] as? Bool == true, let report = snapshot["report"] as? Frame,
              report["scheduler_enabled"] as? Bool == true else {throw Failure("Autoriza este proyecto en /usage y reinicia Legion.")}
        quotaNotice = "Cuota · \(label) · estimación por intento \(Double(cost)/100)% · prioridad \(important ? "alta":"normal")\nPermite consultas y reanudaciones automáticas en segundo plano. El consumo real puede ser mayor."
      }
      let setup = mode == nil ? "Se guardará este equipo en el proyecto.\n" : ""
      let fullReview = coordinator == reviewer && planner == reviewModel
      let effective = delegation == "adaptive" && (!quota.isEmpty || verification == "assisted") ? "auto" : delegation
      let policy = ["auto":"automático", "propose":"pausa tras el plan", "adaptive":"adaptativo · puede enviar todos los editables al ejecutor en una tarea"]
      guard
        confirm(
          """
          Iniciar objetivo · \(project)
          \(setup)Coordina · \(coordinator) / \(planner) · \(coordinatorEffort)
          Ejecuta · \(worker) / \(model) · \(workerEffort)
          Revisa · \(reviewer) / \(reviewModel) · \(reviewEffort)
          El revisor recibirá el objetivo, las diferencias y las pruebas en cada revisión.
          \(fullReview ? "El mismo coordinador revisará también el plan, los originales, el contexto y la memoria." : "El revisor no recibe el plan, los originales ni la memoria por separado.")
          Coordinador y ejecutores comparten contexto y recuerdos. Las tareas leen los archivos modificados por sus dependencias directas.
          Contexto · \(context.isEmpty ? "ninguno" : context.joined(separator: ", "))
          Memoria · \(recall.isEmpty ? "ninguna" : recall)
          Reparto · \(policy[effective]!) · máximo \(quota.isEmpty ? parallel : 1) en paralelo
          Verificación · \(verification)
          Hasta \(budget) llamadas · 600 s · 2 intentos
          \(quotaNotice)
          Puede consumir cuota y ejecutar pruebas del proyecto. Usa solo proyectos de confianza.
          Se compartirán la tarea, el código seleccionado y los cambios necesarios para la revisión.

          Alcance autorizado · test: editar prueba · + crear archivo
          \(files.joined(separator:"\n"))

          \(task)
          """)
      else { return ["cancelled": true] }
      if mode == nil {
        let team: Frame = [
          "coordinator": coordinator, "workers": Array(Set([worker, reviewer]).subtracting([coordinator])).sorted(),
          "role": coordinator == worker ? "participate" : "coordinate_only",
        ]
        _ = try send(
          "settings",
          ["operation": ["action": "set_mode", "value": ["mode": "team", "team": team]]])
      }
      var job: Frame = [
        "key": key, "task": task, "thread": thread, "files": files, "context": context, "share_inputs": true,
        "options": ["verification": verification],
        "attempts": 2, "autonomous": true, "delegation": delegation, "call_budget": budget,
        "parallel": parallel, "time_budget": 600, "coordinator_model": planner, "worker": worker,
        "worker_model": model,
        "selection": [
          "coordinator":coordinator, "coordinator_effort":coordinatorEffort, "worker_effort":workerEffort,
          "review_adapter":reviewer, "review_model":reviewModel,
          "review_effort":reviewEffort,"share_review":true
        ] as Frame,
      ]
      if !recall.isEmpty { job["recall"] = recall }
      if !quota.isEmpty {
        job["quota"] = quota
        job["quota_cost"] = cost
        job["important"] = important
      }
      return try cycle(["action": "run", "job": job], "run")
    }
    guard let id = args["goal"] as? Int else { throw Failure("Falta el objetivo") }
    let current = try status(id)
    if action == "status" { return current }
    let labels = [
      "pause": "Pausar", "continue": "Reanudar (puede consumir cuota)", "cancel": "Cancelar",
      "reject": "Rechazar", "show": "Ver propuesta", "approve": "Aprobar",
      "apply": "Aplicar al proyecto", "reconcile": "Revisar recuperación",
    ]
    guard let label = labels[action], let view = current["view"] as? Frame,
      let actions = view["actions"] as? [String], actions.contains("cycle." + action)
    else { throw Failure("Acción no disponible") }
    var operation: Frame = ["action": action, "goal": id]
    let prompt = "\(label) · #\(id) · \(project)\n\(view["objective"] as? String ?? "")\n\n"
    if action == "reconcile" {
      guard actions.contains("cycle.reconcile_confirm") else { throw Failure("Acción no disponible") }
      let preview = try cycle(operation)
      guard preview["type"] as? String == "patch_recovery",
        preview["project"] as? String == project, preview["goal"] as? Int == id,
        let code = preview["confirmation"] as? String, !code.isEmpty,
        let outcome = preview["outcome"] as? String
      else { throw Failure("No se pudo verificar el intento pendiente") }
      let consequence: String
      switch outcome {
      case "applied":
        consequence = "Los archivos coinciden con el resultado esperado. Marcar como aplicado."
      case "review":
        consequence = "La base está intacta. Volver a revisión y exigir otra aprobación."
      case "rejected":
        consequence = "Hay cambios distintos de la base y del resultado esperado. Cerrar el intento como rechazado y conservar los archivos tal como están."
      default: throw Failure("Resultado de recuperación desconocido")
      }
      guard confirm("Recuperar objetivo #\(id) · \(root.path)\n\n\(consequence)\n\nLegion no escribirá archivos ni repetirá el parche.")
      else { return current }
      operation["confirm"] = code
      let result = try cycle(operation, "apply")
      guard result["type"] as? String == "accepted" else { throw Failure("operation_uncertain") }
      return try status(id)
    }
    if let decision = PatchReview.Decision(rawValue: action) {
      var detail = ""
      var offset = 0
      var receipt: String?
      while true {
        let page = try cycle(["action": "show", "goal": id, "offset": offset])
        guard page["goal"] as? Int == id, let chunk = page["chunk"] as? String,
          let token = page["token"] as? String, receipt == nil || receipt == token,
          offset + chunk.utf8.count <= 2_097_152
        else { throw Failure("Revisa la propuesta desde Legion CLI") }
        receipt = token
        detail += chunk
        if page["next"] is NSNull || page["next"] == nil { break }
        guard let next = page["next"] as? Int, next > offset, next == offset + chunk.utf8.count
        else { throw Failure("Propuesta incompleta") }
        offset = next
      }
      let patch = try PatchReview(detail: detail, root: root, goal: id, decision: decision)
      guard review(patch), decision != .show else { return current }
      operation["token"] = receipt
    } else if !confirm(prompt) { return current }
    _ = try cycle(operation, action)
    return try status(id)
  }
}
