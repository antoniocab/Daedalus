// Runs in the bundled WKWebView with a disposable profile and no provider access.
void (async () => {
  const $ = (s) => document.querySelector(s);
  const wait = async (test, name) => {
    const start = Date.now();
    for (let i = 0; i < (window.goalTest ? 650 : 150); i++) {
      if (test()) return;
      if (
        name.startsWith("D-002") &&
        i > 10 &&
        $(".clockMode:enabled") &&
        $(".clockCard")
      ) {
        throw Error(
          name +
            " · " +
            $(".clockCard").textContent +
            " · " +
            ($(".bottom [role=alert]")?.textContent ?? ""),
        );
      }
      if (Date.now() - start > 40000) break;
      if (window.goalTest && $(".usagePanel [role=alert]"))
        throw Error(name + " · " + $(".usagePanel [role=alert]").textContent);
      if (i === 90 && $(".goals"))
        throw Error(name + " · " + $(".goals").innerText.slice(0, 400));
      if (i === 45 && $(".usagePanel"))
        throw Error(name + " · " + $(".usagePanel").innerText.slice(0, 600));
      await new Promise((resolve) => setTimeout(resolve, 60));
    }
    throw Error(name + " · " + document.body.innerText.slice(0, 400));
  };
  function selectRole(field, role, value) {
    const select = $("[data-" + field + "=" + role + "]");
    select.value = value;
    if (select.value !== value)
      throw Error("Opción ausente · " + role + " " + value);
    select.dispatchEvent(new Event("change", { bubbles: true }));
  }
  const type = (text) => {
    const field = $("section:not([hidden]) .chat textarea");
    Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      "value",
    ).set.call(field, text);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const finish = (error) =>
    window.webkit.messageHandlers.desktop.postMessage({ op: "finish", error });
  try {
    await wait(() => $(".status .ok"), "host");
    if (window.testPhase === "missing") {
      await wait(
        () =>
          document.querySelectorAll(".tab").length === 1 &&
          $(".tab.chosen button span")?.textContent === "B" &&
          $(".chat textarea:enabled")?.value === "Borrador de B" &&
          $(".toast")?.textContent.includes("Proyectos no disponibles"),
        "missing project",
      );
      await finish(null);
      return;
    }
    if (!window.goalTest && window.testPhase === "restart") {
      await wait(
        () =>
          document.querySelectorAll(".tab").length === 2 &&
          $(".tab button span")?.textContent === "B" &&
          $(".tab.chosen button span")?.textContent === "B" &&
          $("section:not([hidden]) .chat textarea:enabled")?.value ===
            "Borrador de B" &&
          $("section[hidden] .chat textarea:enabled")?.value ===
            "Borrador de A" &&
          $("section[hidden] .history [aria-current=true]")?.title ===
            "Conversación 1",
        "restart",
      );
      if ($(".turns") || $(".chooseHistory")) throw Error("consent restored");
      await finish(null);
      return;
    }
    const pref = (selector) => $(".preferences " + selector);
    const panel = async (name) => {
      pref('[data-pane="' + name + '"]:enabled').click();
      await wait(
        () => pref('[data-pane="' + name + '"][aria-pressed=true]'),
        name,
      );
    };
    const savePref = async () => {
      await wait(() => pref("button[type=submit]:enabled"), "guardar ajustes");
      pref("button[type=submit]").click();
      await wait(
        () =>
          pref(".prefActions [role=status]")?.textContent.includes("Guardado"),
        "persistir ajustes",
      );
    };
    const put = (name, value) => {
      const el = pref('[name="' + name + '"]');
      Object.getOwnPropertyDescriptor(
        Object.getPrototypeOf(el),
        "value",
      ).set.call(el, value);
      el.dispatchEvent(
        new Event(el.tagName === "SELECT" ? "change" : "input", {
          bubbles: true,
        }),
      );
    };
    if (window.goalTest && window.testPhase === "restart") {
      await wait(
        () => $(".goals")?.textContent.includes("Aplicado"),
        "Recuperar objetivo",
      );
      await wait(
        () => $('.clockMode[data-mode="auto"]'),
        "perfil de Reloj persistente",
      );
      const bridge = (args) =>
        window.webkit.messageHandlers.desktop.postMessage(args);
      const layout = await bridge({ op: "restore" });
      const thread = layout.projects.find(
        (p) => p.project === layout.active,
      ).thread;
      const chatOp = (action, data = {}) =>
        bridge({
          op: "chat",
          project: layout.active,
          operation: { thread, action, ...data },
        });
      for (const choice of ["local", "remote"]) {
        const info = await chatOp("info");
        await chatOp("draft", {
          revision: info.draft_revision,
          text: "Otra sesión " + choice,
          attachments: [],
        });
        type("Local " + choice);
        await wait(
          () => $("[data-draft=compare]:enabled"),
          "conflicto de borrador",
        );
        $("[data-draft=compare]").click();
        await wait(
          () =>
            $(".draftConflict pre")?.textContent === "Otra sesión " + choice,
          "comparar",
        );
        if ($(".composer textarea").value !== "Local " + choice)
          throw Error("texto perdido");
        $('[data-draft="' + choice + '"]').click();
        await wait(() => !$(".draftConflict"), "resolver borrador");
        await window.flushDrafts();
        const expected =
          choice === "remote" ? "Otra sesión remote" : "Local local";
        if (
          (await chatOp("info")).text !== expected ||
          $(".composer textarea").value !== expected
        )
          throw Error("resolución de borrador");
      }
      $(".configure").click();
      await wait(
        () =>
          pref("[name=preferred]")?.value === "codex" &&
          pref("[name=participate]")?.checked,
        "equipo guardado",
      );
      await panel("providers");
      if (pref("[name=model-opencode]").value !== "opencode/test-free")
        throw Error("modelo perdido");
      await panel("effort");
      if (!pref("[name=automatic]").checked) throw Error("esfuerzo perdido");
      await panel("usage");
      await wait(
        () =>
          pref(".usagePanel")?.textContent.includes("Autorizada") &&
          pref("[data-refresh=claude]:enabled"),
        "planificador activo",
      );
      await panel("agents");
      put("leader", "claude");
      pref("[value=codex][type=checkbox]").click();
      await savePref();
      pref('[aria-label="Cerrar ajustes"]').click();
      type("/goal Comprobar la reserva sin ejecutar el modelo");
      await wait(() => $(".send:enabled"), "objetivo con cuota");
      $(".send").click();
      await wait(() => $(".goals form"), "formulario de ahorro");
      if ($(".goals [name=model]").value !== "sonnet")
        throw Error("modelo Claude");
      $(".goals [name=files]").value = "src/lib.rs";
      const policy = $(".goals [name=quota]");
      policy.value = "saving";
      policy.dispatchEvent(new Event("change", { bubbles: true }));
      await wait(() => $(".goals [name=cost]"), "reserva por intento");
      $(".goals button[type=submit]").click();
      await wait(
        () =>
          $(".goals")?.textContent.includes("Esperando cuota") &&
          $(".goals")?.textContent.includes("Reserva protegida") &&
          $(".goals")?.textContent.includes("Próxima comprobación"),
        "cuota protegida",
      );
      $(".goals [data-action=cancel]").click();
      await wait(
        () => $(".goalTitle")?.textContent.includes("Cancelado"),
        "cancelación en espera",
      );
      $(".configure").click();
      await wait(() => pref("[name=leader]"), "equipo tras cancelar");
      await panel("usage");
      await wait(
        () => pref("[data-refresh=claude]:enabled"),
        "actualizar lectura",
      );
      pref("[data-refresh=claude]").click();
      await wait(
        () =>
          pref(".quotaAccount[data-stale=true]") &&
          pref("[data-refresh=claude]:enabled"),
        "lectura caducada",
      );
      pref(".instances summary").click();
      pref('[aria-label="Quitar Dos"]').click();
      await wait(
        () =>
          !pref('[aria-label="Quitar Dos"]') &&
          pref('[aria-label="Quitar Uno"]'),
        "quitar alias",
      );
      pref('[aria-label="Cerrar ajustes"]').click();
      const native = (data) =>
        window.webkit.messageHandlers.desktop.postMessage(data);
      const usage = (project) =>
        native({ op: "usage", project, operation: { action: "read" } });
      const a = (await native({ op: "restore" })).active;
      const first = await usage(a);
      if (
        !first.enabled ||
        !first.report.scheduler_enabled ||
        first.report.project_chat_turns.opencode !== 3
      )
        throw Error("cuota o envíos de A");
      $("#open").dataset.test = "B";
      $("#open").click();
      await wait(
        () => $("section:not([hidden]) .start:enabled"),
        "abrir B con planificador de A",
      );
      const b = (await native({ op: "restore" })).active;
      const second = await usage(b);
      const profile = await native({
        op: "computer",
        project: b,
        operation: { action: "profile" },
      });
      if (profile.mode !== "review") throw Error("B heredó Computer Use de A");
      if (
        a === b ||
        second.enabled ||
        second.report.scheduler_enabled ||
        Object.keys(second.report.project_chat_turns).length
      )
        throw Error("autorización o envíos de A heredados en B");
      return finish(null);
    }
    $("#open").click();
    await wait(() => $(".tree button") && $(".start:not(:disabled)"), "open");
    if (window.goalTest) {
      $(".start").click();
      await wait(() => $(".composer textarea:enabled"), "chat");
      for (const expected of [
        "Permiso denegado",
        "Ventana visible",
        "Permiso denegado",
      ]) {
        type("/computer");
        await wait(() => $(".send:enabled"), "ensayo local");
        $(".send").click();
        await wait(
          () => $(".bottom [role=status]")?.textContent.includes(expected),
          "Reloj · " + expected,
        );
      }
      type("/agents");
      await wait(() => $(".send:enabled"), "abrir ajustes");
      $(".send").click();
      await wait(() => $(".picker"), "selector de equipo");
      $(".projectTeam").click();
      await wait(() => pref("[name=leader]"), "equipo");
      pref("[name=mode][value=direct]").click();
      put("directAgent", "claude");
      put("primaryModel", "opus");
      put("nativeWorker", "sonnet");
      await savePref();
      pref('[aria-label="Cerrar ajustes"]').click();
      $(".configure").click();
      await wait(
        () =>
          pref("[name=primaryModel]")?.value === "opus" &&
          pref("[name=nativeWorker]")?.value === "sonnet",
        "roles de Claude",
      );
      pref("[name=mode][value=team]").click();
      pref("[value=codex][type=checkbox]").click();
      if (!pref("[role=alert]") || pref("button[type=submit]:enabled"))
        throw Error("equipo sin ejecutores");
      pref("[value=codex][type=checkbox]").click();
      pref("[name=participate]").click();
      put("preferred", "codex");
      await savePref();
      await panel("providers");
      if (!pref("[data-provider=codex]").innerText.includes("CLI detectada"))
        throw Error("sin CLI");
      put("model-opencode", "invalid");
      pref("button[type=submit]").click();
      await wait(() => pref(".prefActions [role=alert]"), "modelo inválido");
      put("model-opencode", "opencode/test-free");
      put("model-codex", "gpt-6-luna");
      put("model-claude", "sonnet,opus");
      put("model-api", "sonnet,fixed");
      await savePref();
      await panel("effort");
      pref("[name=automatic]").click();
      await savePref();
      pref('[aria-label="Cerrar ajustes"]').click();
      type("/usage");
      await wait(() => $(".send:enabled"), "comando de cuota");
      $(".send").click();
      await wait(() => pref("[name=source]:enabled"), "cuotas");
      put("source", "claude");
      for (const alias of ["Uno", "Dos"]) {
        if (!pref(".instances").open) pref(".instances summary").click();
        put("alias", alias);
        pref(".instances button[type=submit]").click();
        await wait(
          () => pref('[aria-label="Quitar ' + alias + '"]:enabled'),
          "registro " + alias,
        );
      }
      pref("[data-refresh=claude]").click();
      await wait(
        () =>
          pref("[data-minutes='300']")?.textContent.includes("17 %") &&
          pref("[data-minutes='10080']")?.textContent.includes("65 %") &&
          pref(".scheduler:enabled"),
        "ventanas",
      );
      if (
        document.querySelectorAll(".quotaAccount").length !== 1 ||
        pref(".quotaAccount").dataset.stale !== "false"
      )
        throw Error("cuota duplicada o caducada");
      pref(".scheduler").click();
      await wait(
        () => pref(".pendingQuota") && pref(".scheduler:enabled"),
        "autorizar cuotas",
      );
      pref('[aria-label="Cerrar ajustes"]').click();
      type("/desconocido");
      await wait(() => $(".send:enabled"), "comando");
      $(".send").click();
      await wait(() => $(".bottom [role=status]"), "rechazar comando");
      type("/go");
      await wait(() => $(".slashes button"), "sugerencias");
      $(".slashes button").click();
      type("/model");
      await wait(() => $(".send:enabled"), "selector");
      $(".send").click();
      await wait(() => $("[data-model=direct]"), "selector directo");
      if (document.querySelectorAll("[data-model=direct] option").length !== 7)
        throw Error("catálogo duplicado");
      const names = Array.from(
        $("[data-model=direct]").options,
        (o) => o.value,
      );
      if (new Set(names).size !== names.length || !names.includes("sonnet"))
        throw Error("modelos duplicados");
      selectRole("model", "direct", "test-free");
      await wait(() => $("[data-level=direct]"), "esfuerzo del eco");
      selectRole("level", "direct", "low");
      $(".pickerDone").click();
      type("Eco de aceptación");
      await wait(
        () =>
          $(".send:enabled") &&
          $(".pickSummary").textContent.includes("test-free"),
        "destino del eco",
      );
      $(".composer textarea").dispatchEvent(
        new KeyboardEvent("keydown", {
          key: "Enter",
          bubbles: true,
          cancelable: true,
        }),
      );
      await wait(
        () =>
          $(".answer")?.textContent.includes("Eco verificado") &&
          $(".send:disabled") &&
          $(".composer textarea").value === "",
        "eco de una sola llamada",
      );
      async function clockMode(mode) {
        await wait(() => $(".clockMode:enabled"), "selector de permisos");
        $(".clockMode").click();
        const option = '[data-clock="' + mode + '"]';
        await wait(() => $(option), "opción " + mode);
        $(option).click();
        await wait(
          () => $('.clockMode[data-mode="' + mode + '"]:enabled'),
          "perfil " + mode,
        );
      }
      type("/computer comprobar Reloj");
      await wait(() => $(".send:enabled"), "propuesta supervisada");
      $(".send").click();
      await wait(
        () => $(".clockCard")?.textContent.includes("Permiso denegado"),
        "denegación al agente",
      );
      await clockMode("off");
      type("/computer");
      await wait(() => $(".send:enabled"), "prueba bloqueada");
      $(".send").click();
      await wait(
        () => $(".bottom [role=status]")?.textContent.includes("desactivado"),
        "sin permiso",
      );
      await clockMode("auto");
      for (const check of [
        "Permiso denegado",
        "Original 01:5 · Corrección 01:05 · Fallo reproducido y corrección verificada",
      ]) {
        type("/clock");
        await wait(() => $(".send:enabled"), "prueba de interacción");
        $(".send").click();
        await wait(
          () =>
            $(".composer textarea").value === "" &&
            $(".clockCard")?.textContent.includes(check) &&
            $(".clockMode:enabled"),
          "D-002 " + check,
        );
      }
      for (const [command, expected] of [
        ["/clock-format", "Permiso denegado"],
        ["/clock-format", "12 h → 24 h → 12 h · Restauración verificada"],
        ["/clock-format restore", "No hay restauración pendiente"],
        ["/clock-format 24", "Formato guardado · 24 h verificado al reabrir"],
        ["/clock-format 24", "Sin cambios · 24 h"],
      ]) {
        type(command);
        await wait(() => $(".send:enabled"), "preparar " + command);
        $(".send").click();
        await wait(
          () =>
            $(".composer textarea").value === "" &&
            $(".clockMode:enabled") &&
            $(".clockCard")?.textContent.includes(expected),
          "D-002/D-003 " + expected,
        );
      }
      type("/computer comprobar Reloj");
      await wait(() => $(".send:enabled"), "prueba automática");
      $(".send").click();
      await wait(
        () => $(".clockCard")?.textContent.includes("Ventana visible"),
        "solicitud del agente",
      );
      await wait(() => $(".pickSummary:enabled"), "fin del turno de Reloj");
      $(".pickSummary").click();
      await wait(() => $("[data-model=direct]"), "volver al selector");
      selectRole("model", "direct", "sonnet");
      await wait(
        () => $("[data-route=direct]")?.value === "-1",
        "resolver conexión",
      );
      type("Conexión sin resolver");
      await wait(
        () =>
          $(".send:disabled") && $("[data-route=direct]").options.length === 3,
        "bloqueo de conexión ambigua",
      );
      const route = $("[data-route=direct]");
      selectRole(
        "route",
        "direct",
        Array.from(route.options).find((o) =>
          o.textContent.startsWith("Claude Code"),
        ).value,
      );
      await wait(() => $("[data-level=direct]"), "nivel de Claude");
      selectRole("level", "direct", "high");
      selectRole("model", "direct", "fixed");
      await wait(
        () =>
          !$("[data-level=direct]") &&
          $(".picker").textContent.includes("Esfuerzo fijo"),
        "esfuerzo fijo",
      );
      selectRole("model", "direct", "opus");
      await wait(() => $("[data-level=direct]"), "nivel directo");
      selectRole("level", "direct", "low");
      $(".picker .pickBar button:nth-child(2)").click();
      await wait(() => $("[data-level=review]"), "niveles del equipo");
      if (
        !$("[data-model=worker] option") ||
        !Array.from($("[data-model=worker]").options).some(
          (o) => o.value === "test-free",
        )
      )
        throw Error("participación");
      selectRole("model", "lead", "gpt-6-luna");
      await wait(
        () => $("[data-model=lead]").value === "gpt-6-luna",
        "rotar coordinador",
      );
      selectRole("model", "lead", "test-free");
      selectRole("level", "lead", "low");
      selectRole("level", "worker", "medium");
      selectRole("level", "review", "high");
      $(".picker .pickBar button").click();
      await wait(
        () => $("[data-level=direct]")?.value === "low",
        "conservar directo",
      );
      $(".picker .pickBar button:nth-child(2)").click();
      await wait(
        () => $("[data-level=review]")?.value === "high",
        "conservar equipo",
      );
      const summary = $(".pickSummary");
      if (summary.textContent !== "Equipo · test-free +2" ||
          !summary.title.includes("Coordina · test-free") ||
          !summary.title.includes("Ejecuta · gpt-6-luna") ||
          !summary.title.includes("Revisa · test-free"))
        throw Error("resumen del equipo incompleto");
      type("Corrige el valor");
      await wait(() => $(".send:enabled"), "equipo preparado");
      const send = $(".send").getBoundingClientRect();
      if (
        send.bottom > innerHeight ||
        send.right > innerWidth ||
        $(".picker").getBoundingClientRect().top < 0
      )
        throw Error("selector fuera de ventana");
      $(".pickerDone").click();
      await wait(
        () =>
          !$(".picker") && $(".composer textarea").value === "Corrige el valor",
        "plegar sin perder texto",
      );
      type("/goal Corrige el valor");
      await wait(() => $(".send:enabled"), "objetivo");
      $(".send").click();
      await wait(() => $(".goals form"), "formulario");
      if (
        $(".goals [name=worker]").value !== "codex" ||
        $(".goals [name=planner]").value !== "opencode/test-free" ||
        $(".goals [name=model]").value !== "gpt-6-luna"
      )
        throw Error("equipo del objetivo");
      $(".goals [name=files]").value =
        "src/lib.rs\ntest:tests/value.rs\n+tests/extra.rs";
      $(".goals [name=context]").value = "src/contract.rs";
      $(".goals [name=parallel]").value = "2";
      $(".goals [name=delegation]").value = "propose";
      $(".goals button[type=submit]").click();
      await wait(() => $('.goals [data-action=continue]:enabled'), "pausa tras el plan");
      if (!$(".goals ol")?.textContent.includes("tests/extra.rs") ||
          !$(".goals ol").textContent.includes("depende de 1"))
        throw Error("faltan dependencias en la propuesta");
      $('.goals [data-action=continue]').click();
      for (const action of ["show", "approve", "apply"]) {
        const selector = ".goals [data-action=" + action + "]:enabled";
        await wait(() => $(selector), action);
        if (action === "show" && !$(".goals").textContent.includes("Sin datos de consumo"))
          throw Error("un objetivo manual no debe aparentar consumo cero");
        if (action === "show" && (await window.prepareQuit()))
          throw Error("cierre con objetivo pendiente");
        if (action === "apply") {
          $('.tree [title="src"]').click();
          await wait(() => $('.tree [title="src/lib.rs"]'), "abrir fuente");
          $('.tree [title="src/lib.rs"]').click();
          await wait(
            () => $(".cm-content")?.textContent.includes("{ 1 }"),
            "editor original",
          );
          if (window.dirtyTest) {
            $(".cm-content").focus();
            if (!document.execCommand("insertText", false, "// local "))
              throw Error("edición local");
            await wait(() => $(".modified"), "cambio pendiente");
          }
          $(".switch button:last-child").click();
          await wait(
            () => $(".gitRef")?.textContent.includes("feature"),
            "rama enlazada",
          );
        }
        $(selector).click();
        await new Promise((r) => setTimeout(r, 150));
      }
      await wait(
        () => $(".goals")?.textContent.includes("Aplicado"),
        "aplicado",
      );
      if (window.dirtyTest) {
        await wait(
          () =>
            $(".fileNotice")?.textContent.includes("Conservamos tu edición"),
          "aviso de cambios locales",
        );
        if (
          !$(".cm-content").textContent.includes("// local ") ||
          !$(".modified")
        )
          throw Error("edición perdida");
      } else {
        await wait(
          () =>
            /value\(\) -> u8\s*\{\s*3\s*\}/.test(
              $(".cm-content")?.textContent ?? "",
            ),
          "editor sincronizado",
        );
      }
      await wait(
        () =>
          $('.gitRow [title="tests/extra.rs"]') &&
          $('.gitRow [title="src/lib.rs"]'),
        "Git sincronizado",
      );
      if (!window.dirtyTest) {
        $(".back").click();
        await wait(() => !$(".cm-content"), "volver al chat");
      }
      return finish(null);
    }
    const insert = (value) => {
      $(".cm-content").focus();
      if (!document.execCommand("insertText", false, value))
        throw Error("typing");
    };
    const clean = () =>
      $(".saveFile:disabled") && !$(".modified") && !$(".unsavedDot");
    const closeEditor = async () => {
      $(".back").click();
      await wait(() => !$(".code"), "back");
    };
    const read = async (path) => {
      const project = await window.webkit.messageHandlers.desktop.postMessage({
        op: "restore",
      });
      const file = (operation) =>
        window.webkit.messageHandlers.desktop.postMessage({
          op: "files",
          project: project.active,
          operation: { path, ...operation },
        });
      return { file, ...(await file({ action: "read" })) };
    };
    const active = (s) => $("section:not([hidden]) " + s);
    const output = () => active(".xterm-rows")?.textContent ?? "";
    const command = (text) => {
      const event = new Event("paste", { bubbles: true, cancelable: true });
      Object.defineProperty(event, "clipboardData", {
        value: { getData: () => text + "\r" },
      });
      active(".xterm-helper-textarea").dispatchEvent(event);
    };
    const startShell = async () => {
      active(".terminalToggle").click();
      await wait(
        () => active(".ptyBar button:enabled") && output().trim().length > 0,
        "PTY",
      );
    };
    await startShell();
    command('mark=alpha; echo "SHELL-$mark"; pwd; stty size');
    await wait(
      () => output().includes("SHELL-alpha") && output().includes("/A"),
      "terminal A",
    );
    const rows = active(".xterm-rows").children.length;
    command('echo "ROWS-$(stty size)"');
    await wait(() => output().includes("ROWS-" + rows + " "), "PTY size");
    command("sleep 30");
    await new Promise((resolve) => setTimeout(resolve, 300));
    active("button[title^=Interrumpir]").click();
    command('echo "AFTER-$mark"');
    await wait(() => output().includes("AFTER-alpha"), "Ctrl+C");
    active("button[title=Procesos]").click();
    await wait(
      () => active(".ptyJobs")?.textContent.includes("PID"),
      "processes",
    );
    active("button[title=Procesos]").click();
    active(".terminalToggle").click();
    $(".tree button[title='README.md']").click();
    await wait(() => $(".cm-content")?.textContent === "A", "file");
    if (getComputedStyle($(".cm-scroller")).overflowY !== "auto")
      throw Error("CodeMirror styles");
    $("button[title^='Buscar']").click();
    await wait(() => $(".cm-search"), "find");
    $(".cm-search button[name=close]").click();
    insert("uno ");
    await wait(() => $(".saveFile:enabled") && $(".unsavedDot"), "edit");
    if (await window.prepareQuit()) throw Error("quit with pending edits");
    $(".tab button+button").click();
    await wait(() => $(".cm-content")?.textContent === "uno A", "cancel close");
    $("button[title='Deshacer']").click();
    await wait(clean, "undo");
    $("button[title='Rehacer']").click();
    await wait(() => $(".saveFile:enabled"), "redo");
    window.dispatchEvent(
      new KeyboardEvent("keydown", { key: "s", metaKey: true }),
    );
    await wait(clean, "save");
    const disk = await read("README.md");
    if (disk.text !== "uno A") throw Error("saved content");
    insert("dos ");
    await wait(() => $(".saveFile:enabled"), "edit again");
    await disk.file({
      action: "save",
      revision: disk.revision,
      text: "A externo",
    });
    $(".saveFile").click();
    await wait(
      () => $(".fileNotice")?.textContent.includes("cambió en disco"),
      "conflict",
    );
    if (
      !$(".cm-content").textContent.includes("dos") ||
      (await disk.file({ action: "read" })).text !== "A externo"
    )
      throw Error("lost edit");
    $("button[title='Deshacer']").click();
    await wait(clean, "undo conflict");
    $("button[title='Recargar desde disco']").click();
    await wait(() => $(".cm-content")?.textContent === "A externo", "reload");
    $("button[title='Mostrar en Finder']").click();
    $("button[title='Abrir con otra aplicación…']").click();
    $(".moreFile").click();
    await wait(() => $(".fileMenu"), "menu");
    $(".fileMenu button").click();
    await closeEditor();
    $(".tree button[title='z-large.txt']").click();
    await wait(
      () => $(".cm-content")?.textContent.startsWith("A🐐") && $(".pager"),
      "large",
    );
    for (let i = 0; i < 4; i++) {
      $(".pager button:last-child").click();
      await wait(
        () => $(".pager span")?.textContent === i + 2 + " / 5",
        "page",
      );
    }
    if (!$(".pager button:last-child").disabled) throw Error("last page");
    $(".pager button").click();
    await wait(() => $(".pager span")?.textContent === "4 / 5", "previous");
    insert("x");
    await wait(() => $(".saveFile:enabled"), "oversize");
    $(".saveFile").click();
    await wait(
      () => $(".fileNotice")?.textContent.includes("128 KiB"),
      "limit",
    );
    $("button[title='Deshacer']").click();
    await wait(clean, "undo oversize");
    $(".pager button:last-child").click();
    await wait(() => $(".pager span")?.textContent === "5 / 5", "end");
    document.execCommand("delete");
    await wait(() => $(".saveFile:enabled"), "delete");
    insert("🦀");
    await wait(() => $(".cm-content").textContent.includes("🦀"), "insert");
    $(".saveFile").click();
    await wait(clean, "save paged");
    const large = await read("z-large.txt");
    if (large.text !== "A" + "🐐".repeat(32766) + "🦀FIN")
      throw Error("large content");
    await closeEditor();
    if ($("[role=alert]")) throw Error($("[role=alert]").textContent);
    $(".switch button:last-child").click();
    await wait(() => $(".gitRow button")?.title === "README.md", "git status");
    $(".gitRow button").click();
    await wait(() => $("pre")?.textContent.includes("+A"), "git diff");
    $("header .back").click();
    if (window.gitTest) {
      const click = async (selector) => {
        await wait(() => $(selector + ":enabled"), selector);
        $(selector).click();
      };
      const done = async (expected) =>
        await wait(
          () => $(".gitPanel [role=status]")?.textContent.startsWith(expected),
          expected,
        );
      await click(".stage[title='Preparar README.md']");
      await done("Cambio preparado");
      await click(".unstage");
      await done("Cambio retirado");
      await click(".stage[title='Preparar README.md']");
      await done("Cambio preparado");
      const message = $(".gitPanel textarea");
      const fill = (value) => {
        Object.getOwnPropertyDescriptor(
          HTMLTextAreaElement.prototype,
          "value",
        ).set.call(message, value);
        message.dispatchEvent(new Event("input", { bubbles: true }));
      };
      fill("cancel");
      await click(".commit");
      await done("Operación cancelada");
      if (message.value !== "cancel" || !$(".unstage"))
        throw Error("cancel mutated index");
      fill("Daedalus smoke");
      await click(".commit");
      await done("Commit creado");
      if (message.value) throw Error("commit message");
      await click(".publish");
      await done("Publicado en origin");
      const changeReadme = async (text) => {
        const file = await read("README.md");
        await file.file({ action: "save", revision: file.revision, text });
        $(".switch button:last-child").click();
      };
      await changeReadme("cancelar prueba\n".repeat(1500) + "fin del diff");
      await click(".discard");
      await done("Operación cancelada");
      if (!(await read("README.md")).text.endsWith("fin del diff"))
        throw Error("cancel discard");
      await changeReadme("descartar prueba");
      $(".switch button").click();
      await click(".tree button[title='README.md']");
      await wait(
        () => $(".cm-content")?.textContent === "descartar prueba",
        "modified file",
      );
      insert("edición ");
      await wait(() => $(".saveFile:enabled"), "pending edit");
      $(".switch button:last-child").click();
      await wait(
        () => $(".discard:disabled") && $(".stage:disabled"),
        "dirty guard",
      );
      $("button[title='Deshacer']").click();
      await wait(clean, "undo pending");
      await click(".discard");
      await done("Cambios descartados");
      await wait(
        () => !$(".discard") && $(".cm-content")?.textContent === "A externo",
        "restored editor and git status",
      );
      if ((await read("README.md")).text !== "A externo")
        throw Error("discard disk");
      await closeEditor();
    }
    $(".switch button").click();
    $(".start").click();
    await wait(() => $(".chat textarea:enabled"), "create");
    type("Borrador de prueba");
    $(".pickSummary").click();
    await wait(() => $("[data-model=direct]"), "selector sin equipo");
    $(".picker .pickBar button:nth-child(2)").click();
    await wait(() => $(".pickSummary").textContent === "Equipo · Configurar", "sin roles ficticios");
    $(".picker .pickBar button").click();
    await wait(() => $(".pickSummary").textContent === "Directo · Ensayo local", "modo directo");
    $(".pickerDone").click();
    if ($(".composer textarea").value !== "Borrador de prueba")
      throw Error("cambio de modo perdió el texto");
    type("Prueba local");
    await wait(() => $(".send:enabled"), "composer");
    $(".send").click();
    await wait(
      () =>
        $(".answer")?.textContent.includes("Prueba local") &&
        $(".send:disabled"),
      "reply",
    );
    type("Borrador de A");
    await window.flushDrafts();
    $(".configure").click();
    await wait(() => pref("[name=leader]"), "equipo A");
    await panel("providers");
    put("model-opencode", "opencode-go/test");
    await savePref();
    pref('[aria-label="Cerrar ajustes"]').click();
    $(".pickSummary").click();
    await wait(() => $("[data-model=direct]"), "selector directo");
    selectRole("model", "direct", "test");
    await wait(() => $(".chooseHistory"), "history");
    selectRole("level", "direct", "auto");
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await wait(
      () => !$(".picker") && $(".pickSummary").textContent.includes("test"),
      "plegado",
    );
    if ($(".composer textarea").value !== "Borrador de A")
      throw Error("borrador perdido");
    await wait(() => $(".send:enabled"), "model");
    const press = (shiftKey) =>
      $(".composer textarea").dispatchEvent(
        new KeyboardEvent("keydown", {
          key: "Enter",
          bubbles: true,
          cancelable: true,
          shiftKey,
        }),
      );
    if (!press(true) || press(false)) throw Error("Enter / Mayús+Enter");
    await new Promise((resolve) => setTimeout(resolve, 200));
    await wait(() => $(".send:enabled"), "direct");
    $(".chooseHistory").click();
    await wait(() => $(".strictChat"), "strict mode");
    $(".strictChat").click();
    await wait(
      () => $(".strictChat:checked") && $(".send:enabled"),
      "strict persisted",
    );
    $(".send").click();
    await new Promise((resolve) => setTimeout(resolve, 200));
    await wait(() => $(".strictChat:enabled"), "strict cancelled");
    $(".strictChat").click();
    await wait(() => $(".strictChat:enabled:not(:checked)"), "reset strict");
    $(".turns input[type=checkbox]:not(.strictChat)").click();
    await wait(
      () => $(".chooseHistory").textContent.includes("1"),
      "selection",
    );
    const contextFiles = $(".contextFields textarea");
    Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      "value",
    ).set.call(contextFiles, "README.md");
    contextFiles.dispatchEvent(new Event("input", { bubbles: true }));
    await wait(() => $(".chooseHistory").textContent.includes("2"), "files");
    $(".send").click();
    await new Promise((resolve) => setTimeout(resolve, 300));
    await wait(
      () =>
        $(".send:enabled") &&
        !$(".bottom [role=alert]") &&
        $(".composer textarea").value === "Borrador de A",
      "cancel preview",
    );
    $(".chooseHistory").click();
    $(".tree button[title='sample.rs']").click();
    await wait(
      () => $(".fileStatus")?.textContent.includes("Mixto · Rust"),
      "rust",
    );
    insert("// demo");
    await wait(() => $(".saveFile:enabled"), "pending");
    $("#open").dataset.test = "B";
    $("#open").click();
    await wait(
      () =>
        document.querySelectorAll(".tab").length === 2 &&
        $("section:not([hidden]) .tree button"),
      "B",
    );
    if ($("section:not([hidden]) .history button")) throw Error("isolation");
    if ($("section:not([hidden]) .cm-content")) throw Error("editor leak");
    await startShell();
    command('mark=beta; echo "SHELL-$mark"; pwd');
    await wait(
      () => output().includes("SHELL-beta") && output().includes("/B"),
      "terminal B",
    );
    if (output().includes("SHELL-alpha")) throw Error("PTY crossed");
    command("exit 7");
    await wait(
      () => active(".pty [role=status]")?.textContent.includes("Salida · 7"),
      "exit",
    );
    active("button[title='Cerrar terminal']").click();
    await wait(() => !active(".pty"), "closed B");
    $(".tab button").click();
    await wait(
      () =>
        $("section:not([hidden]) .cm-content")?.textContent.startsWith(
          "// demo",
        ),
      "tab state",
    );
    active(".terminalToggle").click();
    await wait(() => active(".pty:not([hidden])"), "restore PTY");
    command('echo "RESTORED-$mark"');
    await wait(
      () => output().includes("RESTORED-alpha"),
      "PTY across files, Git and B",
    );
    active("button[title='Cerrar terminal']").click();
    await wait(() => !active(".pty"), "closed A");
    await startShell();
    command('echo "NEW-${mark:-empty}"');
    await wait(() => output().includes("NEW-empty"), "fresh shell");
    active(".terminalToggle").click();
    $(".saveFile").click();
    await wait(clean, "save mixed");
    if (
      (await read("sample.rs")).text !==
      '\uFEFF// demofn main() {\r\n    println!("Daedalus");\n}\r\n'
    )
      throw Error("BOM or EOL");
    await closeEditor();
    if ($(".chat textarea").value !== "Borrador de A")
      throw Error("draft after edit");
    document.querySelectorAll(".tab")[1].querySelector("button").click();
    await wait(() => $("section:not([hidden]) .start:enabled"), "B again");
    $(".tab button+button").click();
    await wait(() => document.querySelectorAll(".tab").length === 1, "close");
    $("#open").dataset.test = "A";
    $("#open").click();
    await wait(
      () =>
        $(".chat textarea")?.value === "Borrador de A" &&
        $(".answer")?.textContent.includes("Prueba local"),
      "restore",
    );
    $("section:not([hidden]) .new").click();
    await wait(
      () =>
        $("section:not([hidden]) header strong").textContent ===
          "Conversación 2" && $(".chat textarea:enabled"),
      "second",
    );
    const hit = async (sel) => {
      await wait(() => active(sel + ":enabled"), sel);
      active(sel).click();
    };
    const options = () =>
      hit(".threadMenu[title='Opciones de Conversación 2']");
    type("Borrador archivado");
    await window.flushDrafts();
    await options();
    await hit(".archiveThread");
    await wait(
      () => active(".archivedNote")?.textContent.includes("Borrador archivado"),
      "archive read-only",
    );
    await hit(".archiveFilter");
    await wait(
      () => !active(".threadMenu[title='Opciones de Conversación 2']"),
      "hidden from recent",
    );
    await hit(".archiveFilter");
    await options();
    await hit(".archiveThread");
    await wait(
      () =>
        active(".composer textarea:enabled")?.value === "Borrador archivado",
      "restore draft",
    );
    await hit("button[title='Memoria del proyecto']");
    await hit(".addDecision");
    for (const [name, value] of [
      ["source", "Daedalus"],
      ["relation", "usa"],
      ["target", "Legion"],
    ]) {
      const input = active(".decisionForm input[name=" + name + "]");
      Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        "value",
      ).set.call(input, value);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    }
    await hit(".decisionForm .primary");
    await wait(
      () => active(".decision")?.textContent.includes("Legion"),
      "decision",
    );
    await hit(".memoryFoot button");
    await options();
    await hit(".removeThread");
    await wait(() => active(".decision input:checked"), "keep confirmed");
    await hit(".memoryFoot button");
    if (active(".composer textarea")?.value !== "Borrador archivado")
      throw Error("cancel deletion");
    await options();
    await hit(".removeThread");
    await hit(".confirmDelete");
    await wait(
      () =>
        !active(".memoryDialog") &&
        !active(".threadMenu[title='Opciones de Conversación 2']"),
      "delete",
    );
    await hit("button[title='Memoria del proyecto']");
    await wait(
      () => active(".decision")?.textContent.includes("Legion"),
      "retained decision",
    );
    await hit(".memoryFoot button");
    $(".history button[title='Conversación 1']").click();
    await wait(() => $(".chat textarea")?.value === "Borrador de A", "first");
    $(".tab button").click();
    await wait(() => $("section:not([hidden]) .start:enabled"), "B ready");
    $("section:not([hidden]) .start").click();
    await wait(
      () => $("section:not([hidden]) .chat textarea:enabled"),
      "B chat",
    );
    active(".configure").click();
    await wait(() => pref("[name=leader]"), "equipo B");
    await panel("providers");
    if (pref("[name=model-opencode]").value)
      throw Error("modelo compartido entre proyectos");
    pref('[aria-label="Cerrar ajustes"]').click();
    type("Borrador de B");
    await window.flushDrafts();
    await finish(null);
  } catch (e) {
    await finish(String(e));
  }
})();
