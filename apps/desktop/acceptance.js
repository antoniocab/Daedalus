// Runs only inside the disposable copy created by test-lifecycle.sh.
void (async () => {
  const bridge = (data) =>
    window.webkit.messageHandlers.desktop.postMessage(data);
  const $ = (sel) => document.querySelector(sel);
  const active = (sel) => $("section:not([hidden]) " + sel);
  const wait = async (test, label) => {
    for (let i = 0; i < 180; i++) {
      const result = test();
      if (result) return result;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    throw Error(label + " · " + document.body.innerText.slice(0, 480));
  };
  const click = async (sel) =>
    (await wait(() => active(sel + ":enabled"), sel)).click();
  const call = (project, op, operation) => bridge({ project, op, operation });
  const assert = (ok, label) => {
    if (!ok) throw Error(label);
  };
  const tabs = () => bridge({ op: "restore" });
  const options = () =>
    click(".threadMenu[title='Opciones de Conversación 2']");
  const book = (project, thread) =>
    call(project, "memory", { action: "notebook", thread });
  const info = (project, thread) =>
    call(project, "chat", { action: "info", thread });
  const path = "README.md";
  async function returnToB() {
    Array.from(document.querySelectorAll(".tab button span"))
      .find((n) => n.textContent === "B")
      .closest("button")
      .click();
    await wait(
      () => $(".tab.chosen button span")?.textContent === "B",
      "volver a B",
    );
    await tabs();
  }
  try {
    await wait(() => $(".status .ok"), "host");
    if (window.testPhase === "first") {
      $("#open").click();
      await click(".start");
      await wait(() => active(".composer textarea:enabled"), "chat A");
      const a = (await tabs()).active;
      const chat = await call(a, "chat", { action: "next", archived: false });
      const before = await info(a, chat.thread);
      let rejected = false;
      try {
        await call(a, "chat", {
          action: "send_provider",
          thread: chat.thread,
          key: crypto.randomUUID(),
          target: {
            provider: "opencode",
            model: "opencode/test-free",
            effort: "low",
          },
          text: "M395 adjunto",
          history: false,
          paths: ["sample.rs"],
          recall: "",
          selected: [],
        });
      } catch (error) {
        rejected = String(error).includes("adjunto cambió");
      }
      assert(
        rejected && (await info(a, chat.thread)).last_seq === before.last_seq,
        "adjunto modificado durante la revisión",
      );
      const file = async (text) => {
        const current = await call(a, "files", { action: "read", path });
        if (text === undefined) return current.text;
        await call(a, "files", {
          action: "save",
          path,
          revision: current.revision,
          text,
        });
        await click(".switch button:last-child");
      };
      const git = async (sel, result) => {
        await click(sel);
        await wait(
          () =>
            active(".gitPanel [role=status]")?.textContent.startsWith(result),
          result,
        );
      };
      await file("A externo");
      await git(".stage[title='Preparar README.md']", "Cambio preparado");
      await file("cancelar");
      await git(".discard", "Operación cancelada");
      assert((await file()) === "cancelar", "cancelar modificó el archivo");
      await file("cambio concurrente");
      await git(".discard", "El repositorio cambió");
      assert(
        (await file()) === "versión posterior",
        "se perdió la edición concurrente",
      );
      await file("descartar prueba");
      await git(".discard", "Cambios descartados");
      await wait(
        () => !active(".discard") && active(".unstage"),
        "índice todavía preparado",
      );
      assert((await file()) === "A externo", "no se restauró el índice");

      await click(".new");
      await wait(
        () =>
          active("header strong")?.textContent === "Conversación 2" &&
          active(".composer textarea:enabled"),
        "segundo hilo",
      );
      const thread = async (after) =>
        await call(a, "chat", { action: "next", archived: false, after });
      const first = await thread();
      const second = await thread(first.thread);
      assert(new Set([first.title, second.title]).size === 2, "dos hilos");
      for (const t of [first, second]) {
        const { draft_revision } = await info(a, t.thread);
        await call(a, "chat", {
          action: "draft",
          thread: t.thread,
          revision: draft_revision,
          text: "Borrador " + t.title,
          attachments: [path],
        });
        const decide = (target, pending = false) =>
          call(a, "memory", {
            action: "decide",
            thread: t.thread,
            source: "Diseño",
            relation: "elige",
            target,
            pending,
          });
        await decide("Compartida");
        if (t.title === "Conversación 2") {
          await decide("Conservar");
          await decide("Descartar");
          await decide("Pendiente", true);
        }
      }
      await options();
      await click(".archiveThread");
      await wait(
        () =>
          active(".archivedNote")?.textContent.includes(
            "Borrador Conversación 2",
          ),
        "archivar",
      );
      $("#open").dataset.test = "B";
      $("#open").click();
      await click(".start");
      await wait(() => active(".composer textarea:enabled"), "chat B");
      const b = (await tabs()).active;
      assert(b !== a && !(await book(b)).decisions.length, "aislamiento B");
      const draft = active(".composer textarea");
      Object.getOwnPropertyDescriptor(
        HTMLTextAreaElement.prototype,
        "value",
      ).set.call(draft, "Solo B");
      draft.dispatchEvent(new Event("input", { bubbles: true }));
      await window.flushDrafts();
      await call(b, "chat", { action: "strict", enabled: true });
    } else {
      await wait(
        () =>
          $(".tab.chosen button span")?.textContent === "B" &&
          active(".composer textarea")?.value === "Solo B",
        "reinicio B",
      );
      const b = (await tabs()).active;
      assert(
        (await call(b, "chat", { action: "strict" })).enabled &&
          !(await book(b)).decisions.length,
        "privacidad B",
      );
      Array.from(document.querySelectorAll(".tab button span"))
        .find((n) => n.textContent === "A")
        .closest("button")
        .click();
      await wait(
        () => $(".tab.chosen button span")?.textContent === "A",
        "volver a A",
      );
      const a = (await tabs()).active;
      assert(
        a !== b && !(await call(a, "chat", { action: "strict" })).enabled,
        "permisos por proyecto",
      );
      if (window.testPhase === "restart") {
        if (window.goalTest) {
          await wait(
            () =>
              active(".archivedNote")?.textContent.includes(
                "Borrador Conversación 2",
              ),
            "archivo tras reiniciar",
          );
          await options();
          await click(".archiveThread");
        }
        await wait(
          () =>
            active(".composer textarea")?.value === "Borrador Conversación 2",
          "restaurar",
        );
        const review = async () => {
          await options();
          await click(".removeThread");
          await wait(() => active(".confirmDelete:enabled"), "revisión");
          const rows = Array.from(
            active(".decisionList").querySelectorAll(".decision"),
          );
          const check = (name) =>
            rows
              .find((r) => r.textContent.includes(name))
              .querySelector("input");
          assert(
            rows.length === 4 &&
              check("Compartida").disabled &&
              check("Compartida").checked &&
              check("Conservar").checked &&
              check("Descartar").checked &&
              !check("Pendiente").checked,
            "selección inicial",
          );
          check("Descartar").click();
        };
        await review();
        await click(".memoryFoot button");
        assert((await book(a)).decisions.length === 4, "cancelación");
        await review();
        await click(".confirmDelete");
        if (window.goalTest) {
          await wait(
            () => active(".memoryDialog [role=alert]"),
            "interrupción de SQLite",
          );
          assert((await book(a)).decisions.length === 4, "rollback del grafo");
          await click(".memoryFoot button");
          await returnToB();
          return bridge({ op: "finish" });
        }
        await wait(
          () =>
            !active(".memoryDialog") &&
            !active(".threadMenu[title='Opciones de Conversación 2']"),
          "borrado",
        );
      }
      await wait(
        () => active(".composer textarea")?.value === "Borrador Conversación 1",
        "borrador superviviente",
      );
      const remaining = await call(a, "chat", {
        action: "next",
        archived: false,
      });
      assert(
        (await info(a, remaining.thread)).attachments.join() === path,
        "adjunto superviviente",
      );
      const graph = await book(a);
      const links = await book(a, remaining.thread);
      assert(
        graph.decisions
          .map((d) => d.target)
          .sort()
          .join() === "Compartida,Conservar" &&
          links.decisions.length === 1 &&
          links.decisions[0].target === "Compartida" &&
          !links.decisions[0].shared,
        "fuentes y decisiones",
      );
      assert(
        (await call(a, "files", { action: "read", path })).text === "A externo",
        "adjunto modificado",
      );

      await returnToB();
    }
    await bridge({ op: "finish" });
  } catch (e) {
    await bridge({ op: "finish", error: String(e) });
  }
})();
