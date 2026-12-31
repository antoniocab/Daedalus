import { useEffect, useRef, useState } from "react";
import {
  Users,
  SlidersHorizontal,
  Boxes,
  X,
  RefreshCw,
  Gauge,
} from "lucide-react";
import { Client, reason } from "./platform";
import "./preferences.css";
import { Usage } from "./Usage";

export type Team = {
  coordinator: string;
  role: "participate" | "coordinate_only";
  workers: string[];
  default_worker?: string;
};
type Level = string | null;
type Native = {
  model: string;
  executor: string | null;
  role: Team["role"];
  effort: Level;
  executor_effort: Level;
};
type Mode =
  | { mode: "team"; team: Team }
  | { mode: "direct"; agent: string; native?: Native | null };
type Policy = {
  automatic: boolean;
  levels: Level[];
  executor_levels: Level[] | null;
  manual: { effort: Level; executor_effort: Level };
};
type Profile = {
  chat_efforts: string[];
  direct: boolean;
  assign: boolean;
  review: boolean;
  propose_edits: boolean;
  delivery: string;
  evidence: string;
  resume_from_log: boolean;
  cancel_turn: boolean;
};
export type Models = Record<string, string>;
export type Settings = {
  mode: Mode | null;
  profiles: Record<string, Profile>;
  runtime: Record<string, string>;
  models: Models;
  effort: Policy;
};
export const names: Record<string, string> = {
  opencode: "OpenCode",
  codex: "Codex",
  claude: "Claude Code",
  api: "API compatible",
  cabra: "Cabra",
  antigravity: "Antigravity",
  deepseek: "DeepSeek CLI",
  ollama: "Ollama",
};
export function eligible(t: Team) {
  const ids = t.workers.filter((w) => w !== t.coordinator);
  if (t.role === "participate") ids.push(t.coordinator);
  return [...new Set(ids)];
}
const availability: Record<string, string> = {
  builtin: "Integrado",
  configured: "Configurada",
  located: "CLI detectada",
  missing: "Sin detectar",
};
const tabs = {
  agents: "Equipo",
  providers: "Proveedores",
  effort: "Esfuerzo",
  usage: "Cuotas",
};
export type Pane = keyof typeof tabs;
function level(value: Level, update: (s: Level) => void) {
  return (
    <select
      value={value ?? ""}
      onChange={(e) => update(e.target.value || null)}
    >
      {["", "low", "medium", "high", "xhigh", "max"].map((id, i) => (
        <option key={id} value={id}>
          {["Por defecto", "Bajo", "Medio", "Alto", "Muy alto", "Máximo"][i]}
        </option>
      ))}
    </select>
  );
}
const emptyNative: Native = {
  model: "",
  executor: null,
  role: "coordinate_only",
  effort: null,
  executor_effort: null,
};
const emptyTeam: Team = {
  coordinator: "opencode",
  workers: ["codex"],
  role: "coordinate_only",
};
export function Preferences({
  api,
  project,
  start,
  close,
  changed,
}: {
  api: Client;
  project: string;
  start: Pane;
  close: () => void;
  changed: (s: Settings) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [pane, show] = useState(start);
  const [saved, setSaved] = useState<Settings>();
  const [busy, setBusy] = useState(true);
  const [error, report] = useState("");
  const [notice, notify] = useState("");
  const [team, setTeam] = useState(emptyTeam);
  const [direct, solo] = useState(false);
  const [agent, select] = useState("codex");
  const [native, setNative] = useState<Native>(emptyNative);
  const [models, setModels] = useState<Models>({});
  const [policy, setPolicy] = useState<Policy>();
  const [dirty, mark] = useState(false);
  const [discard, ask] = useState(false);
  async function load() {
    setBusy(true);
    report("");
    notify("");
    try {
      const s = await api.preferences<Settings>({ action: "get" });
      setSaved(s);
      setModels(s.models);
      setPolicy(s.effort);
      solo(s.mode?.mode === "direct");
      setTeam(s.mode?.mode === "team" ? s.mode.team : emptyTeam);
      select("codex");
      setNative(emptyNative);
      if (s.mode?.mode === "direct") {
        select(s.mode.agent);
        if (s.mode.native) setNative(s.mode.native);
      }
      mark(false);
    } catch (e) {
      report(reason(e));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    const d = dialog.current!;
    d.showModal();
    void load();
    return () => d.close();
  }, []);
  const profiles = saved?.profiles ?? {};
  const ids = Object.keys(profiles).sort(
    (a, b) =>
      Number(profiles[b].assign) - Number(profiles[a].assign) ||
      (names[a] ?? a).localeCompare(names[b] ?? b),
  );
  const options = (list: string[]) =>
    list.map((id) => (
      <option value={id} key={id}>
        {names[id] ?? id}
      </option>
    ));
  const workers = ids.filter((id) => profiles[id].propose_edits);
  const leaders = ids.filter(
    (id) => profiles[id].assign && profiles[id].review,
  );
  const pool = eligible(team);
  const invalid =
    !direct &&
    (!pool.length ||
      !leaders.includes(team.coordinator) ||
      pool.some((id) => !workers.includes(id)));
  const update = (patch: Partial<Team>) => {
    const next = { ...team, ...patch };
    next.workers = next.workers.filter((id) => id !== next.coordinator);
    if (!eligible(next).includes(next.default_worker ?? ""))
      delete next.default_worker;
    setTeam(next);
  };
  async function save() {
    if (!saved || !policy || busy) return;
    setBusy(true);
    report("");
    notify("");
    try {
      if (pane === "agents") {
        const mode: Mode = direct
          ? {
              mode: "direct",
              agent,
              native:
                agent === "claude" && native.model.trim()
                  ? {
                      ...native,
                      model: native.model.trim(),
                      executor: native.executor?.trim() || null,
                      executor_effort: native.executor?.trim()
                        ? native.executor_effort
                        : null,
                      role: native.executor?.trim()
                        ? native.role
                        : "coordinate_only",
                    }
                  : null,
            }
          : {
              mode: "team",
              team: {
                ...team,
                workers: team.workers.filter((w) => w !== team.coordinator),
              },
            };
        await api.preferences({
          action: "set_mode",
          expected: saved.mode,
          value: mode,
        });
      } else if (pane === "providers") {
        const values = Object.fromEntries(
          Object.entries(models)
            .filter(([, v]) => v.trim())
            .map(([k, v]) => [k, v.trim()]),
        );
        await api.preferences({
          action: "save_models",
          models: values,
          expected: saved.models,
        });
      } else
        await api.preferences({
          action: "effort",
          expected: saved.effort,
          value: policy,
        });
      mark(false);
      const fresh = await api.preferences<Settings>({ action: "get" });
      setSaved(fresh);
      setModels(fresh.models);
      setPolicy(fresh.effort);
      changed(fresh);
      if (fresh.mode?.mode === "direct")
        setNative(fresh.mode.native ?? emptyNative);
      if (fresh.mode?.mode === "team") setTeam(fresh.mode.team);
      notify("Guardado en " + project);
    } catch (e) {
      report(reason(e));
    } finally {
      setBusy(false);
    }
  }
  const exit = () => {
    if (!busy) {
      if (dirty) ask(true);
      else close();
    }
  };
  const unavailable = [team.coordinator, ...pool].filter(
    (id) => saved?.runtime[id] === "missing",
  );
  return (
    <dialog
      className="preferences"
      ref={dialog}
      aria-label="Configuración del proyecto"
      onCancel={(e) => {
        e.preventDefault();
        exit();
      }}
      onKeyDown={(e) => e.stopPropagation()}
    >
      <div className="prefHead">
        <strong>{project}</strong>
        <span>Configuración del proyecto</span>
        <button aria-label="Cerrar ajustes" disabled={busy} onClick={exit}>
          <X />
        </button>
      </div>
      <div className="prefTabs">
        {(Object.keys(tabs) as Pane[]).map((id, i) => {
          const Icon = [Users, Boxes, SlidersHorizontal, Gauge][i];
          return (
            <button
              key={id}
              data-pane={id}
              aria-pressed={pane === id}
              disabled={busy || dirty}
              onClick={() => {
                show(id);
                notify("");
                report("");
              }}
            >
              <Icon />
              {tabs[id]}
            </button>
          );
        })}
      </div>
      {pane === "usage" ? (
        saved || error ? (
          <Usage api={api} models={models} lock={setBusy} />
        ) : (
          <p>Abriendo cuotas…</p>
        )
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void save();
          }}
          onChange={() => {
            mark(true);
            ask(false);
            notify("");
            report("");
          }}
        >
          <fieldset disabled={busy} key={pane}>
            {saved && policy && (
              <>
                {pane === "agents" && (
                  <>
                    <div className="prefModes">
                      {["En equipo", "Directo"].map((label, i) => (
                        <label key={label}>
                          <input
                            type="radio"
                            name="mode"
                            value={i ? "direct" : "team"}
                            checked={direct === !!i}
                            onChange={() => solo(!!i)}
                          />
                          {label}
                        </label>
                      ))}
                    </div>
                    {direct ? (
                      <>
                        <label>
                          Agente directo
                          <select
                            name="directAgent"
                            value={agent}
                            onChange={(e) => select(e.target.value)}
                          >
                            {options(ids.filter((id) => profiles[id].direct))}
                          </select>
                        </label>
                        <p>
                          Configura el lanzador de Legion. El chat conserva su
                          propio selector y los objetivos autónomos requieren el
                          modo en equipo.
                        </p>
                        {agent === "claude" && (
                          <>
                            <label>
                              Modelo principal
                              <input
                                name="primaryModel"
                                placeholder="Por defecto de Claude Code"
                                value={native.model}
                                onChange={(e) =>
                                  setNative({
                                    ...native,
                                    model: e.target.value,
                                  })
                                }
                              />
                            </label>
                            {native.model.trim() && (
                              <>
                                <label>
                                  Esfuerzo principal
                                  {level(native.effort, (v) =>
                                    setNative({ ...native, effort: v }),
                                  )}
                                </label>
                                <label>
                                  Ejecutor opcional
                                  <input
                                    name="nativeWorker"
                                    placeholder="sonnet"
                                    value={native.executor ?? ""}
                                    onChange={(e) =>
                                      setNative({
                                        ...native,
                                        executor: e.target.value || null,
                                      })
                                    }
                                  />
                                </label>
                                {native.executor && (
                                  <>
                                    <label>
                                      Esfuerzo del ejecutor
                                      {level(native.executor_effort, (v) =>
                                        setNative({
                                          ...native,
                                          executor_effort: v,
                                        }),
                                      )}
                                    </label>
                                    <label>
                                      <input
                                        type="checkbox"
                                        checked={native.role === "participate"}
                                        onChange={(e) =>
                                          setNative({
                                            ...native,
                                            role: e.target.checked
                                              ? "participate"
                                              : "coordinate_only",
                                          })
                                        }
                                      />
                                      Permitir que el principal también ejecute
                                    </label>
                                  </>
                                )}
                              </>
                            )}
                          </>
                        )}
                      </>
                    ) : (
                      <>
                        <label>
                          Coordina y revisa
                          <select
                            name="leader"
                            value={team.coordinator}
                            onChange={(e) =>
                              update({ coordinator: e.target.value })
                            }
                          >
                            {options(leaders)}
                          </select>
                        </label>
                        <label>
                          <input
                            name="participate"
                            type="checkbox"
                            checked={team.role === "participate"}
                            onChange={(e) =>
                              update({
                                role: e.target.checked
                                  ? "participate"
                                  : "coordinate_only",
                              })
                            }
                          />
                          Permitir que el coordinador también ejecute
                        </label>
                        <h3>Ejecutores disponibles para /goal</h3>
                        <div className="prefWorkers">
                          {workers
                            .filter((w) => w !== team.coordinator)
                            .map((w) => (
                              <label key={w}>
                                <input
                                  type="checkbox"
                                  name="worker"
                                  value={w}
                                  checked={team.workers.includes(w)}
                                  onChange={(e) =>
                                    update({
                                      workers: e.target.checked
                                        ? [...team.workers, w]
                                        : team.workers.filter((id) => id !== w),
                                    })
                                  }
                                />
                                {names[w] ?? w}
                                <small>{availability[saved.runtime[w]]}</small>
                              </label>
                            ))}
                        </div>
                        <label>
                          Ejecutor predeterminado
                          <select
                            name="preferred"
                            value={team.default_worker ?? ""}
                            onChange={(e) =>
                              update({
                                default_worker: e.target.value || undefined,
                              })
                            }
                          >
                            <option value="">
                              {pool.length === 1
                                ? "Único disponible"
                                : "Elegir en cada objetivo"}
                            </option>
                            {options(pool)}
                          </select>
                        </label>
                        {invalid ? (
                          <p role="alert">
                            Selecciona un coordinador y al menos un ejecutor
                            compatible.
                          </p>
                        ) : (
                          !!unavailable.length && (
                            <p>
                              Falta configurar o instalar{" "}
                              {Array.from(new Set(unavailable))
                                .map((id) => names[id])
                                .join(", ")}
                              . Puedes guardar el equipo antes de conectarlo.
                            </p>
                          )
                        )}
                        <p>
                          El proveedor del chat se elige por separado. Guardar
                          no inicia modelos ni modifica objetivos en curso.
                        </p>
                      </>
                    )}
                  </>
                )}
                {pane === "providers" && (
                  <>
                    <p>
                      Detección local de Legion. No comprueba cuentas, cuotas ni
                      acceso al modelo. Los identificadores son opcionales y se
                      guardan en este Mac por proyecto. Separa varios modelos
                      con comas, con el predeterminado primero. No introduzcas
                      claves.
                    </p>
                    {ids.map((id) => {
                      const p = profiles[id],
                        chat =
                          p.delivery !== "unavailable" &&
                          p.resume_from_log &&
                          p.cancel_turn;
                      return (
                        <div
                          key={id}
                          className="prefProvider"
                          data-provider={id}
                        >
                          <div>
                            <strong>{names[id] ?? id}</strong>{" "}
                            <small>
                              {availability[saved.runtime[id]] ?? "Pendiente"}
                            </small>
                            <p>
                              {[
                                chat && "Chat",
                                p.assign && p.review && "Coordinación",
                                p.propose_edits && "Ejecución",
                                p.evidence === "launcher_only" &&
                                  "Solo lanzador",
                                id === "ollama" && "Usa API compatible",
                              ]
                                .filter(Boolean)
                                .join(" · ")}
                            </p>
                          </div>
                          {chat && id !== "cabra" && (
                            <input
                              name={"model-" + id}
                              aria-label={"Modelo de " + names[id]}
                              autoComplete="off"
                              spellCheck={false}
                              placeholder={
                                id === "opencode"
                                  ? "opencode-go/…"
                                  : "ID del modelo"
                              }
                              value={models[id] ?? ""}
                              onChange={(e) =>
                                setModels({ ...models, [id]: e.target.value })
                              }
                            />
                          )}
                        </div>
                      );
                    })}
                  </>
                )}
                {pane === "effort" && (
                  <>
                    <label>
                      <input
                        name="automatic"
                        type="checkbox"
                        checked={policy.automatic}
                        onChange={(e) =>
                          setPolicy({ ...policy, automatic: e.target.checked })
                        }
                      />
                      Ajustar según la complejidad de la tarea
                    </label>
                    <p>
                      Se aplica a las tareas gestionadas por Legion. Cada
                      proveedor admite niveles distintos. El chat mantiene su
                      propia configuración.
                    </p>
                    {policy.automatic ? (
                      <>
                        <label>
                          <input
                            type="checkbox"
                            checked={!!policy.executor_levels}
                            onChange={(e) =>
                              setPolicy({
                                ...policy,
                                executor_levels: e.target.checked
                                  ? [...policy.levels]
                                  : null,
                              })
                            }
                          />
                          Escala independiente para el ejecutor
                        </label>
                        {(["levels", "executor_levels"] as const).map(
                          (k) =>
                            policy[k] && (
                              <div key={k}>
                                <h3>
                                  {k === "levels" ? "Principal" : "Ejecutor"}
                                </h3>
                                {policy[k].map((v, i) => (
                                  <label key={i}>
                                    {["Simple", "Estándar", "Compleja"][i]}
                                    {level(v, (s) =>
                                      setPolicy({
                                        ...policy,
                                        [k]: policy[k]!.map((old, n) =>
                                          i === n ? s : old,
                                        ),
                                      }),
                                    )}
                                  </label>
                                ))}
                              </div>
                            ),
                        )}
                      </>
                    ) : (
                      <>
                        <label>
                          Principal
                          {level(policy.manual.effort, (v) =>
                            setPolicy({
                              ...policy,
                              manual: { ...policy.manual, effort: v },
                            }),
                          )}
                        </label>
                        <label>
                          Ejecutor
                          {level(policy.manual.executor_effort, (v) =>
                            setPolicy({
                              ...policy,
                              manual: { ...policy.manual, executor_effort: v },
                            }),
                          )}
                        </label>
                      </>
                    )}
                  </>
                )}
              </>
            )}
          </fieldset>
          <div className="prefActions">
            {discard ? (
              <>
                <span>¿Descartar cambios?</span>
                <button type="button" onClick={() => ask(false)}>
                  Volver
                </button>
                <button type="button" onClick={close}>
                  Descartar
                </button>
              </>
            ) : (
              <>
                <button
                  type="button"
                  title="Volver a leer los ajustes"
                  disabled={busy}
                  onClick={load}
                >
                  <RefreshCw />
                  {dirty ? "Restablecer" : "Actualizar"}
                </button>
                <span role={error ? "alert" : "status"}>
                  {error ||
                    notice ||
                    (busy
                      ? "Procesando…"
                      : dirty
                        ? "Guarda o restablece antes de cambiar de sección."
                        : "")}
                </span>
                <button
                  type="submit"
                  disabled={
                    !saved || busy || (pane === "agents" ? invalid : !dirty)
                  }
                >
                  Guardar
                </button>
              </>
            )}
          </div>
        </form>
      )}
    </dialog>
  );
}
