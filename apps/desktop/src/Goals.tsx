import { goalFiles } from "./goalFiles";
import { useEffect, useState, useRef } from "react";
import { trackWork, Client, reason } from "./platform";
import "./goals.css";

import type { Settings } from "./Preferences";
import type { Picker } from "./ModelPicker";
type Status = {
  state: string;
  retry_at?: number;
  view: {
    objective: string;
    plan?: { task: string; files: string[]; after: number[] }[];
    phase: string;
    reserve_protected?: boolean;
    actions: string[];
    progress: {
      events: number;
      quota_calls: number;
      completed?: number;
      total?: number;
    };
  };
};
const labels: Record<string, string> = {
  pause: "Pausar",
  continue: "Reanudar",
  cancel: "Cancelar objetivo",
  show: "Ver propuesta",
  approve: "Aprobar",
  reject: "Rechazar",
  apply: "Aplicar",
  reconcile: "Revisar recuperación",
};
const phases: Record<string, string> = {
  queued: "En cola",
  planning: "Planificando",
  running: "En curso",
  ready: "Preparado",
  executing: "Ejecutando",
  reviewing: "Revisando",
  repairing: "Reparando",
  diagnosing: "Diagnosticando",
  approval: "Pendiente de aprobación",
  application: "Pendiente de aplicación",
  applying: "Aplicando",
  applied: "Aplicado",
  rejected: "Rechazado",
  cancelled: "Cancelado",
  failed: "Fallido",
  manual_pause: "Pausado",
  quota: "Esperando cuota",
  quota_hold: "Pausado por cuota",
  stalled: "Sin progreso",
  reconcile: "Aplicación incierta",
  unavailable: "Recuperación no disponible",
  awaiting_coordinator: "Esperando coordinador",
  dispatch_uncertain: "Envío sin confirmar",
  resume_plan: "Plan pendiente",
};

