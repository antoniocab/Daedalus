import { useEffect, useRef, useState } from "react";
import { ArrowUp, Square, GitBranch, Folder, CloudOff } from "lucide-react";
import { ClockPermissions } from "./ClockPermissions";
import {
  trackWork,
  ClockMode,
  Body,
  Client,
  Project,
  Thread,
  reason,
} from "./platform";

import type { Settings } from "./Preferences";
import { ModelPicker, Summary, usePicker } from "./ModelPicker";
import { Goals } from "./Goals";
const commands = [
  [
    "clock",
    "Probar la conversión de 65 segundos en las dos versiones de Reloj",
  ],
  [
    "clock-format",
    "Reloj · Ensayo temporal, restore para restaurar o 12 / 24 para guardar",
  ],
  ["computer", "Reloj local · Añade una petición para consultar al modelo"],
  ["goal", "Configurar o consultar el objetivo autónomo"],
  ["new", "Abrir otro chat"],
  ["agents", "Configurar equipo y participación"],
  ["providers", "Ver proveedores y modelos"],
  ["usage", "Cuotas y ventanas de 5 horas"],
  ["effort", "Configurar esfuerzo del proyecto"],
  ["model", "Elegir modelo y esfuerzo"],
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
  replay_after?: number;
  active_request?: string;
};
type Row = { who: string; text: string; request?: string; complete?: boolean };
type Page = { type: string; seq: number; body: Body; thread: string };

