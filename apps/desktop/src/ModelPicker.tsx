import { useState } from "react";
import { ChevronUp, Users, Sparkles, Gauge, Settings2 } from "lucide-react";
import { type Settings, type Pane, eligible, names } from "./Preferences";
import "./picker.css";

const labels = {
  direct: "Modelo",
  lead: "Coordina",
  worker: "Ejecuta",
  review: "Revisa",
};
type Role = keyof typeof labels;
const roles: Role[] = ["lead", "worker", "review"];
const levels: Record<string, string> = {
  default: "Predeterminado",
  auto: "Auto",
  low: "Bajo",
  medium: "Medio",
  high: "Alto",
};
type Entry = {
  adapter: string;
  model: string;
  name: string;
  efforts: string[];
};
type Choice = { entry: Entry; effort: string };
export type Selection = Record<Role, Choice | undefined>;
const local: Entry = {
  adapter: "cabra",
  model: "",
  name: "Ensayo local",
  efforts: [],
};
const localChoice = { entry: local, effort: "default" };
function catalog(settings?: Settings) {
  const entries: Entry[] = [];
  if (!settings) return entries;
  const add = (adapter: string, model: string) => {
    const profile = settings.profiles[adapter];
    if (
      !model ||
      !profile?.resume_from_log ||
      !profile.cancel_turn ||
      profile.delivery === "unavailable" ||
      entries.some((e) => e.adapter === adapter && e.model === model)
    )
      return;
    const name =
      adapter === "opencode" ? model.replace(/^opencode(-go)?\//, "") : model;
    const allowed = profile.chat_efforts ?? [];
    entries.push({
      adapter,
      model,
      name,
      efforts: allowed.length ? ["default", "auto", ...allowed] : [],
    });
  };
  for (const [id, value] of Object.entries(settings.models))
    for (const model of value.split(",")) add(id, model.trim());
  if (settings.mode?.mode === "direct" && settings.mode.native) {
    const n = settings.mode.native;
    add(settings.mode.agent, n.model);
    if (n.executor) add(settings.mode.agent, n.executor);
  }
  return entries;
}
const same = (a: Entry, b: Entry) =>
  a.adapter === b.adapter && a.model === b.model;
function effortFor(entry: Entry, level?: string | null) {
  return level && entry.efforts.includes(level) ? level : "default";
}
export function usePicker(settings?: Settings) {
  const [team, setTeam] = useState(false);
  const [open, expand] = useState(false);
  const [custom, change] = useState<Partial<Selection>>({});
  const [pending, resolve] = useState<Partial<Record<Role, string>>>({});
  const [note, say] = useState("");
  const entries = catalog(settings);
  const mode = settings?.mode;
  const saved = mode?.mode === "team" ? mode.team : undefined;
  const workers = saved ? eligible(saved) : [];
  function available(role: Role) {
    if (role === "direct") return [local, ...entries];
    return entries.filter((e) => {
      const p = settings!.profiles[e.adapter];
      if (role === "lead")
        return (
          p.assign &&
          p.review &&
          (!saved || [saved.coordinator, ...workers].includes(e.adapter))
        );
      if (role === "worker")
        return (
          p.propose_edits &&
          (!saved ||
            (workers.includes(e.adapter) &&
              (saved.role === "participate" ||
                e.adapter !==
                  (custom.lead?.entry.adapter ?? saved.coordinator))))
        );
      return (
        p.review &&
        (!saved || [saved.coordinator, ...workers].includes(e.adapter))
      );
    });
  }
  function current(role: Role): Choice | undefined {
    const pool = available(role),
      prev = custom[role];
    if (pending[role]) return;
    if (prev) {
      const entry = pool.find((e) => same(e, prev.entry));
      if (!entry || effortFor(entry, prev.effort) !== prev.effort) return;
      return { entry, effort: prev.effort };
    }
    if (role === "direct") {
      if (mode?.mode !== "direct") return localChoice;
      const entry = pool.find(
        (e) =>
          e.adapter === mode.agent &&
          (!mode.native?.model || e.model === mode.native.model),
      );
      return entry
        ? { entry, effort: effortFor(entry, mode.native?.effort) }
        : undefined;
    }
    const id =
      role === "worker"
        ? (saved?.default_worker ??
          (workers.length === 1 ? workers[0] : undefined))
        : saved?.coordinator;
    const entry = pool.find((e) => e.adapter === id);
    if (!entry) return;
    const policy = settings!.effort;
    return {
      entry,
      effort: effortFor(
        entry,
        policy.automatic
          ? "auto"
          : role === "worker"
            ? policy.manual.executor_effort
            : policy.manual.effort,
      ),
    };
  }
  const selection: Selection = {
    direct: current("direct"),
    lead: current("lead"),
    worker: current("worker"),
    review: current("review"),
  };
  function set(role: Role, entry: Entry, requested?: string) {
    const old = requested ?? selection[role]?.effort;
    const effort = effortFor(entry, old);
    say(
      old && old !== effort
        ? labels[role] +
            " · Esfuerzo ajustado a " +
            (entry.efforts.length ? "Predeterminado" : "fijo")
        : "",
    );
    change((c) => ({ ...c, [role]: { entry, effort } }));
    resolve((c) => ({ ...c, [role]: undefined }));
  }
  const show = (useTeam: boolean) => {
    setTeam(useTeam);
    expand(true);
    say("");
  };
  return {
    open,
    expand,
    team,
    show,
    selection,
    available,
    pending,
    resolve,
    note,
    set,
    saved,
    valid: team
      ? roles.every((k) => selection[k]) && mode?.mode !== "direct"
      : !!selection.direct,
    reset: () => {
      change({});
      resolve({});
      say("");
    },
  };
}
export type Picker = ReturnType<typeof usePicker>;
export function Summary({
  picker: p,
  disabled,
}: {
  picker: Picker;
  disabled: boolean;
}) {
  const { direct, lead, worker, review } = p.selection;
  const team = p.team && lead && worker && review
    ? [lead, worker, review]
    : undefined;
  const summary = p.team
    ? team ? `Equipo · ${team[0].entry.name} +2` : "Equipo · Configurar"
    : direct
      ? ["Directo", direct.entry.name, direct.entry.efforts.length ? levels[direct.effort] : ""]
          .filter(Boolean).join(" · ")
      : "Directo · Elegir modelo";
  const detail = team
    ? team.map((choice, i) => `${labels[roles[i]]} · ${choice.entry.name}`).join("\n")
    : summary;
  return (
    <button
      className="pickSummary"
      title={detail}
      aria-label={team ? summary + "\n" + detail : summary}
      aria-expanded={p.open}
      disabled={disabled}
      onClick={() => p.expand(!p.open)}
    >
      {p.team ? <Users /> : <Sparkles />}
      <span>{summary}</span>
      <ChevronUp />
    </button>
  );
}
export function ModelPicker({
  picker: p,
  command,
  resetHistory,
  disabled,
}: {
  picker: Picker;
  command: (name: Pane) => void;
  resetHistory: () => void;
  disabled: boolean;
}) {
  if (!p.open) return null;
  const configure = (pane: Pane) => {
    p.expand(false);
    command(pane);
  };
  const switchTo = (team: boolean) => {
    resetHistory();
    p.show(team);
  };
  return (
    <fieldset
      className="picker"
      disabled={disabled}
      aria-label="Modelos para el próximo envío"
    >
      <div className="pickBar">
        <button aria-pressed={!p.team} onClick={() => switchTo(false)}>
          Directo
        </button>
        <button aria-pressed={p.team} onClick={() => switchTo(true)}>
          Equipo
        </button>
        <span className="grow" />
        <button className="pickerDone" onClick={() => p.expand(false)}>
          Listo
        </button>
      </div>
      <div className="pickRoles">
        {(p.team ? roles : ["direct" as Role]).map((role) => {
          const options = p.available(role),
            selected = p.selection[role],
            entry = selected?.entry;
          const name = p.pending[role] ?? entry?.name ?? "";
          const matches = options.filter((e) => e.name === name);
          return (
            <div key={role} className="pickRole">
              <label>
                {labels[role]}
                <select
                  aria-label={labels[role]}
                  data-model={role}
                  value={name}
                  onChange={(e) => {
                    const list = options.filter(
                      (o) => o.name === e.target.value,
                    );
                    resetHistory();
                    if (list.length === 1) p.set(role, list[0]);
                    else {
                      const name = e.target.value;
                      p.resolve((c) => ({ ...c, [role]: name }));
                    }
                  }}
                >
                  <option disabled value="">
                    Selecciona modelo
                  </option>
                  {[...new Set(options.map((e) => e.name))].map((n) => (
                    <option key={n}>{n}</option>
                  ))}
                </select>
              </label>
              {entry?.efforts.length ? (
                <label>
                  Esfuerzo
                  <select
                    aria-label={"Esfuerzo · " + labels[role]}
                    data-level={role}
                    value={selected!.effort}
                    onChange={(e) => p.set(role, entry, e.target.value)}
                  >
                    {entry.efforts.map((k) => (
                      <option key={k} value={k}>
                        {levels[k]}
                      </option>
                    ))}
                  </select>
                </label>
              ) : (
                <small>{entry ? "Esfuerzo fijo" : "Sin selección"}</small>
              )}
              {matches.length > 1 && (
                <label>
                  Conexión
                  <select
                    data-route={role}
                    aria-label={"Conexión · " + labels[role]}
                    value={entry ? matches.indexOf(entry) : -1}
                    onChange={(e) => {
                      resetHistory();
                      p.set(role, matches[Number(e.target.value)]);
                    }}
                  >
                    <option value="-1" disabled>
                      Elige destino
                    </option>
                    {matches.map((m, i) => (
                      <option key={i} value={i}>
                        {names[m.adapter]} · {m.model}
                      </option>
                    ))}
                  </select>
                </label>
              )}
            </div>
          );
        })}
      </div>
      {p.team && (
        <small>
          {p.saved
            ? p.saved.role === "participate"
              ? "El coordinador puede ejecutar."
              : "El coordinador guardado y el elegido para este objetivo quedan fuera de la ejecución."
            : "Configura el equipo del proyecto."}{" "}
          Enviar abre /goal para revisar archivos y presupuesto.
        </small>
      )}
      {p.note && <small role="status">{p.note}</small>}
      <div className="pickBar">
        <small>Próximo envío</small>
        <button
          onClick={() => {
            resetHistory();
            p.reset();
          }}
        >
          Restablecer
        </button>
        <span className="grow" />
        <button onClick={() => configure("providers")}>
          <Settings2 />
          Modelos
        </button>
        <button className="projectTeam" onClick={() => configure("agents")}>
          Equipo del proyecto
        </button>
        <button onClick={() => configure("usage")}>
          <Gauge />
          Cuotas
        </button>
      </div>
    </fieldset>
  );
}
