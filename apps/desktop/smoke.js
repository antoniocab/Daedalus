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
    const field = $("textarea");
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
    $("#open").click();
    await wait(() => $(".tree button") && $(".start:not(:disabled)"), "open");
    $(".tree button").click();
    await wait(() => $("pre")?.textContent === "A", "file");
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
    await finish(null);
  } catch (e) {
    await finish(String(e));
  }
})();
