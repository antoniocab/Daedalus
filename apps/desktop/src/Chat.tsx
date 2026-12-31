import { useEffect, useRef, useState } from "react";
import {
  ArrowUp,
  ChevronDown,
  Square,
  MessageSquare,
  GitBranch,
  Folder,
  CloudOff,
} from "lucide-react";
import { Body, Client, Project, Thread, reason } from "./platform";

import type { Models, Settings } from "./Preferences";
import { Goals } from "./Goals";
const commands = [
  ["goal", "Configurar o consultar el objetivo autónomo"],
  ["new", "Abrir otro chat"],
  ["agents", "Configurar equipo y participación"],
  ["providers", "Ver proveedores y modelos"],
  ["usage", "Cuotas y ventanas de 5 horas"],
  ["effort", "Configurar esfuerzo del proyecto"],
  ["model", "Elegir proveedor"],
  ["resume", "Ir al historial de conversaciones"],
  ["git", "Abrir control de versiones"],
  ["diff", "Elegir un cambio para ver su diferencia"],
  ["commit", "Preparar un mensaje de commit"],
  ["status", "Ver proyecto, proveedor y estado del chat"],
  ["terminal", "Mostrar la terminal"],
  ["stop", "Detener la respuesta del chat"],
  ["clear", "Limpiar la vista del chat"],
  ["help", "Mostrar comandos"],
];
export const savers = new Map<string, () => Promise<void>>();
window.flushDrafts = async () => {
  await Promise.all([...savers.values()].map((save) => save()));
  return true;
};
type Info = {
  cycle_goal?: number;
  draft_revision: string;
  text: string;
  attachments: string[];
  last_seq: number;
};
type Row = { who: string; text: string; request?: string; complete?: boolean };
type Page = { type: string; seq: number; body: Body; thread: string };
const choices = {
  cabra: "Cabra · local",
  codex: "Codex",
  opencode: "OpenCode",
  claude: "Claude Code",
  api: "API compatible",
};
type Provider = keyof typeof choices;