export function Goals({
  project,
  onApplied,
  picker,
  preferences,
  api,
  thread,
  initial,
  request,
}: {
  project: string;
  onApplied: () => void;
  picker: Picker;
  preferences?: Settings;
  api: Client;
  thread: string;
  initial?: number;
  request?: { task: string; fromComposer?: boolean };
}) {
  const [quota, setQuota] = useState("");
  const [goal, setGoal] = useState(initial);
  const [status, setStatus] = useState<Status>();
  const [busy, setBusy] = useState(false);
  const [error, report] = useState("");
  const [form, edit] = useState(false);
  const [open, expand] = useState(true);
  const { lead, worker, review } = picker.selection;
  const selected = lead && worker && review;
  const mode = preferences?.mode;
  const valid = !!selected && mode?.mode !== "direct";
  const [task, setTask] = useState("");
  const [key, newKey] = useState("");
  const view = status?.view;
  const notified = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (goal && view?.phase === "applied" && notified.current !== goal) {
      notified.current = goal;
      onApplied();
    }
  }, [goal, view?.phase, onApplied]);
  const done =
    view && ["failed", "cancelled", "applied", "rejected"].includes(view.phase);
  useEffect(() => {
    trackWork(project, "goal:" + thread, busy || (!!goal && !done));
  }, [project, thread, goal, busy, done]);
  async function setup(text: string) {
    setBusy(true);
    report("");
    try {
      const { mode } = await api.goal<{ mode?: { team?: unknown } }>({
        action: "setup",
        thread,
      });
      if (mode && !mode.team)
        throw Error(
          "Este proyecto utiliza modo directo. Configura un equipo en Equipo del proyecto para usar /goal.",
        );
      if (!valid) picker.show(true);
      setQuota("");
      setTask(text);
      newKey(crypto.randomUUID());
      edit(true);
    } catch (e) {
      report(reason(e));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    if (!request) return;
    expand(true);
    if (busy) {
      report("Espera a que termine la operación.");
      return;
    }
    const control: Record<string, string> = {
      pause: "pause",
      resume: "continue",
      clear: "cancel",
      cancel: "cancel",
      status: "status",
    };
    if (!request.fromComposer && Object.hasOwn(control, request.task)) {
      if (!goal || form) {
        report("No hay un objetivo en ejecución.");
        return;
      }
      void act(control[request.task]);
      return;
    }
    if (!request.fromComposer && request.task === "edit") {
      if (!form) report("Solo se puede editar un objetivo antes de iniciarlo.");
      return;
    }
    if (form) {
      if (request.task) setTask(request.task);
      return;
    }
    if (!goal || (done && request.task)) void setup(request.task);
    else if (request.task)
      report(
        "Termina el objetivo actual o crea otro chat para iniciar uno nuevo.",
      );
  }, [request]);
  useEffect(() => {
    if (!goal || busy || form || done) return;
    let live = true,
      timer = 0;
    async function refresh() {
      try {
        const result = await api.goal<Status>({
          thread,
          goal,
          action: "status",
        });
        if (!live) return;
        setStatus(result);
        if (["running", "queued", "paused", "applying"].includes(result.state))
          timer = window.setTimeout(
            refresh,
            result.state === "paused" ? 4000 : 1000,
          );
      } catch (e) {
        if (live) report(reason(e));
      }
    }
    void refresh();
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [goal, busy, form, done]);
  async function act(action: string, fields: Record<string, unknown> = {}) {
    setBusy(true);
    report("");
    try {
      if (action === "run") {
        const result = await api.goal<{ goal: number; cancelled?: boolean }>({
          action,
          thread,
          key,
          ...fields,
        });
        if (!result.cancelled) {
          setStatus(undefined);
          setGoal(result.goal);
          edit(false);
        }
      } else setStatus(await api.goal<Status>({ action, goal, thread }));
    } catch (e) {
      const code = e instanceof Error ? e.message : String(e);
      if (action === "reconcile" && ["patch_conflict", "operation_uncertain"].includes(code)) {
        report("No se pudo confirmar la recuperación. Actualiza el estado y vuelve a revisar los archivos.");
        return;
      }
      report(
        action === "run" &&
          quota &&
          ["unsupported_role", "provider_unavailable"].includes(code)
          ? "Comprueba las instancias de todas las funciones en /usage. La gestión automática admite Codex, Claude Code y modelos registrados de OpenCode Go."
          : reason(e),
      );
    } finally {
      setBusy(false);
    }
  }
  if (!goal && !form && !error && !busy) return null;
  return (
    <div role="region" aria-label="Objetivo autónomo" className="goals">
      <button
        className="goalTitle"
        aria-expanded={open}
        onClick={() => expand(!open)}
      >
        {open ? "⌄" : "›"} Objetivo {goal && !form ? "#" + goal : ""} ·{" "}
        {form
          ? "Configurar"
          : view
            ? (phases[view.phase] ?? view.phase)
            : "Conectando…"}
      </button>
      {open && (
        <>
          {error && (
            <p role="alert">
              {error}{" "}
              <button
                disabled={busy}
                onClick={() => {
                  report("");
                  if (goal) void act("status");
                }}
              >
                Aceptar
              </button>
            </p>
          )}
          {form ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                if (!valid || !lead || !worker || !review) {
                  picker.show(true);
                  return;
                }
                const fields = Object.fromEntries(
                  new FormData(e.currentTarget),
                );
                void act("run", {
                  ...fields,
                  coordinatorEffort: lead.effort,
                  workerEffort: worker.effort,
                  reviewAdapter: review.entry.adapter,
                  reviewModel: review.entry.model,
                  reviewEffort: review.effort,
                  task: task.trim(),
                  files: goalFiles(String(fields.files)),
                  context: goalFiles(String(fields.context ?? "")),
                  parallel: Number(fields.parallel),
                  budget: Number(fields.budget),
                  verification: fields.verification,
                  quota,
                  important: fields.important === "on",
                  cost: Math.round(Number(fields.cost ?? 1) * 100),
                });
              }}
            >
              <fieldset disabled={busy}>
                <label>
                  Objetivo
                  <textarea
                    required
                    value={task}
                    onChange={(e) => setTask(e.target.value)}
                  />
                </label>
                <label>
                  Archivos editables · una ruta relativa por línea
                  <textarea
                    required
                    name="files"
                    placeholder={
                      "src/lib.rs\ntest:tests/example.rs\n+src/new.rs"
                    }
                  />
                  <small>
                    Usa test: para editar una prueba y + para crear un archivo
                    en una carpeta existente. Swift requiere legion-swift.json y
                    TypeScript requiere dependencias instaladas con npm ci.
                    Revisa las diferencias antes de aplicar.
                  </small>
                </label>
                <details>
                  <summary>Delegación, contexto y memoria</summary>
                  <label>
                    Reparto
                    <select name="delegation" defaultValue="auto">
                      <option value="auto">Automático</option>
                      <option value="propose">Revisar el plan antes de ejecutar</option>
                      <option value="adaptive">Adaptativo según complejidad y presupuesto</option>
                    </select>
                  </label>
                  <label>
                    Tareas simultáneas como máximo
                    <select name="parallel" defaultValue="1">
                      {[1, 2, 3, 4].map((n) => <option key={n}>{n}</option>)}
                    </select>
                  </label>
                  <small>
                    Con cuota gestionada se ejecuta una tarea por turno. Con cuota o
                    verificación asistida, el modo adaptativo pasa a automático.
                    Las dependencias y las escrituras coincidentes se ejecutan en orden.
                  </small>
                  <label>
                    Contexto de solo lectura · una ruta por línea
                    <textarea name="context" placeholder="src/contrato.rs" />
                  </label>
                  <label>
                    Buscar en la memoria del proyecto
                    <input name="recall" placeholder="Opcional" />
                  </label>
                  <small>
                    Coordinación y ejecución comparten el contexto y los recuerdos
                    seleccionados. Cada tarea puede leer los archivos modificados por
                    sus dependencias directas. Un revisor externo recibe el objetivo,
                    las diferencias y las pruebas.
                  </small>
                </details>
                {valid && lead && worker && review ? (
                  <>
                    <input
                      type="hidden"
                      name="coordinator"
                      value={lead.entry.adapter}
                    />
                    <input
                      type="hidden"
                      name="worker"
                      value={worker.entry.adapter}
                    />
                    <input
                      type="hidden"
                      name="planner"
                      value={lead.entry.model}
                    />
                    <input
                      type="hidden"
                      name="model"
                      value={worker.entry.model}
                    />
                    <button
                      type="button"
                      className="goalTeam"
                      onClick={() => picker.show(true)}
                    >
                      {lead.entry.name} → {worker.entry.name} →{" "}
                      {review.entry.name}
                    </button>
                  </>
                ) : (
                  <button type="button" onClick={() => picker.show(true)}>
                    Selecciona los tres modelos del equipo
                  </button>
                )}
                <label>
                  Límite de llamadas · 10 min
                  <input
                    type="number"
                    min="3"
                    max="10"
                    defaultValue="6"
                    name="budget"
                    required
                  />
                </label>
                <label>
                  Verificación
                  <select name="verification" defaultValue="auto">
                    <option value="auto">Automática</option>
                    <option value="manual">Manual · .daedalus/legion.json</option>
                    <option value="assisted">Asistida · coordinador</option>
                  </select>
                </label>
                <label>
                  Gestión de cuota
                  <select
                    name="quota"
                    value={quota}
                    onChange={(e) => setQuota(e.target.value)}
                  >
                    <option value="">Manual</option>
                    <option value="balanced">Equilibrada · reserva 10 %</option>
                    <option value="saving">Ahorro · reserva 25 %</option>
                    <option value="night">Nocturna · 22–06 UTC</option>
                  </select>
                </label>
                {quota && (
                  <>
                    <label>
                      Consumo estimado por intento (%)
                      <input
                        type="number"
                        min="0.01"
                        max="100"
                        step="0.01"
                        name="cost"
                        required
                        defaultValue="1"
                      />
                    </label>
                    <label>
                      <span>
                        <input type="checkbox" name="important" /> Prioridad
                        alta
                      </span>
                    </label>
                    <small>
                      Requiere autorización e instancias compatibles en /usage.
                      Legion podrá consultar saldos, pausar y reanudar
                      automáticamente. La prioridad respeta la reserva.
                    </small>
                  </>
                )}
                <small>
                  {picker.saved
                    ? "Equipo del proyecto"
                    : "Se guardará el equipo al confirmar"}{" "}
                  · Sin historial del chat
                </small>
                <div>
                  <button type="button" onClick={() => edit(false)}>
                    Descartar
                  </button>
                  <button type="submit" disabled={!valid}>
                    Revisar e iniciar
                  </button>
                </div>
              </fieldset>
            </form>
          ) : (
            view && (
              <>
                <p>{view.objective}</p>
                {view.plan && (
                  <section>
                    <strong>Plan propuesto · revisa antes de reanudar</strong>
                    <ol>
                      {view.plan.map((step, index) => (
                        <li key={index}>
                          {step.task} · {step.files.join(", ")}
                          {step.after.length > 0 &&
                            " · depende de " + step.after.map((i) => i + 1).join(", ")}
                        </li>
                      ))}
                    </ol>
                  </section>
                )}
                {view.reserve_protected && (
                  <small>
                    Reserva protegida · La siguiente llamada superaría el saldo
                    disponible para esta tarea.
                  </small>
                )}
                {status?.retry_at && (
                  <small>
                    Próxima comprobación ·{" "}
                    {new Date(status.retry_at * 1000).toLocaleString("es-ES")}
                  </small>
                )}
                <small>
                  {view.progress.total
                    ? view.progress.completed +
                      " / " +
                      view.progress.total +
                      " tareas · "
                    : ""}
                  {view.progress.events} eventos
                  {view.progress.quota_calls > 0
                    ? ` · Llamadas del gestor de cuotas · ${view.progress.quota_calls}`
                    : " · Sin datos de consumo del gestor de cuotas"}
                </small>
                <div>
                  {view.actions.map((a) => {
                    const action = a.split(".")[1];
                    return (
                      labels[action] && (
                        <button
                          key={a}
                          data-action={action}
                          disabled={busy}
                          onClick={() => act(action)}
                        >
                          {labels[action]}
                        </button>
                      )
                    );
                  })}
                  {done ? (
                    <button onClick={() => setup("")} disabled={busy}>
                      Nuevo objetivo
                    </button>
                  ) : (
                    <button disabled={busy} onClick={() => act("status")}>
                      Actualizar
                    </button>
                  )}
                </div>
              </>
            )
          )}
        </>
      )}
    </div>
  );
}
