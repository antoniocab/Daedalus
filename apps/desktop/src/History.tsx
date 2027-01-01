import { useEffect, useRef, useState } from "react";
import {
  Archive,
  ArchiveRestore,
  Brain,
  Ellipsis,
  MessageSquare,
  SquarePen,
  Trash2,
  X,
} from "lucide-react";
import { Client, Thread, reason } from "./platform";
import { savers } from "./Chat";
import "./history.css";

type Decision = {
  id: number;
  source: string;
  relation: string;
  target: string;
  pending: boolean;
  shared: boolean;
  pinned: boolean;
  excluded: boolean;
  state: string;
  goal?: number;
};
type Review = {
  decisions: Decision[];
  title: string;
  confirmation: string;
  active: boolean;
  request_key?: string;
};
type Panel = { kind: "memory" } | { kind: "delete"; item: Thread };

export function History({
  threads,
  current,
  api,
  project,
  select,
  create,
  changed,
  history,
}: {
  threads: Thread[];
  current?: string;
  api: Client;
  project: string;
  select: (t: Thread) => void;
  create: () => void;
  changed: (item: Thread, removed: boolean) => void;
  history: React.RefObject<HTMLDivElement | null>;
}) {
  const [archived, show] = useState(false);
  const [menu, more] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, warn] = useState("");
  const [panel, open] = useState<Panel>();
  const active = threads.find((t) => t.thread === current);
  useEffect(() => {
    show(!!active?.archived);
    more("");
  }, [current, active?.archived]);
  async function action(t: Thread, deleting: boolean) {
    if (busy) return;
    setBusy(true);
    warn("");
    more("");
    try {
      await savers.get(project)?.();
      if (deleting) {
        open({ kind: "delete", item: t });
        return;
      }
      await api.chat({
        action: "archive",
        thread: t.thread,
        archived: !t.archived,
      });
      changed({ ...t, archived: !t.archived }, false);
    } catch (e) {
      warn(
        e instanceof Error && e.message === "invalid_transition"
          ? "Finaliza la respuesta o resuelve el objetivo pendiente antes de archivar."
          : reason(e),
      );
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      <div className="label split">
        <button
          className="archiveFilter"
          title={archived ? "Ver recientes" : "Ver archivadas"}
          onClick={() => {
            show(!archived);
            more("");
            warn("");
          }}
        >
          {archived ? <ArchiveRestore /> : <Archive />}
          {archived ? "Archivadas" : "Conversaciones"}
        </button>
        <button
          title="Memoria del proyecto"
          onClick={() => open({ kind: "memory" })}
        >
          <Brain />
        </button>
        <button title="Nueva conversación" onClick={create}>
          <SquarePen />
        </button>
      </div>
      <div ref={history} className="scroll history">
        {error && <small role="alert">{error}</small>}
        {archived && !threads.some((t) => t.archived) && (
          <small>No hay conversaciones archivadas.</small>
        )}
        {threads
          .filter((t) => !!t.archived === archived)
          .map((t) => (
            <div key={t.thread}>
              <div className="threadRow">
                <button
                  title={t.title}
                  aria-current={current === t.thread}
                  onClick={() => {
                    more("");
                    select(t);
                  }}
                >
                  <MessageSquare />
                  <span>{t.title}</span>
                </button>
                <button
                  className="threadMenu"
                  aria-expanded={menu === t.thread}
                  title={"Opciones de " + t.title}
                  onClick={() => more(menu === t.thread ? "" : t.thread)}
                >
                  <Ellipsis />
                </button>
              </div>
              {menu === t.thread && (
                <div className="threadActions">
                  <button
                    className="archiveThread"
                    disabled={busy}
                    onClick={() => action(t, false)}
                  >
                    {archived ? <ArchiveRestore /> : <Archive />}
                    {archived ? "Restaurar" : "Archivar"}
                  </button>
                  <button
                    className="removeThread"
                    disabled={busy}
                    onClick={() => action(t, true)}
                  >
                    <Trash2 />
                    Borrar
                  </button>
                </div>
              )}
            </div>
          ))}
      </div>
      {panel && (
        <MemoryDialog
          api={api}
          panel={panel}
          active={active}
          close={() => open(undefined)}
          back={select}
          removed={(item) => {
            open(undefined);
            changed(item, true);
          }}
        />
      )}
    </>
  );
}

