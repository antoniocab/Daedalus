import { useEffect, useState } from "react";
import { Clock3, RefreshCw, Trash2 } from "lucide-react";
import { Client, reason } from "./platform";
import "./usage.css";

type WindowReading = {
  name: string;
  group: string;
  minutes: number | null;
  used_percent: number;
  remaining_percent: number;
  reset_at: number | null;
  blocked: boolean | null;
};
type Account = {
  adapter: string;
  profile: string;
  aliases: string[];
  state: "observed" | "unknown" | "stale" | "not_metered";
  snapshot?: {
    observed_at: number;
    windows: WindowReading[];
    ordinary_usage_allowed: boolean | null;
  };
};
type Report = {
  checked_at: number;
  accounts: Account[];
  scheduler_enabled: boolean;
  refresh_failed?: string;
  project_chat_turns: Record<string, number>;
};
type Reply = {
  report: Report;
  enabled: boolean;
  cancelled?: boolean;
  type?: string;
};
type Entry = {
  id: string;
  alias: string;
  state: string;
  target?: { adapter: string; model?: string };
};
function displayName(m: string) {
  return m.replace(/^opencode(-go)?\//, "");
}
function accountModels(
  account: Account,
  entries: Entry[],
  models: Record<string, string>,
) {
  const bound = entries
    .filter(
      (e) =>
        e.target?.adapter === account.adapter &&
        account.aliases.includes(e.alias),
    )
    .flatMap((e) => (e.target?.model ? [e.target.model] : []));
  if (bound.length) return [...new Set(bound)];
  return (models[account.adapter] ?? "")
    .split(",")
    .map((x) => x.trim())
    .filter(
      (m) =>
        m && (account.adapter !== "opencode" || m.startsWith("opencode-go/")),
    );
}
const providers: Record<string, string> = {
  codex: "Codex",
  opencode: "OpenCode Go",
  claude: "Claude Code",
};
const hints: Record<string, string> = {
  codex: "Consulta la sesión activa de Codex.",
  opencode:
    "Usa el modelo exacto opencode-go/… y configura LEGION_GO_KEY_FILE en el entorno de Legion.",
  claude:
    "Lectura local del archivo de estado indicado en LEGION_CLAUDE_USAGE_FILE.",
};
const states: Record<string, string> = {
  idle: "Libre",
  unavailable: "No detectada",
  reserved: "Reservada",
  uncertain: "Revisar en CLI",
  incompatible: "Incompatible",
  detached: "Desvinculada",
};
const pct = (value: number) =>
  value.toLocaleString("es-ES", { maximumFractionDigits: 2 }) + " %";
const date = (t: number) =>
  new Date(t * 1000).toLocaleString("es-ES", {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
function duration(seconds: number) {
  const m = Math.ceil(seconds / 60);
  if (m <= 0) return "pendiente de actualizar";
  if (m < 60) return m + " min";
  if (m >= 1440)
    return Math.floor(m / 1440) + " d " + Math.floor((m % 1440) / 60) + " h";
  return Math.floor(m / 60) + " h " + (m % 60) + " min";
}
function windowLabel(w: WindowReading) {
  if (w.minutes === 300) return "5 horas";
  if (w.minutes === 10080) return "7 días";
  if (w.minutes)
    return w.minutes % 60 === 0
      ? w.minutes / 60 + " horas"
      : w.minutes + " min";
  return w.name === "monthly"
    ? "Mes natural"
    : w.name === "spend_limit"
      ? "Límite de gasto"
      : w.name;
}
function Reading({
  account: a,
  now,
  models,
}: {
  account: Account;
  now: number;
  models: string[];
}) {
  const s = a.snapshot;
  const stale =
    a.state !== "observed" ||
    !s ||
    now < s.observed_at ||
    now - s.observed_at >= 300 ||
    s.windows.some((w) => w.reset_at != null && w.reset_at <= now);
  return (
    <article className="quotaAccount" data-stale={stale}>
      <div className="quotaLine">
        <strong>
          {models.length > 0 && models.map(displayName).join(" / ") + " · "}
          {providers[a.adapter] ?? a.adapter}
        </strong>
        <span>{a.aliases.join(" · ")}</span>
      </div>
      {!s ? (
        <p>
          {a.state === "not_metered"
            ? "Sin consumo de cuota"
            : "Sin lectura disponible"}
        </p>
      ) : (
        <>
          <p>
            {stale ? "Lectura caducada" : "Última lectura"} ·{" "}
            {date(s.observed_at)}
          </p>
          {s.ordinary_usage_allowed === false && <b>Uso ordinario bloqueado</b>}
          {a.adapter === "codex" && s.ordinary_usage_allowed == null && (
            <p>Permiso de uso ordinario desconocido</p>
          )}
          {s.windows.map((w, i) => (
            <div key={i} className="quotaWindow" data-minutes={w.minutes}>
              <div className="quotaLine">
                <strong>
                  {windowLabel(w)}
                  {a.adapter === "codex" ? " · " + w.group : ""}
                </strong>
                <span>
                  {pct(w.used_percent)} usado ·{" "}
                  <b>{pct(w.remaining_percent)} restante</b>
                </span>
              </div>
              <progress
                aria-label={windowLabel(w) + " consumido"}
                max={100}
                value={w.used_percent}
                data-low={w.remaining_percent <= 25 || w.blocked === true}
              />
              <small>
                {w.blocked ? "Bloqueada · " : ""}
                {w.reset_at != null
                  ? "Reinicio · " +
                    date(w.reset_at) +
                    " · " +
                    duration(w.reset_at - now)
                  : "Reinicio desconocido"}
              </small>
            </div>
          ))}
        </>
      )}
    </article>
  );
}
export function Usage({
  api,
  models,
  lock,
}: {
  api: Client;
  models: Record<string, string>;
  lock: (b: boolean) => void;
}) {
  const defaultModel = models.opencode?.split(",")[0].trim();
  const [data, setData] = useState<Reply>();
  const [entries, list] = useState<Entry[]>([]);
  const [now, tick] = useState(() => Date.now() / 1000);
  const [busy, setBusy] = useState(false);
  const [error, report] = useState("");
  const [source, choose] = useState("codex");
  const [alias, name] = useState("");
  const [model, setModel] = useState(
    defaultModel?.startsWith("opencode-go/") ? defaultModel : "",
  );
  async function request(action: string, fields: Record<string, unknown> = {}) {
    setBusy(true);
    lock(true);
    report("");
    try {
      const result = await api.usage<Reply>({ action, ...fields });
      if (result.cancelled) return;
      if (action === "register") name("");
      const snapshot = result.report
        ? result
        : await api.usage<Reply>({ action: "read" });
      setData(snapshot);
      tick(Date.now() / 1000);
      if (snapshot.report.refresh_failed)
        report(
          "No se pudo actualizar " +
            providers[snapshot.report.refresh_failed] +
            ". " +
            hints[snapshot.report.refresh_failed],
        );
      if (result.type === "instances_committed")
        report(
          "La instancia cambió, pero Legion no pudo actualizar la lista. Lee la caché antes de repetir la operación.",
        );
      const registered = await api.usage<{ entries: Entry[] }>({
        action: "instances",
      });
      list(registered.entries);
    } catch (e) {
      report(reason(e));
    } finally {
      lock(false);
      setBusy(false);
    }
  }
  useEffect(() => {
    void request("read");
    const timer = window.setInterval(() => tick(Date.now() / 1000), 10000);
    return () => clearInterval(timer);
  }, []);
  const r = data?.report;
  const sources = Object.keys(providers).filter((p) =>
    entries.some(
      (e) =>
        e.target?.adapter === p &&
        (p !== "opencode" || e.target.model?.startsWith("opencode-go/")),
    ),
  );
  const turns = Object.entries(r?.project_chat_turns ?? {});
  return (
    <div className="usagePanel">
      <fieldset disabled={busy}>
        <div className="quotaLine">
          <strong>Ventanas por cuenta</strong>
          <button className="readCache" onClick={() => request("read")}>
            <RefreshCw />
            Leer caché
          </button>
        </div>
        <p>
          Los alias de una cuenta comparten saldo. Las ventanas se muestran por
          separado en hora local. Abrir este panel no consulta proveedores.
        </p>
        {busy && <p role="status">Consultando…</p>}
        {error && <p role="alert">{error}</p>}
        {r && (
          <>
            {sources.length > 0 && (
              <div className="quotaButtons">
                {sources.map((p) => (
                  <button
                    key={p}
                    data-refresh={p}
                    onClick={() => request("refresh", { source: p })}
                  >
                    Actualizar {providers[p]}
                  </button>
                ))}
              </div>
            )}
            {r.accounts.map((a, i) => (
              <Reading
                key={a.profile + i}
                account={a}
                now={now}
                models={accountModels(a, entries, models)}
              />
            ))}
            {!r.accounts.length && (
              <p>Registra una instancia para consultar sus ventanas.</p>
            )}
            <details open={!entries.length} className="instances">
              <summary>Instancias del proyecto · {entries.length}</summary>
              {entries.map((e) => (
                <div className="quotaLine" key={e.id}>
                  <strong>{e.alias}</strong>
                  <span>
                    {e.target?.model || e.target?.adapter} ·{" "}
                    {states[e.state] ?? e.state}
                  </span>
                  <button
                    aria-label={"Quitar " + e.alias}
                    disabled={["reserved", "uncertain"].includes(e.state)}
                    onClick={() => request("remove", { id: e.id })}
                  >
                    <Trash2 />
                  </button>
                </div>
              ))}
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  void request("register", { source, alias, model });
                }}
              >
                <label>
                  Proveedor
                  <select
                    name="source"
                    value={source}
                    onChange={(e) => choose(e.target.value)}
                  >
                    {Object.entries(providers).map(([v, n]) => (
                      <option key={v} value={v}>
                        {n}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  Alias
                  <input
                    name="alias"
                    placeholder="Ej. principal"
                    required
                    maxLength={48}
                    pattern="[a-zA-Z0-9._\-]+"
                    value={alias}
                    onChange={(e) => name(e.target.value)}
                  />
                </label>
                {source === "opencode" && (
                  <label>
                    Modelo Go
                    <input
                      name="goModel"
                      required
                      placeholder="opencode-go/…"
                      value={model}
                      onChange={(e) => setModel(e.target.value)}
                    />
                  </label>
                )}
                <p>{hints[source]}</p>
                <button type="submit">Registrar instancia</button>
              </form>
            </details>
            <div className="quotaLine">
              <strong>
                <Clock3 /> Gestión en /goal
              </strong>
              <span>{r.scheduler_enabled ? "Autorizada" : "Inactiva"}</span>
            </div>
            <p>
              Manual por defecto. Al autorizar el proyecto podrás elegir una
              política por objetivo. Legion podrá consultar saldos y reanudar
              tareas en segundo plano.
            </p>
            <button
              className="scheduler"
              onClick={() => request("scheduler", { enabled: !data.enabled })}
            >
              {data.enabled
                ? "Retirar autorización"
                : "Autorizar al iniciar Legion"}
            </button>
            {data.enabled !== r.scheduler_enabled && (
              <p className="pendingQuota">
                Cambio pendiente hasta el próximo inicio del host. Pausa o
                cancela los objetivos que no deban continuar.
              </p>
            )}
            <h3>Turnos de chat locales</h3>
            <p>
              {turns.map(([k, v]) => k + " · " + v).join("   /   ") ||
                "Sin turnos registrados"}
              . No equivalen a tokens ni a cuota.
            </p>
          </>
        )}
      </fieldset>
    </div>
  );
}
