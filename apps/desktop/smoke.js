// Runs in the bundled WKWebView with a disposable profile and no provider access.
void (async () => {
  const $ = (s) => document.querySelector(s);
  const wait = async (test, name) => {
    for (let i = 0; i < 150; i++) {
      if (test()) return;
      await new Promise((resolve) => setTimeout(resolve, 60));
    }
    throw Error(name + " · " + document.body.innerText.slice(0, 400));
  };
  const type = (text) => {
    const field = $("section:not([hidden]) textarea");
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
          $("textarea:enabled")?.value === "Borrador de B" &&
          $(".toast")?.textContent.includes("Proyectos no disponibles"),
        "missing project",
      );
      await finish(null);
      return;
    }
    if (window.testPhase === "restart") {
      await wait(
        () =>
          document.querySelectorAll(".tab").length === 2 &&
          $(".tab button span")?.textContent === "B" &&
          $(".tab.chosen button span")?.textContent === "B" &&
          $("section:not([hidden]) textarea:enabled")?.value ===
            "Borrador de B" &&
          $("section[hidden] textarea:enabled")?.value === "Borrador de A" &&
          $("section[hidden] .history [aria-current=true]")?.title ===
            "Conversación 1",
        "restart",
      );
      if ($(".turns") || $(".chooseHistory")) throw Error("consent restored");
      await finish(null);
      return;
    }
    $("#open").click();
    await wait(() => $(".tree button") && $(".start:not(:disabled)"), "open");
    $(".tree button").click();
    await wait(() => $("pre")?.textContent === "A", "file");
    $("header button").click();
    $(".tree button[title='z-large.txt']").click();
    await wait(
      () => $("pre")?.textContent.startsWith("A🐐") && $(".pager"),
      "large",
    );
    for (let i = 0; i < 4; i++) {
      $(".pager button:last-child").click();
      await wait(
        () => $(".pager span")?.textContent === i + 2 + " / 5",
        "page",
      );
    }
    if (
      $("pre").textContent !== "FIN" ||
      !$(".pager button:last-child").disabled
    )
      throw Error("unicode");
    $(".pager button").click();
    await wait(() => $("pre").textContent === "🐐".repeat(8192), "previous");
    $("header button").click();
    $(".switch button:last-child").click();
    await wait(
      () => $(".explorer button")?.title === "README.md",
      "git status",
    );
    $(".explorer button").click();
    await wait(() => $("pre")?.textContent.includes("+A"), "git diff");
    $("header button").click();
    $(".switch button").click();
    $(".start").click();
    await wait(() => $("textarea:enabled"), "create");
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
        $("textarea").value === "Borrador de A",
      "cancel preview",
    );
    $("#open").dataset.test = "B";
    $("#open").click();
    await wait(
      () =>
        document.querySelectorAll(".tab").length === 2 &&
        $("section:not([hidden]) .tree button"),
      "B",
    );
    if ($("section:not([hidden]) .history button")) throw Error("isolation");
    $(".tab button+button").click();
    await wait(() => document.querySelectorAll(".tab").length === 1, "close");
    $("#open").dataset.test = "A";
    $("#open").click();
    await wait(
      () =>
        $("textarea")?.value === "Borrador de A" &&
        $(".answer")?.textContent.includes("Prueba local"),
      "restore",
    );
    $("section:not([hidden]) .new").click();
    await wait(
      () =>
        $("section:not([hidden]) header strong").textContent ===
          "Conversación 2" && $("textarea:enabled"),
      "second",
    );
    $(".history button[title='Conversación 1']").click();
    await wait(() => $("textarea")?.value === "Borrador de A", "first");
    $(".tab button").click();
    await wait(() => $("section:not([hidden]) .start:enabled"), "B ready");
    $("section:not([hidden]) .start").click();
    await wait(() => $("section:not([hidden]) textarea:enabled"), "B chat");
    type("Borrador de B");
    await window.flushDrafts();
    await finish(null);
  } catch (e) {
    await finish(String(e));
  }
})();