function MemoryDialog({
  api,
  panel,
  active,
  close,
  back,
  removed,
}: {
  api: Client;
  panel: Panel;
  active?: Thread;
  close: () => void;
  back: (item: Thread) => void;
  removed: (item: Thread) => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const item = panel.kind === "delete" ? panel.item : undefined;
  const [view, set] = useState<Review>();
  const [keep, choose] = useState<number[]>([]);
  const [busy, working] = useState(true);
  const [error, warn] = useState("");
  const [edit, form] = useState<Partial<Decision>>();
  const [forget, ask] = useState<number>();
  const [query, filter] = useState("");
  async function read() {
    return await api.memory<Review>({
      action: "notebook",
      thread: item?.thread,
    });
  }
  async function stop() {
    if (!view?.request_key || !item) return;
    await api.chat({
      action: "cancel",
      thread: item.thread,
      key: view.request_key,
    });
    // Cancellation is recorded before the external process has necessarily exited.
    for (let i = 0; i < 20; i++) {
      await new Promise((resolve) => setTimeout(resolve, 150));
      const next = await read();
      if (!next.active || next.request_key) break;
    }
    await load();
  }
  async function load() {
    const next = await read();
    set(next);
    choose(
      next.decisions.filter((d) => !d.pending && !d.shared).map((d) => d.id),
    );
  }
  async function run(fn: () => Promise<void>) {
    working(true);
    warn("");
    try {
      await fn();
    } catch (e) {
      warn(
        e instanceof Error &&
          ["task_conflict", "invalid_transition"].includes(e.message)
          ? "El hilo o su memoria han cambiado. Actualiza la revisión."
          : reason(e),
      );
    } finally {
      working(false);
    }
  }
  useEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    void run(load);
    return () => dialog.close();
  }, []);
  async function update(args: Record<string, unknown>) {
    await api.memory(args);
    form(undefined);
    ask(undefined);
    await load();
  }
  return (
    <dialog
      className="memoryDialog"
      ref={ref}
      aria-label={item ? "Borrar conversación" : "Memoria del proyecto"}
      onKeyDown={(e) => e.stopPropagation()}
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) close();
      }}
    >
      <div className="memoryHead">
        <h2>{item ? "Borrar conversación" : "Memoria del proyecto"}</h2>
        <button disabled={busy} title="Cerrar" onClick={close}>
          <X />
        </button>
      </div>
      {item ? (
        <>
          <strong>{view?.title ?? item.title}</strong> ·{" "}
          <code>{item.thread.slice(0, 8)}</code>
          <p>
            Se eliminarán de este dispositivo los mensajes, el borrador y las
            referencias a adjuntos. Se conservan archivos, commits, objetivos y
            copias de seguridad previas.
          </p>
          {view?.active ? (
            <p role="status">
              Vuelve al hilo para finalizar la respuesta o resolver el objetivo
              pendiente. Después, actualiza la revisión.
            </p>
          ) : (
            <h3>Conservar en el grafo</h3>
          )}
          <p>
            Las decisiones compartidas mantienen sus otras fuentes. Las
            exclusivas sin marcar se eliminarán. Conservarlas no las envía a
            ningún modelo.
          </p>
        </>
      ) : (
        <>
          <p>
            Guarda decisiones breves sin copiar el chat. Las pendientes quedan
            fuera de las búsquedas de Legion.
          </p>
          <div className="memoryTools">
            <input
              type="search"
              placeholder="Buscar en la memoria"
              value={query}
              onChange={(e) => filter(e.target.value)}
            />
            <button
              className="addDecision"
              disabled={busy || !active || !!active.archived}
              onClick={() =>
                form({ source: "", relation: "", target: "", pending: false })
              }
            >
              Añadir decisión
            </button>
          </div>
        </>
      )}
      {edit && (
        <form
          className="decisionForm"
          onSubmit={(e) => {
            e.preventDefault();
            void run(() =>
              update(
                edit.id
                  ? { action: "revise", decision: edit }
                  : { action: "decide", thread: active?.thread, ...edit },
              ),
            );
          }}
        >
          <strong>
            {edit.id ? "Corregir recuerdo" : "Vincular a " + active?.title}
          </strong>
          {(["source", "relation", "target"] as const).map((field, i) => (
            <input
              required
              key={field}
              name={field}
              placeholder={["Tema", "Relación", "Decisión y justificación"][i]}
              value={edit[field]}
              onChange={(e) => form({ ...edit, [field]: e.target.value })}
            />
          ))}
          <label>
            <input
              type="checkbox"
              checked={edit.pending}
              onChange={(e) => form({ ...edit, pending: e.target.checked })}
            />{" "}
            Sugerencia pendiente
          </label>
          <div className="memoryTools">
            <button type="button" onClick={() => form(undefined)}>
              Cancelar
            </button>
            <button disabled={busy} className="primary">
              Guardar
            </button>
          </div>
        </form>
      )}
      <div className="decisionList">
        {view?.decisions.length === 0 && (
          <p>
            {item ? "Sin decisiones vinculadas." : "Todavía no hay recuerdos."}
          </p>
        )}
        {view?.decisions
          .filter((d) =>
            [d.source, d.relation, d.target]
              .join(" ")
              .toLowerCase()
              .includes(query.toLowerCase()),
          )
          .map((d) => (
            <div key={d.id} className="decision">
              <label>
                {item && (
                  <input
                    type="checkbox"
                    disabled={d.shared || busy}
                    checked={d.shared || keep.includes(d.id)}
                    onChange={(e) =>
                      choose(
                        e.target.checked
                          ? [...keep, d.id]
                          : keep.filter((x) => x !== d.id),
                      )
                    }
                  />
                )}
                <span>
                  <b>{d.source}</b> {d.relation} {d.target}
                </span>
              </label>
              <small>
                {d.goal
                  ? "Objetivo #" + d.goal + " · " + d.state
                  : d.pending
                    ? "Pendiente"
                    : "Confirmada"}
                {item && d.shared ? " · Compartida o independiente" : ""}
                {d.pinned ? " · Fijada" : ""}
                {d.excluded ? " · Excluida" : ""}
              </small>
              {!item && (
                <div className="memoryTools">
                  {forget === d.id ? (
                    <>
                      <button onClick={() => ask(undefined)}>Cancelar</button>
                      <button
                        disabled={busy}
                        className="danger"
                        onClick={() =>
                          run(() => update({ action: "forget", id: d.id }))
                        }
                      >
                        Eliminar de todo el proyecto
                      </button>
                    </>
                  ) : (
                    <>
                      <button
                        disabled={busy}
                        onClick={() => {
                          form(d);
                          ref.current?.scrollTo(0, 0);
                        }}
                      >
                        Corregir
                      </button>
                      <button
                        disabled={busy}
                        onClick={() =>
                          run(() =>
                            update({
                              action: "revise",
                              decision: { ...d, pinned: !d.pinned },
                            }),
                          )
                        }
                      >
                        {d.pinned ? "Desfijar" : "Fijar"}
                      </button>
                      <button
                        disabled={busy}
                        onClick={() =>
                          run(() =>
                            update({
                              action: "revise",
                              decision: { ...d, excluded: !d.excluded },
                            }),
                          )
                        }
                      >
                        {d.excluded
                          ? "Permitir de nuevo"
                          : "Excluir del próximo envío"}
                      </button>
                      <button
                        disabled={busy}
                        className="danger"
                        onClick={() => ask(d.id)}
                      >
                        Eliminar
                      </button>
                    </>
                  )}
                </div>
              )}
            </div>
          ))}
      </div>
      {error && <p role="alert">{error}</p>}
      <div className="memoryFoot">
        {busy && <small>Consultando Legion…</small>}
        <button disabled={busy} onClick={close}>
          {item ? "Cancelar" : "Cerrar"}
        </button>
        {(error || view?.active) && (
          <button disabled={busy} onClick={() => run(load)}>
            Actualizar
          </button>
        )}
        {item && view?.request_key && (
          <button disabled={busy} onClick={() => run(stop)}>
            Detener respuesta
          </button>
        )}
        {item &&
          (view?.active ? (
            <button
              disabled={busy}
              onClick={() => {
                close();
                back(item);
              }}
            >
              Volver al hilo
            </button>
          ) : (
            <button
              className="danger confirmDelete"
              disabled={busy || !view || !!error}
              onClick={() =>
                run(async () => {
                  await api.memory({
                    action: "delete_thread",
                    thread: item.thread,
                    confirmation: view!.confirmation,
                    keep,
                  });
                  removed(item);
                })
              }
            >
              Borrar conversación
            </button>
          ))}
      </div>
    </dialog>
  );
}