export function Chat({
  defaults,
  preferences,
  command,
  api,
  project,
  thread,
  branch,
  visible,
}: {
  defaults: Models;
  preferences?: Settings;
  command: (name: string) => void;
  api: Client;
  project: Project;
  thread: Thread;
  branch: string;
  visible: boolean;
}) {
  const [initialGoal, restore] = useState<number>();
  const [request, openGoal] = useState<{ task: string }>();
  const [index, highlight] = useState(0);
  const [dismissed, dismiss] = useState(false);
  const [hint, hintAt] = useState("");
  const providerBox = useRef<HTMLSelectElement>(null);
  const [rows, render] = useState<Row[]>([]);
  const [text, setText] = useState("");
  const [provider, choose] = useState<Provider>("cabra");
  const [selected, pick] = useState<string[]>([]);
  const [picking, expand] = useState(false);
  const turns = rows.filter((r) => r.complete && r.request);
  function resetHistory() {
    pick([]);
    expand(false);
  }
  const [model, setModel] = useState("");
  const previousDefaults = useRef(defaults);
  useEffect(() => {
    const previous = previousDefaults.current[provider] ?? "";
    previousDefaults.current = defaults;
    if (model === previous && model !== (defaults[provider] ?? "")) {
      setModel(defaults[provider] ?? "");
      resetHistory();
    }
  }, [defaults]);
  const [notice, report] = useState("");
  const [ready, setReady] = useState(false);
  const [saving, setSaving] = useState(false);
  const [busy, setBusy] = useState(false);
  const [key, setKey] = useState("");
  const [version, reload] = useState(0);
  const box = useRef<HTMLTextAreaElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const cursor = useRef(0);
  const draft = useRef({
    revision: "",
    saved: "",
    value: "",
    attachments: [] as string[],
  });
  const chain = useRef(Promise.resolve());
  const op = <T,>(action: string, extra: Record<string, unknown> = {}) =>
    api.chat<T>({ action, thread: thread.thread, ...extra });
  function save() {
    const d = draft.current;
    const task = chain.current.then(async () => {
      if (!d.revision || d.saved === d.value) {
        setSaving(false);
        return;
      }
      const value = d.value;
      const r = await op<{ revision: string }>("draft", {
        revision: d.revision,
        text: value,
        attachments: d.attachments,
      });
      d.revision = r.revision;
      d.saved = value;
      if (value === d.value) setSaving(false);
    });
    chain.current = task.catch(() => {});
    return task;
  }
  useEffect(() => {
    savers.set(project.project, save);
    return () => {
      savers.delete(project.project);
    };
  }, []);
  useEffect(() => {
    let live = true;
    async function load() {
      const info = await op<Info>("info");
      if (!live) return;
      draft.current = {
        value: info.text,
        saved: info.text,
        revision: info.draft_revision,
        attachments: info.attachments,
      };
      restore(info.cycle_goal);
      resetHistory();
      highlight(0);
      setText(info.text);
      cursor.current = Math.max(0, info.last_seq - 500);
      render(
        cursor.current
          ? [{ who: "system", text: "Mostrando los últimos 500 eventos." }]
          : [],
      );
      await read(() => live);
      if (live) setReady(true);
    }
    load().catch((e) => report(reason(e)));
    return () => {
      live = false;
    };
  }, [version]);
  async function read(live: () => boolean) {
    let active: string | undefined;
    const events: Body[] = [];
    do {
      const r = await op<Page>("event", { after: cursor.current });
      if (!live()) return;
      if (r.type === "end") break;
      if (r.thread !== thread.thread || r.seq !== cursor.current + 1)
        throw Error("Secuencia de chat incorrecta");
      cursor.current = r.seq;
      events.push(r.body);
    } while (events.length < 512);
    if (!events.length) return;
    for (const body of events) {
      if (body.kind === "user") active = body.request;
      if (
        [
          "completed",
          "cancelled",
          "truncated",
          "interrupted",
          "failed",
        ].includes(body.kind)
      )
        active = "";
    }
    if (active !== undefined) setKey(active);
    render((old) => {
      let next = old.slice();
      for (const b of events) {
        if (b.kind === "user")
          next.push({
            who: "user",
            text: b.message?.text ?? "",
            request: b.request,
          });
        if (b.kind === "compact")
          next = next.map((r) => ({
            ...r,
            complete: false,
            request: undefined,
          }));
        if (b.kind === "completed") {
          const index = next.map((r) => r.who).lastIndexOf("user");
          if (index >= 0) next[index] = { ...next[index], complete: true };
        }
        if (b.kind === "delta") {
          const tail = next.at(-1);
          if (tail?.who === "answer")
            next[next.length - 1] = { who: "answer", text: tail.text + b.text };
          else next.push({ who: "answer", text: b.text ?? "" });
        }
        if (b.kind === "clear") next = [];
        if (
          ["cancelled", "truncated", "interrupted", "failed"].includes(b.kind)
        )
          next.push({
            who: "system",
            text: "Turno detenido · " + (b.cause || b.kind),
          });
      }
      return next;
    });
  }
  useEffect(() => {
    if (!key || !ready) return;
    let live = true,
      timer = 0;
    async function tick() {
      try {
        await read(() => live);
        if (live) timer = window.setTimeout(tick, 220);
      } catch (e) {
        if (live) report(reason(e));
      }
    }
    tick();
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [key, ready]);
  useEffect(() => {
    if (visible) end.current?.scrollIntoView();
  }, [rows, visible]);
  useEffect(() => {
    if (!saving) return;
    const timer = setTimeout(
      () =>
        save()
          .then(() => setSaving(draft.current.value !== draft.current.saved))
          .catch((e) => report(reason(e))),
      300,
    );
    return () => clearTimeout(timer);
  }, [text, saving]);
  const external = provider !== "cabra";
  const slash = text.trimStart().startsWith("/");
  const menu =
    slash && !dismissed
      ? commands.filter(
          ([name, description]) =>
            !text.trimStart().includes(" ") &&
            (("/" + name).startsWith(text.trimStart()) ||
              description
                .toLowerCase()
                .includes(text.trimStart().slice(1).toLowerCase())),
        )
      : [];
  function replace(value: string) {
    draft.current.value = value;
    setText(value);
    setSaving(true);
    highlight(0);
    dismiss(false);
    hintAt("");
  }
  useEffect(() => {
    box.current
      ?.closest(".bottom")
      ?.querySelector(".slashes .current")
      ?.scrollIntoView({ block: "nearest" });
  }, [index, text]);
  function complete(name: string) {
    replace("/" + name + " ");
    box.current?.focus();
  }
  async function invoke() {
    const [name, ...parts] = text.trim().slice(1).split(/\s+/);
    if (!name || name === "help") {
      replace("/");
      return;
    }
    if (
      !commands.some(([n]) => name === n) ||
      (parts.length && name !== "goal")
    ) {
      hintAt("Comando desconocido. Escribe / para ver la lista.");
      return;
    }
    if (name === "stop" && !key) {
      hintAt("No hay una respuesta en curso.");
      return;
    }
    if (name === "clear") {
      await op("clear");
      resetHistory();
      render([]);
    }
    if (name === "stop") await op("cancel", { key });
    const task = text.trim().slice(5).trim();
    replace("");
    await save();
    if (name === "goal") openGoal({ task });
    if (name === "model")
      window.setTimeout(() => providerBox.current?.focus(), 0);
    if (name === "status")
      hintAt(
        [
          project.name,
          branch,
          choices[provider],
          model,
          key ? "Respondiendo" : "En espera",
        ]
          .filter(Boolean)
          .join(" · "),
      );
    if (
      [
        "agents",
        "providers",
        "usage",
        "effort",
        "new",
        "terminal",
        "resume",
        "git",
        "diff",
        "commit",
      ].includes(name)
    )
      command(name);
  }
  const blocked =
    busy ||
    !ready ||
    !text.trim() ||
    (!slash && external && !model.trim()) ||
    draft.current.attachments.length > 0;
  async function submit() {
    if (blocked || (key && text.trim() !== "/stop")) return;
    setBusy(true);
    report("");
    try {
      await save();
      if (slash) {
        await invoke();
        return;
      }
      const request = crypto.randomUUID();
      const result = await op<{ cancelled?: boolean }>(
        external ? "send_provider" : "send_local",
        {
          text,
          key: request,
          ...(external
            ? {
                target: { provider, model: model.trim() },
                history: false,
                selected,
              }
            : {}),
        },
      );
      if (result.cancelled) return;
      resetHistory();
      setKey(request);
      const info = await op<Info>("info");
      draft.current = {
        value: info.text,
        saved: info.text,
        revision: info.draft_revision,
        attachments: info.attachments,
      };
      setText(info.text);
      setSaving(false);
    } catch (e) {
      report(
        selected.length && e instanceof Error && e.message === "invalid_request"
          ? "Revisa el modelo y el mensaje. Elige menos turnos o usa turnos más recientes si el historial supera el límite."
          : reason(e),
      );
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      {ready && (
        <Goals
          defaults={defaults}
          preferences={preferences}
          api={api}
          thread={thread.thread}
          initial={initialGoal}
          request={request}
        />
      )}
      <div className="conversation">
        {!rows.length && (
          <div className="welcome">
            <img src="mark-inline.png" alt="" />
            <h1>¿Qué tienes en mente?</h1>
            <p>
              {external
                ? "Confirma cada envío al proveedor seleccionado."
                : "Prueba el chat con Cabra o elige un proveedor."}
            </p>
          </div>
        )}
        {rows.map((r, i) => (
          <div key={i} className={"row " + r.who}>
            {r.text}
          </div>
        ))}
        {key && <small>Respondiendo…</small>}
        <div ref={end} />
      </div>
      <div className="bottom">
        {notice && (
          <div role="alert">
            <CloudOff />
            {notice}
            <button
              onClick={async () => {
                try {
                  await save();
                  report("");
                  setReady(false);
                  reload((v) => v + 1);
                } catch (e) {
                  report(reason(e));
                }
              }}
            >
              Reconectar
            </button>
          </div>
        )}
        {draft.current.attachments.length > 0 && (
          <small>
            Este borrador tiene adjuntos. Continúa desde la CLI para revisarlos.
          </small>
        )}
        {external && picking && (
          <div className="turns">
            <small>Elige hasta 20 turnos completos · 16 KiB en total</small>
            {turns.map((r) => (
              <label key={r.request}>
                <input
                  type="checkbox"
                  checked={selected.includes(r.request!)}
                  disabled={
                    busy ||
                    (selected.length >= 20 && !selected.includes(r.request!))
                  }
                  onChange={(e) =>
                    pick(
                      e.target.checked
                        ? [...selected, r.request!]
                        : selected.filter((id) => id !== r.request),
                    )
                  }
                />
                <span>{r.text}</span>
              </label>
            ))}
          </div>
        )}
        {hint && <p role="status">{hint}</p>}
        {menu.length > 0 && (
          <div className="slashes">
            {menu.map(([n, description], i) => (
              <button
                key={n}
                className={index === i ? "current" : ""}
                onMouseEnter={() => highlight(i)}
                onClick={() => complete(n)}
              >
                <b>/{n}</b>
                {description}
              </button>
            ))}
          </div>
        )}
        <div className="composer">
          <textarea
            ref={box}
            aria-label="Mensaje"
            disabled={!ready || busy}
            value={text}
            placeholder="Escribe un mensaje o / para ver comandos…"
            onChange={(e) => {
              replace(e.target.value);
            }}
            onKeyDown={(e) => {
              if (menu.length && !e.nativeEvent.isComposing) {
                if (
                  e.key === "Enter" &&
                  !e.shiftKey &&
                  menu.some(([n]) => "/" + n === text)
                ) {
                  e.preventDefault();
                  submit();
                  return;
                }
                if (e.key === "Escape") {
                  dismiss(true);
                  return;
                }
                if (["ArrowDown", "ArrowUp"].includes(e.key)) {
                  e.preventDefault();
                  highlight(
                    (index + menu.length + (e.key === "ArrowDown" ? 1 : -1)) %
                      menu.length,
                  );
                  return;
                }
                if (
                  e.key === "Tab" ||
                  (e.key === "Enter" &&
                    !e.shiftKey &&
                    text !== "/" + menu[index][0])
                ) {
                  e.preventDefault();
                  complete(menu[index][0]);
                  return;
                }
              }
              if (
                e.key === "Enter" &&
                !e.shiftKey &&
                !e.nativeEvent.isComposing
              ) {
                e.preventDefault();
                submit();
              }
            }}
          />
          <div className="line">
            <label className="model">
              <MessageSquare />
              {choices[provider]}
              <ChevronDown />
              <select
                ref={providerBox}
                aria-label="Proveedor"
                value={provider}
                disabled={busy || !!key}
                onChange={(e) => {
                  choose(e.target.value as Provider);
                  resetHistory();
                  setModel(defaults[e.target.value] ?? "");
                }}
              >
                {Object.entries(choices).map(([v, n]) => (
                  <option key={v} value={v}>
                    {n}
                  </option>
                ))}
              </select>
            </label>
            {external ? (
              <input
                placeholder="ID del modelo"
                value={model}
                aria-label="Modelo"
                disabled={busy || !!key}
                onChange={(e) => {
                  resetHistory();
                  setModel(e.target.value);
                }}
              />
            ) : (
              <small>Ensayo sin IA</small>
            )}
            {external && turns.length > 0 && (
              <button
                className="chooseHistory"
                disabled={busy || !!key}
                aria-expanded={picking}
                onClick={() => expand(!picking)}
              >
                Historial · {selected.length}
              </button>
            )}
            <div className="grow" />
            <button
              className="send"
              title={key ? "Detener" : "Enviar"}
              disabled={key ? busy : blocked}
              onClick={() =>
                key
                  ? op("cancel", { key }).catch((e) => report(reason(e)))
                  : submit()
              }
            >
              {key ? <Square /> : <ArrowUp />}
            </button>
          </div>
        </div>
        <footer>
          <Folder />
          {project.name}
          {branch && (
            <>
              <GitBranch />
              {branch}
            </>
          )}
          <div className="grow" />
          {saving
            ? "Borrador pendiente"
            : slash
              ? "Comando local"
              : external
                ? "Solo el mensaje actual"
                : "Sin consumo de cuota"}
        </footer>
      </div>
    </>
  );
}