export function Chat({
  onApplied,
  preferences,
  command,
  api,
  project,
  thread,
  branch,
  visible,
}: {
  onApplied: () => void;
  preferences?: Settings;
  command: (name: string) => void;
  api: Client;
  project: Project;
  thread: Thread;
  branch: string;
  visible: boolean;
}) {
  const [initialGoal, restore] = useState<number>();
  const [request, openGoal] = useState<{
    task: string;
    fromComposer?: boolean;
  }>();
  const [index, highlight] = useState(0);
  const [dismissed, dismiss] = useState(false);
  const [hint, hintAt] = useState("");

  const [rows, render] = useState<Row[]>([]);
  const [text, setText] = useState("");

  const [selected, pick] = useState<string[]>([]);
  const [picking, expand] = useState(false);
  const [strict, setStrict] = useState(false);
  const [paths, setPaths] = useState("");
  const [recall, setRecall] = useState("");
  const attachments = paths
    .split("\n")
    .map((p) => p.trim())
    .filter(Boolean);
  const extra = attachments.length + selected.length + Number(!!recall.trim());
  const turns = rows.filter((r) => r.complete && r.request);
  function resetHistory() {
    setPaths("");
    setRecall("");
    pick([]);
    expand(false);
  }
  const picker = usePicker(preferences);
  const direct = picker.selection.direct;
  const provider = direct?.entry.adapter ?? "";
  const model = direct?.entry.model ?? "";
  useEffect(() => {
    resetHistory();
  }, [provider, model, picker.team]);
  useEffect(() => {
    if (!picker.open || !visible) return;
    function close(e: KeyboardEvent) {
      if (e.key === "Escape") {
        picker.expand(false);
        box.current?.focus();
      }
    }
    window.addEventListener("keydown", close);
    return () => window.removeEventListener("keydown", close);
  }, [picker.open, visible]);
  const [mode, setMode] = useState<ClockMode>("review");
  const [formatError, setFormatError] = useState(false);
  const [pendingFormat, setPendingFormat] = useState(false);
  const [probe, setProbe] = useState("");
  const pending = useRef<{ key: string; model: string; answer: string } | null>(
    null,
  );
  useEffect(() => {
    if (!visible) pending.current = null;
  }, [visible]);
  const [notice, report] = useState("");
  const [ready, setReady] = useState(false);
  const [saving, setSaving] = useState(false);
  const [busy, setBusy] = useState(false);
  const [key, setKey] = useState("");
  useEffect(() => {
    if (ready)
      trackWork(project.project, "chat:" + thread.thread, !!key || busy);
  }, [ready, key, busy, project.project, thread.thread]);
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
  const conflict = useRef(false);
  const [disputed, dispute] = useState(false);
  const [remote, compare] = useState<Info>();
  async function op<T>(action: string, extra: Record<string, unknown> = {}) {
    try {
      return await api.chat<T>({ action, thread: thread.thread, ...extra });
    } catch (e) {
      if ((e instanceof Error ? e.message : String(e)) === "draft_conflict") {
        conflict.current = true;
        dispute(true);
        compare(undefined);
      }
      throw e;
    }
  }
  async function resolveDraft(choice: "compare" | "local" | "remote") {
    if (busy) return;
    setBusy(true);
    try {
      await chain.current;
      if (choice === "compare" || !remote) {
        compare(await op<Info>("info"));
        report("");
        return;
      }
      const d = draft.current;
      if (choice === "local") {
        const value = d.value;
        const result = await op<{ revision: string }>("draft", {
          revision: remote.draft_revision,
          text: value,
          attachments: d.attachments,
        });
        d.revision = result.revision;
        d.saved = value;
      } else {
        const latest = await op<Info>("info");
        if (latest.draft_revision !== remote.draft_revision) {
          compare(latest);
          report(
            "La otra sesión volvió a editar el borrador. Revisa la versión nueva.",
          );
          return;
        }
        d.revision = latest.draft_revision;
        d.attachments = latest.attachments;
        d.saved = d.value = latest.text;
        setText(latest.text);
        resetHistory();
      }
      conflict.current = false;
      dispute(false);
      compare(undefined);
      setSaving(d.value !== d.saved);
      report("");
    } catch (e) {
      report(reason(e));
    } finally {
      setBusy(false);
    }
  }
  function save() {
    const d = draft.current;
    const task = chain.current.then(async () => {
      if (conflict.current) throw Error("draft_conflict");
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
  async function removeAttachments() {
    setBusy(true);
    try {
      await save();
      const d = draft.current;
      const result = await op<{ revision: string }>("draft", {
        revision: d.revision,
        text: d.value,
        attachments: [],
      });
      d.revision = result.revision;
      d.attachments = [];
      setPaths("");
      report("");
    } catch (e) {
      report(reason(e));
    } finally {
      setBusy(false);
    }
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
      const profile = await api.clockProfile();
      if (live) {
        setMode(profile.mode);
        setPendingFormat(!!profile.pending);
        setFormatError(!!profile.unreadable);
      }
      const mode = await op<{ enabled: boolean }>("strict");
      if (!live) return;
      setStrict(mode.enabled);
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
      cursor.current = info.replay_after ?? 0;
      setKey(info.active_request ?? "");
      render(
        cursor.current
          ? [{ who: "system", text: "Mostrando los turnos recientes." }]
          : [],
      );
      while (live && cursor.current < info.last_seq) {
        const before = cursor.current;
        await read(() => live, info.last_seq);
        if (live && before === cursor.current)
          throw Error("Historial incompleto");
      }
      if (live) setReady(true);
    }
    load().catch((e) => report(reason(e)));
    return () => {
      live = false;
    };
  }, [version]);
  async function read(live: () => boolean, snapshot?: number) {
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
    } while (events.length < 128 && cursor.current !== snapshot);
    if (!events.length) return;
    for (const body of events) {
      const turn = pending.current;
      if (turn) {
        if (body.kind === "delta")
          turn.answer = (turn.answer + (body.text ?? "")).slice(0, 129);
        if (body.kind === "completed") {
          pending.current = null;
          if (turn.answer.trim() === "LEGION_OBSERVE_CLOCK") {
            setProbe(turn.model + " · Solicita comprobar Reloj una vez");
            try {
              const result = await api.observeClock(thread.thread, turn.key);
              if (live())
                setProbe(turn.model + " · " + clockResult(result.status));
            } catch (e) {
              if (live()) setProbe("Reloj · " + reason(e));
            }
          } else setProbe(turn.model + " · Sin solicitud de escritorio");
        } else if (
          !["user", "delta"].includes(body.kind) ||
          (body.kind === "user" && body.request !== turn.key)
        ) {
          pending.current = null;
          setProbe("");
        }
      }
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
    if (active !== undefined && snapshot === undefined) setKey(active);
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
        const before = cursor.current;
        await read(() => live);
        if (live)
          timer = window.setTimeout(
            tick,
            cursor.current - before === 128 ? 0 : 220,
          );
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
    if (!saving || disputed) return;
    const timer = setTimeout(
      () =>
        save()
          .then(() => setSaving(draft.current.value !== draft.current.saved))
          .catch((e) => report(reason(e))),
      300,
    );
    return () => clearTimeout(timer);
  }, [text, saving, disputed]);
  const external = !picker.team && !!provider && provider !== "cabra";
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
  function clockResult(status: string) {
    return status === "visible"
      ? "Reloj · Ventana visible verificada en macOS. Sin capturas."
      : status === "denied"
        ? "Reloj · Permiso denegado. No se abrió la ventana."
        : status === "off"
          ? "Computer Use desactivado"
          : "Reloj · Sin verificar. No se pudo confirmar la ventana.";
  }
  async function invoke() {
    const [name, ...parts] = text.trim().slice(1).split(/\s+/);
    if (!name || name === "help") {
      replace("/");
      return;
    }
    if (
      !commands.some(([n]) => name === n) ||
      (parts.length &&
        name !== "goal" &&
        !(
          name === "clock-format" &&
          parts.length === 1 &&
          ["restore", "12", "24"].includes(parts[0])
        ))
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
    if (name === "model" || name === "agents") picker.show(name === "agents");
    if (name === "clock-format") {
      const mode =
        parts.length === 0
          ? "temporary"
          : parts[0] === "restore"
            ? "restore"
            : "keep" + parts[0];
      setProbe("Reloj · Comprobando el formato de hora…");
      try {
        const r = await api.clockFormat(thread.thread, mode);
        if (r.status === "unreadable") setFormatError(true);
        else if (r.status !== "off") {
          setPendingFormat(!!r.pending);
          setFormatError(false);
        }
        const statuses: Record<string, string> = {
          off: "Computer Use desactivado",
          denied: "Permiso denegado",
          clean: "No hay restauración pendiente",
          unchanged: "Sin cambios · " + r.hours + " h",
          unreadable:
            "No se pudo leer el perfil de Reloj. Se conserva el archivo original.",
          pending: "Hay un ensayo anterior sin restaurar",
          stopped: "Prueba detenida",
          focus: "Interrumpido por pérdida de foco",
          expired: "Tiempo agotado",
          changed: "Cambio posterior detectado. Se conserva el formato actual",
          verified:
            mode === "temporary"
              ? "12 h → 24 h → 12 h · Restauración verificada"
              : (mode === "restore"
                  ? "Formato restaurado"
                  : "Formato guardado") +
                " · " +
                r.hours +
                " h verificado al reabrir",
        };
        setProbe(
          "Reloj · " +
            (statuses[r.status] ?? "Sin verificar") +
            (r.hours && !["verified", "unchanged"].includes(r.status)
              ? " · Actual " + r.hours + " h"
              : ""),
        );
      } catch (e) {
        setProbe(
          "Reloj · Sin verificar. Comprueba el estado antes de repetir.",
        );
        throw e;
      }
      return;
    }
    if (name === "clock") {
      setProbe("Reloj · Esperando la prueba de 65 segundos…");
      try {
        const { status, original, corrected } = await api.testClock(
          thread.thread,
        );
        if (status) {
          setProbe(clockResult(status));
          return;
        }
        const reason: Record<string, string> = {
          focus: "pérdida de foco",
          stopped: "prueba detenida",
          expired: "tiempo agotado",
          protected: "campo protegido",
          changed: "controles modificados",
        };
        const result = (value?: string) =>
          value === "01:05" || value === "01:5"
            ? value
            : value
              ? (reason[value] ?? "sin verificar")
              : "sin ejecutar";
        const verified = original === "01:5" && corrected === "01:05";
        setProbe(
          [
            "Reloj · 65 s · Esperado 01:05",
            "Original " + result(original),
            "Corrección " + result(corrected),
            verified
              ? "Fallo reproducido y corrección verificada"
              : "Prueba no validada",
          ].join(" · "),
        );
      } catch (e) {
        setProbe("Reloj · Sin verificar");
        throw e;
      }
    }
    if (name === "computer") {
      const result = await api.observeClock(thread.thread);
      hintAt(clockResult(result.status));
    }
    if (name === "status")
      hintAt(
        [
          project.name,
          branch,
          picker.team ? "Equipo" : direct?.entry.name,
          key ? "Respondiendo" : "En espera",
        ]
          .filter(Boolean)
          .join(" · "),
      );
    if (
      [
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
    disputed ||
    busy ||
    !ready ||
    !text.trim() ||
    (!slash && !picker.valid) ||
    (!slash &&
      (attachments.length > 8 ||
        (draft.current.attachments.length > 0 &&
          (!external ||
            draft.current.attachments.some(
              (p) => !attachments.includes(p),
            ))))) ||
    (text.trim().startsWith("/computer ") &&
      draft.current.attachments.length > 0);
  async function submit() {
    if (blocked || (key && text.trim() !== "/stop")) return;
    setBusy(true);
    report("");
    try {
      await save();
      const agentClock = text.trim().startsWith("/computer ");
      if (
        agentClock &&
        (mode === "off" || !external || !picker.valid || extra)
      ) {
        hintAt(
          "Activa Computer Use y selecciona un modelo directo sin contexto adicional.",
        );
        return;
      }
      if (slash && !agentClock) {
        await invoke();
        return;
      }
      picker.expand(false);
      if (picker.team) {
        openGoal({ task: text.trim(), fromComposer: true });
        return;
      }
      const request = crypto.randomUUID();
      const result = await op<{ cancelled?: boolean }>(
        external ? "send_provider" : "send_local",
        {
          draft_revision: draft.current.revision,
          text: agentClock ? text.trim() : text,
          key: request,
          ...(external
            ? {
                target: {
                  provider,
                  model,
                  effort: direct?.effort === "default" ? null : direct?.effort,
                },
                history: false,
                selected,
                paths: attachments,
                recall: recall.trim(),
              }
            : {}),
        },
      );
      if (result.cancelled) return;
      pending.current = agentClock ? { key: request, model, answer: "" } : null;
      setProbe(agentClock ? model + " · Esperando propuesta para Reloj…" : "");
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
        extra && e instanceof Error && e.message === "invalid_request"
          ? "Comprueba que haya recuerdos coincidentes, que las rutas sean únicas y que el historial quepa en 16 KiB."
          : reason(e),
      );
    } finally {
      setBusy(false);
    }
  }
  const conversation = (
    <div className="conversation">
      {!rows.length && !picker.open && (
        <div className="welcome">
          <img src="mark-inline.png" alt="" />
          <h1>¿Qué tienes en mente?</h1>
          <p>
            {external
              ? strict
                ? "Revisa cada envío antes de compartirlo."
                : "Solo se envía tu mensaje. Añade contexto si lo necesitas."
              : "Elige un modelo o configura un equipo para /goal."}
          </p>
        </div>
      )}
      {rows.map((r, i) => (
        <div key={i} className={"row " + r.who}>
          {r.who === "answer" &&
          r.text.trim() === "LEGION_OBSERVE_CLOCK" &&
          rows[i - 1]?.text.startsWith("/computer ")
            ? "Solicitud · Comprobar la ventana de Reloj"
            : r.text}
        </div>
      ))}
      {formatError && (
        <div className="clockCard" role="alert">
          Reloj · No se pudo leer el perfil. No se puede verificar si hay una
          restauración pendiente. El chat sigue disponible.
        </div>
      )}
      {pendingFormat && (
        <div className="clockCard">
          Reloj · Restauración pendiente. Usa <code>/clock-format restore</code>{" "}
          para revisarla.
        </div>
      )}
      {probe && (
        <div className="clockCard" role="status">
          {probe}
        </div>
      )}
      {key && <small>Respondiendo…</small>}
      <div ref={end} />
    </div>
  );
  if (thread.archived)
    return (
      <>
        {conversation}
        <div className="archivedNote">
          Conversación archivada · Solo lectura. Restáurala para continuar.
          {text && <p>Borrador · {text}</p>}
          {notice && <p role="alert">{notice}</p>}
        </div>
      </>
    );
  return (
    <>
      {ready && (
        <Goals
          project={project.project}
          onApplied={onApplied}
          picker={picker}
          preferences={preferences}
          api={api}
          thread={thread.thread}
          initial={initialGoal}
          request={request}
        />
      )}
      {conversation}
      <div className="bottom">
        {disputed ? (
          <div className="draftConflict" role="alert">
            <strong>Dos versiones del borrador</strong>
            <span>{notice || "Tu texto sigue en el editor."}</span>
            {remote ? (
              <>
                <div>Guardado en otra sesión</div>
                <pre>{remote.text || "(sin texto)"}</pre>
                {remote.attachments.length > 0 && (
                  <small>Adjuntos · {remote.attachments.join(", ")}</small>
                )}
                <button
                  disabled={busy}
                  data-draft="local"
                  onClick={() => resolveDraft("local")}
                >
                  Reemplazar el guardado con mi borrador
                </button>
                <button
                  disabled={busy}
                  data-draft="remote"
                  onClick={() => resolveDraft("remote")}
                >
                  Descartar el mío y cargar el guardado
                </button>
              </>
            ) : (
              <button
                disabled={busy}
                data-draft="compare"
                onClick={() => resolveDraft("compare")}
              >
                Comparar borradores
              </button>
            )}
          </div>
        ) : (
          notice && (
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
          )
        )}
        {draft.current.attachments.length > 0 && (
          <small>
            Adjuntos del borrador · {draft.current.attachments.join(", ")}
            <button
              disabled={disputed || busy || !ready}
              onClick={removeAttachments}
            >
              Quitar adjuntos
            </button>
            {external && (
              <button
                disabled={busy || !!key}
                onClick={() => {
                  setPaths(draft.current.attachments.join("\n"));
                  expand(true);
                }}
              >
                Revisar adjuntos
              </button>
            )}
          </small>
        )}
        {external && picking && (
          <div className="turns">
            <label>
              <input
                className="strictChat"
                type="checkbox"
                checked={strict}
                disabled={!ready || busy || !!key}
                onChange={async (e) => {
                  setBusy(true);
                  try {
                    setStrict(
                      (
                        await op<{ enabled: boolean }>("strict", {
                          enabled: e.target.checked,
                        })
                      ).enabled,
                    );
                  } catch (error) {
                    report(reason(error));
                  } finally {
                    setBusy(false);
                  }
                }}
              />
              Confirmar cada envío externo en este proyecto
            </label>
            <div className="contextFields">
              <textarea
                aria-label="Adjuntos"
                placeholder="Rutas del proyecto, una por línea · hasta 8 de 8 KiB"
                rows={2}
                value={paths}
                disabled={busy || !!key}
                onChange={(e) => setPaths(e.target.value)}
              />
              <input
                aria-label="Recuerdos"
                placeholder="Buscar recuerdos del proyecto · hasta 5"
                value={recall}
                disabled={busy || !!key}
                onChange={(e) => setRecall(e.target.value)}
              />
            </div>
            {turns.length > 0 && (
              <small>Historial · hasta 20 turnos completos y 16 KiB</small>
            )}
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
        {text.trim().startsWith("/computer ") && external && mode !== "off" && (
          <p>
            Se consultará a {model}. Puede consumir cuota. Usa /computer sin
            texto para el ensayo local.
          </p>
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
          <ModelPicker
            picker={picker}
            resetHistory={resetHistory}
            command={command}
            disabled={busy || !!key}
          />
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
            <ClockPermissions
              mode={mode}
              disabled={!ready || busy || !!key}
              change={async (value) => {
                setBusy(true);
                try {
                  setMode((await api.clockProfile(value)).mode);
                } catch (e) {
                  report(reason(e));
                } finally {
                  setBusy(false);
                }
              }}
            />
            <Summary picker={picker} disabled={busy || !!key} />
            {external && (
              <button
                className="chooseHistory"
                disabled={busy || !!key}
                aria-expanded={picking}
                onClick={() => expand(!picking)}
              >
                Contexto{extra ? " · " + extra : ""}
              </button>
            )}
            <div className="grow" />
            <button
              className="send"
              title={
                key
                  ? "Detener"
                  : picker.team && !slash
                    ? "Configurar objetivo"
                    : external && !slash && (strict || extra)
                      ? "Revisar envío"
                      : "Enviar"
              }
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
          {disputed
            ? "Borrador en conflicto"
            : saving
              ? "Borrador pendiente"
              : slash
                ? "Comando local"
                : picker.team
                  ? "Revisar antes de iniciar /goal"
                  : external
                    ? extra
                      ? "Revisar · " +
                        [
                          selected.length && selected.length + " turnos",
                          attachments.length &&
                            attachments.length + " adjuntos",
                          recall.trim() && "recuerdos",
                        ]
                          .filter(Boolean)
                          .join(" · ")
                      : strict
                        ? "Solo mensaje · confirmar"
                        : "Solo el mensaje actual"
                    : "Sin consumo de cuota"}
        </footer>
      </div>
    </>
  );
}
