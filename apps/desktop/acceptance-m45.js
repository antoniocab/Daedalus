// Runs in a temporary signed copy, with --smoke and no external models.
void (async () => {
  const native = (data) =>
    window.webkit.messageHandlers.desktop.postMessage(data);
  const $ = (s) => document.querySelector(s);
  const active = (s) => $("section:not([hidden]) " + s);
  const wait = async (test, label) => {
    for (let i = 0; i < 160; i++) {
      const result = test();
      if (result) return result;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    throw Error(label);
  };
  const chat = () => wait(() => active(".composer textarea:enabled"), "chat");
  async function send(text) {
    const field = await chat();
    Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      "value",
    ).set.call(field, text);
    field.dispatchEvent(new Event("input", { bubbles: true }));
    (await wait(() => active(".send:enabled"), "enviar")).click();
  }
  async function denied(project, thread) {
    try {
      await native({
        op: "computer",
        project,
        operation: { action: "observe_clock", thread },
      });
    } catch (e) {
      if (!String(e).includes("Selecciona el chat activo")) throw e;
      return;
    }
    throw Error("Solicitud inactiva aceptada");
  }
  try {
    await wait(() => $(".status .ok"), "host");
    if (window.testPhase === "first") {
      $("#open").click();
      (await wait(() => active(".start:enabled"), "proyecto A")).click();
      await chat();
      const a = (await native({ op: "restore" })).projects[0];
      $(".tab.chosen button+button").click();
      await wait(() => $(".home"), "cerrar A");
      $("#open").click();
      await chat();
      const again = (await native({ op: "restore" })).projects[0];
      if (!a.thread || again.project !== a.project || again.thread !== a.thread)
        throw Error(
          "M4.5 · El hilo visible al reabrir A no coincide con la selección del puente",
        );
      try {
        await native({
          op: "chat",
          project: a.project,
          operation: {
            action: "send_provider",
            thread: a.thread,
            key: crypto.randomUUID(),
            target: { provider: "codex", model: "test" },
            text: "/computer comprobar Reloj",
            history: false,
            paths: ["README.md"],
            selected: [],
            recall: "",
          },
        });
        throw Error("El puente aceptó contexto adicional en /computer");
      } catch (e) {
        if (!String(e).includes("sin contexto adicional")) throw e;
      }
      await denied(a.project, crypto.randomUUID());
      const archive = (archived) =>
        native({
          op: "chat",
          project: a.project,
          operation: { action: "archive", thread: a.thread, archived },
        });
      await archive(true);
      await denied(a.project, a.thread);
      await archive(false);
      await send("/computer");
      await wait(
        () =>
          active(".bottom [role=status]")?.textContent.includes(
            "Permiso denegado",
          ),
        "denegación",
      );
      await send("Sigue operativo");
      await wait(
        () => active(".conversation")?.textContent.includes("Respondiendo"),
        "chat en curso",
      );
      if (await window.prepareQuit()) throw Error("cierre con chat en curso");
      await wait(
        () => active(".answer")?.textContent.includes("Sigue operativo"),
        "chat tras denegación",
      );
      $("#open").dataset.test = "B";
      $("#open").click();
      (await wait(() => active(".start:enabled"), "proyecto B")).click();
      await chat();
      await denied(a.project, a.thread);
      const b = (await native({ op: "restore" })).projects.find(
        (p) => p.project !== a.project,
      );
      await denied(b.project, a.thread);
    } else {
      await chat();
      const warning =
        window.testPhase === "restart"
          ? "Restauración pendiente"
          : "No se pudo leer";
      await wait(
        () => active(".clockCard")?.textContent.includes(warning),
        warning,
      );
      if (window.testPhase === "restart") {
        if (
          active(".row.user")?.textContent !== "Turno largo" ||
          active(".answer")?.textContent !== "ñ".repeat(520)
        )
          throw Error("Turno incompleto tras reinicio");
        const remove = () =>
          Array.from(active(".bottom").querySelectorAll("button")).find(
            (b) => b.textContent === "Quitar adjuntos",
          );
        (await wait(remove, "adjunto del borrador")).click();
        await wait(() => !remove(), "retirar adjuntos");
        if ((await chat()).value !== "Borrador CLI")
          throw Error("Se perdió el texto al retirar adjuntos");
      }
      if (window.testPhase === "missing") {
        await send("/clock-format");
        await wait(
          () =>
            active(".clockCard[role=status]")?.textContent.includes(
              "No se pudo leer",
            ),
          "perfil ilegible localizado",
        );
        if (active(".bottom [role=alert]"))
          throw Error("Reconectar no repara el perfil");
      }
      const marker = "Chat disponible " + window.testPhase;
      await send(marker);
      await wait(
        () =>
          Array.from(active(".conversation").querySelectorAll(".answer")).some(
            (row) => row.textContent.includes(marker),
          ),
        "chat tras reinicio",
      );
      $(".tab button").click();
      await wait(
        () => active(".answer")?.textContent.includes("Sigue operativo"),
        "volver a A",
      );
      if (active(".clockCard")) throw Error("Aviso de B heredado por A");
      document
        .querySelectorAll(".tab button span")[1]
        .closest("button")
        .click();
      await wait(
        () => active(".clockCard")?.textContent.includes(warning),
        "volver a B",
      );
      const state = await native({ op: "restore" });
      if (state.active !== state.projects[1].project)
        throw Error("Foco de B sin guardar");
    }
    await native({ op: "finish" });
  } catch (e) {
    await native({ op: "finish", error: String(e) });
  }
})();
