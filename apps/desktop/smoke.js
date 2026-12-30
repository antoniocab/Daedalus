// Runs in the bundled WKWebView with a disposable profile and no provider access.
void (async () => {
  const $ = (s) => document.querySelector(s);
  const wait = async (test, name) => {
    for (let i = 0; i < (window.goalTest ? 650 : 150); i++) {
      if (test()) return;
      await new Promise((resolve) => setTimeout(resolve, 60));
    }
    throw Error(name + " · " + document.body.innerText.slice(0, 400));
  };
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
    if (window.goalTest && window.testPhase === "restart") {
      await wait(
        () => $(".goals")?.textContent.includes("Aplicado"),
        "Recuperar objetivo",
      );
      return finish(null);
    }
    $("#open").click();
    await wait(() => $(".tree button") && $(".start:not(:disabled)"), "open");
    if (window.goalTest) {
      $(".start").click();
      await wait(() => $(".composer textarea:enabled"), "chat");
      type("/desconocido");
      await wait(() => $(".send:enabled"), "comando");
      $(".send").click();
      await wait(() => $(".bottom [role=status]"), "rechazar comando");
      type("/go");
      await wait(() => $(".slashes button"), "sugerencias");
      $(".slashes button").click();
      type("/goal Corrige el valor");
      await wait(() => $(".send:enabled"), "objetivo");
      $(".send").click();
      await wait(() => $(".goals form"), "formulario");
      for (const [name, value] of Object.entries({
        files: "src/lib.rs",
        planner: "opencode/test-free",
        model: "gpt-6-luna",
      }))
        $(".goals [name=" + name + "]").value = value;
      $(".goals button[type=submit]").click();
      for (const action of ["show", "approve", "apply"]) {
        const selector = ".goals [data-action=" + action + "]:enabled";
        await wait(() => $(selector), action);
        $(selector).click();
        await new Promise((r) => setTimeout(r, 150));
      }
      await wait(
        () => $(".goals")?.textContent.includes("Aplicado"),
        "aplicado",
      );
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
        () => active(".ptyBar button:enabled") && active(".xterm-rows"),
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
    $("header button").click();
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
    }
    $(".switch button").click();
    $(".start").click();
    await wait(() => $(".chat textarea:enabled"), "create");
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
    $("select").value = "opencode";
    $("select").dispatchEvent(new Event("change", { bubbles: true }));
    await wait(() => $(".chooseHistory"), "history");
    const model = $("input[aria-label=Modelo]");
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value",
    ).set.call(model, "opencode-go/test");
    model.dispatchEvent(new Event("input", { bubbles: true }));
    await wait(() => $(".send:enabled"), "model");
    $(".chooseHistory").click();
    await wait(() => $(".turns input"), "turn");
    $(".turns input").click();
    await wait(
      () => $(".chooseHistory").textContent.includes("1"),
      "selection",
    );
    $(".send").click();
    await new Promise((resolve) => setTimeout(resolve, 300));
    await wait(
      () =>
        $(".send:enabled") &&
        !$(".bottom [role=alert]") &&
        $(".chat textarea").value === "Borrador de A",
      "cancel preview",
    );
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
    $(".history button[title='Conversación 1']").click();
    await wait(() => $(".chat textarea")?.value === "Borrador de A", "first");
    $(".tab button").click();
    await wait(() => $("section:not([hidden]) .start:enabled"), "B ready");
    $("section:not([hidden]) .start").click();
    await wait(
      () => $("section:not([hidden]) .chat textarea:enabled"),
      "B chat",
    );
    type("Borrador de B");
    await window.flushDrafts();
    await finish(null);
  } catch (e) {
    await finish(String(e));
  }
})();
