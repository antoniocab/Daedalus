void (async () => {
  const native = (data) =>
    window.webkit.messageHandlers.desktop.postMessage(data);
  const $ = (s) => document.querySelector(s);
  const pause = (ms) => new Promise((r) => setTimeout(r, ms));
  async function wait(test, label) {
    for (let i = 0; i < 200; i++) {
      if (test()) return;
      await pause(50);
    }
    throw Error(label);
  }
  try {
    await wait(() => $(".status .ok"), "host");
    if (window.testPhase === "restart") {
      await wait(
        () =>
          $(".tab.chosen .unsavedDot") ||
          $("section:not([hidden]) .composer textarea:enabled"),
        "restaurar B",
      );
      const layout = await native({ op: "restore" });
      const models = await native({
        op: "preferences",
        project: layout.active,
        operation: { action: "models" },
      });
      if (Object.keys(models.models).length) throw Error("modelos dañados");
      return native({ op: "finish" });
    }
    for (const name of ["A", "B"]) {
      $("#open").dataset.test = name;
      $("#open").click();
      await wait(
        () =>
          $("section:not([hidden]) .start:enabled") &&
          $(".tab.chosen span")?.textContent === name,
        "abrir " + name,
      );
      $("section:not([hidden]) .start").click();
      await wait(
        () => $("section:not([hidden]) .composer textarea:enabled"),
        "crear hilo",
      );
      if (name === "A") {
        await wait(() => $(".loadFiles:enabled"), "primera página");
        if (document.querySelectorAll(".fileEntry").length !== 64)
          throw Error("precarga");
        $(".loadFiles").click();
        await wait(
          () => document.querySelectorAll(".fileEntry").length === 128,
          "segunda página",
        );
        $(".terminalToggle").click();
        await wait(
          () =>
            $('.ptyBar [title="Cerrar terminal"]:enabled') &&
            !$(".ptyBar strong"),
          "fallo de terminal",
        );
        if (!(await window.prepareQuit())) throw Error("terminal fantasma");
        $('.ptyBar [title="Cerrar terminal"]').click();
        $(".switch button:last-child").click();
        await wait(() => $(".gitRef strong")?.textContent === "main", "rama A");
        if (!$('.gitRow [title="item-2999"]')) throw Error("Git incompleto");
      }
    }
    const [a, b] = (await native({ op: "restore" })).projects;
    const chat = (action, params = {}) =>
      native({
        op: "chat",
        project: b.project,
        operation: { action, thread: b.thread, ...params },
      });
    const info = await chat("info");
    const field = $(".gitPanel textarea");
    Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      "value",
    ).set.call(field, "Daedalus smoke");
    field.dispatchEvent(new Event("input", { bubbles: true }));
    await wait(() => $(".commit:enabled"), "índice");
    $(".commit").click();
    await pause(350);
    if (await window.prepareQuit()) throw Error("cierre con Git pendiente");
    const start = performance.now();
    await chat("draft", {
      revision: info.draft_revision,
      text: "B durante Git",
      attachments: [],
    });
    if ((await chat("info")).text !== "B durante Git") throw Error("borrador");
    const elapsed = performance.now() - start;
    if (elapsed > 1400) throw Error("chat bloqueado " + elapsed);
    await wait(() => $(".gitRef small").textContent.length === 8, "commit A");
    await native({ op: "finish", measurement: Math.round(elapsed) });
  } catch (e) {
    await native({ op: "finish", error: String(e) });
  }
})();
