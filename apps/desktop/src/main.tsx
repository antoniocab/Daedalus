import React, { useEffect, useMemo, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import {
  Users,
  Gauge,
  SquareTerminal,
  Plus,
  PanelLeft,
  FolderOpen,
  Folder,
  X,
  SquarePen,
  ChevronLeft,
  FolderPlus,
  MessageSquare,
} from "lucide-react";
import {
  confirmTerminalEnd,
  confirmWork,
  clearWork,
  native,
  platform,
  modifier,
  client,
  Project,
  Thread,
  reason,
} from "./platform";
import { TerminalPanel } from "./TerminalPanel";
import { Chat, savers } from "./Chat";
import { Preferences, Pane, Settings } from "./Preferences";
import { Sidebar } from "./Sidebar";
import "./main.css";
import { guards, useDocument } from "./documents";
import { Editor, External, revealTitle } from "./Editor";

document.documentElement.dataset.platform = platform;
function DocumentView({ doc }: { doc: { text: string; diff: boolean } }) {
  const [page, go] = useState(0);
  const pages = useMemo(() => {
    const chars = Array.from(doc.text);
    const result: string[] = [];
    for (let i = 0; i < chars.length;) {
      let end = Math.min(chars.length, i + 8192);
      if (end < chars.length) {
        const newline = chars.slice(i, end).lastIndexOf("\n");
        if (newline >= 4096) end = i + newline + 1;
      }
      result.push(chars.slice(i, end).join(""));
      i = end;
    }
    return result;
  }, [doc.text]);
  return (
    <>
      {pages.length > 1 && (
        <div className="pager">
          <button disabled={!page} onClick={() => go(page - 1)}>
            Anterior
          </button>
          <span aria-live="polite">
            {page + 1} / {pages.length}
          </span>
          <button
            disabled={page === pages.length - 1}
            onClick={() => go(page + 1)}
          >
            Siguiente
          </button>
        </div>
      )}
      <pre key={page}>
        {(pages[page] ?? "").split("\n").map((line, i) => (
          <div
            key={i}
            className={
              doc.diff
                ? line.startsWith("+")
                  ? "add"
                  : line.startsWith("-")
                    ? "del"
                    : ""
                : ""
            }
          >
            {line || " "}
          </div>
        ))}
      </pre>
    </>
  );
}
function Workspace({
  p,
  visible,
  mark,
}: {
  p: Project;
  visible: boolean;
  mark: (id: string, dirty: boolean) => void;
}) {
  const [pane, configure] = useState<Pane>();

  const [preferences, updated] = useState<Settings>();
  const [sidebarCommand, navigate] = useState<{ name: string }>();
  const [terminal, setTerminal] = useState<"closed" | "shown" | "hidden">(
    "closed",
  );
  const toggleTerminal = () =>
    setTerminal((t) => (t === "shown" ? "hidden" : "shown"));
  const api = useMemo(() => client(p.project), [p.project]);
  useEffect(() => {
    let live = true;
    api
      .preferences<Settings>({ action: "get" })
      .then((s) => {
        if (live) updated(s);
      })
      .catch((e) => {
        if (live) warn(reason(e));
      });
    return () => {
      live = false;
    };
  }, [api]);
  const [threads, list] = useState<Thread[]>([]);
  const [current, select] = useState<Thread>();
  const [error, warn] = useState("");
  const [branch, setBranch] = useState("");
  const state = useDocument(p.project, api, mark);
  const { doc, close, open: preview } = state;
  const external: External = (path, action) => {
    api.desktop(path, action).catch((e) => warn(reason(e)));
  };
  const [loading, setLoading] = useState(false);
  async function change(t?: Thread) {
    if (loading) return;
    setLoading(true);
    try {
      if (!(await close())) return;
      await savers.get(p.project)?.();
      const names = new Set(threads.map((t) => t.title));
      let number = threads.length + 1;
      while (names.has("Conversación " + number)) number++;
      const next =
        t ??
        (await api.chat<Thread>({
          action: "create",
          title: "Conversación " + number,
        }));
      if (!t) list((items) => [next, ...items]);
      await native("thread", {
        project: p.project,
        operation: { action: "remember", thread: next.thread },
      });
      select(next);
      warn("");
    } catch (e) {
      warn(reason(e));
    } finally {
      setLoading(false);
    }
  }
  async function load() {
    setLoading(true);
    try {
      const items: Thread[] = [];
      for (const archived of [false, true]) {
        let after: string | undefined;
        for (;;) {
          const r = await api.chat<Thread & { type: string }>({
            action: "next",
            after,
            archived,
          });
          if (r.type === "end") break;
          items.push({ ...r, archived });
          after = r.thread;
        }
      }
      list(items);
      const selected =
        items.find((t) => t.thread === p.thread) ??
        items.find((t) => !t.archived);
      // Reopening a closed tab may select a fallback thread. Keep the
      // native controller in sync before enabling desktop commands.
      if (selected?.thread !== p.thread) {
        await native("thread", {
          project: p.project,
          operation: selected
            ? { action: "remember", thread: selected.thread }
            : { action: "clear" },
        });
      }
      select(selected);
      warn("");
    } catch (e) {
      warn(reason(e));
    } finally {
      setLoading(false);
    }
  }
  useEffect(() => {
    load();
  }, []);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (!visible || e.defaultPrevented || e.isComposing) return;
      if (e.ctrlKey && e.code === "Backquote") {
        e.preventDefault();
        toggleTerminal();
        return;
      }
      if (e.target instanceof Element && e.target.closest(".pty")) return;
      if (e.key === "Escape" && doc) close();
      if (
        (e.metaKey || e.ctrlKey) &&
        e.key.toLowerCase() === "s" &&
        doc?.kind === "file"
      ) {
        e.preventDefault();
        state.save();
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "w") {
        e.preventDefault();
        window.closeActive();
      }
      if ((e.metaKey || e.ctrlKey) && e.key === "n") {
        e.preventDefault();
        change();
      }
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  return (
    <section hidden={!visible}>
      {pane && (
        <Preferences
          api={api}
          project={p.name}
          start={pane}
          close={() => configure(undefined)}
          changed={(s) => {
            updated(s);
          }}
        />
      )}
      <button
        className={"terminalToggle " + (terminal !== "closed" ? "running" : "")}
        aria-pressed={terminal === "shown"}
        title="Terminal · Ctrl+`"
        onClick={toggleTerminal}
      >
        <SquareTerminal />
      </button>
      <aside>
        <Sidebar
          command={sidebarCommand}
          project={p}
          api={api}
          threads={threads}
          changed={(item, removed) => {
            const next = removed
              ? threads.filter((t) => t.thread !== item.thread)
              : threads.map((t) => (t.thread === item.thread ? item : t));
            list(next);
            if (current?.thread === item.thread) {
              const replacement = removed
                ? next.find((t) => !t.archived)
                : item;
              select(replacement);
              void native("thread", {
                project: p.project,
                operation: replacement
                  ? { action: "remember", thread: replacement.thread }
                  : { action: "clear" },
              }).catch((e) => warn(reason(e)));
            }
          }}
          current={current?.thread}
          select={change}
          create={() => change()}
          preview={preview}
          external={external}
          gitVersion={state.gitVersion}
          onChanged={state.gitChanged}
          dirtyPath={state.dirty ? doc?.title : undefined}
          active={doc?.title}
          branch={setBranch}
        />
      </aside>
      <main>
        {doc?.kind !== "file" && (
          <header>
            <strong>{doc ? doc.title : (current?.title ?? p.name)}</strong>
            <div className="grow" />
            <button
              className="quotas"
              title="Cuotas"
              aria-label="Cuotas"
              onClick={() => configure("usage")}
            >
              <Gauge />
            </button>
            <button
              className="configure"
              onClick={() => configure("agents")}
              title="Equipo y proveedores"
            >
              <Users />
              Equipo
            </button>
            {doc ? (
              <button className="back" onClick={close}>
                <ChevronLeft />
                Volver al chat
              </button>
            ) : (
              <button
                className="new"
                disabled={loading}
                onClick={() => change()}
                title={"Nueva conversación · " + modifier + "N"}
              >
                <SquarePen />
                Nuevo chat
              </button>
            )}
          </header>
        )}
        {error && (
          <div role="alert">
            {error}
            <button onClick={() => (current ? warn("") : load())}>
              {current ? "Cerrar" : "Reintentar"}
            </button>
          </div>
        )}
        {state.notice && (
          <div role="alert" className="fileNotice">
            {state.notice}
            <button onClick={() => state.warn("")}>Cerrar</button>
          </div>
        )}
        {doc?.kind === "diff" && (
          <DocumentView
            key={doc.title + doc.text.length}
            doc={{ text: doc.text, diff: true }}
          />
        )}
        {doc?.kind === "file" && (
          <Editor
            state={state}
            file={doc}
            external={external}
            visible={visible}
          />
        )}
        {doc?.kind === "loading" && <div className="welcome">Cargando…</div>}
        {doc?.kind === "error" && (
          <div className="welcome">
            <h2>No se pudo abrir el documento</h2>
            <p>El editor admite texto UTF-8 de hasta 128 KiB.</p>
            <small>{doc.text}</small>
            <button onClick={() => external(doc.title, "choose")}>
              Abrir con…
            </button>
            <button onClick={() => external(doc.title, "reveal")}>
              {revealTitle}
            </button>
          </div>
        )}
        <div className="chat" hidden={!!doc}>
          {current ? (
            <Chat
              onApplied={state.patchApplied}
              preferences={preferences}
              command={(name) =>
                name === "usage" ||
                name === "agents" ||
                name === "providers" ||
                name === "effort"
                  ? configure(name)
                  : name === "new"
                    ? change()
                    : name === "terminal"
                      ? setTerminal("shown")
                      : navigate({ name })
              }
              key={current.thread + String(!!current.archived)}
              project={p}
              thread={current}
              visible={visible && !doc}
              branch={branch}
              api={api}
            />
          ) : (
            <div className="welcome">
              <img src="mark-inline.png" alt="" />
              <h1>{p.name}</h1>
              <p>
                {loading
                  ? "Cargando conversaciones…"
                  : "Abre un archivo o empieza una conversación."}
              </p>
              <button
                className="primary start"
                disabled={loading}
                onClick={() => change()}
              >
                <MessageSquare />
                Nuevo chat<kbd>{modifier}N</kbd>
              </button>
            </div>
          )}
        </div>
        {terminal !== "closed" && (
          <TerminalPanel
            project={p.project}
            api={api}
            active={visible && terminal === "shown"}
            hide={() => setTerminal("hidden")}
            dispose={() => setTerminal("closed")}
          />
        )}
      </main>
    </section>
  );
}

function App() {
  const [projects, set] = useState<Project[]>([]);
  const [active, focus] = useState("");
  const [fold, toggle] = useState(false);
  const [status, connect] = useState("Conectando…");
  const [error, warn] = useState("");
  const restored = useRef(false);
  const [dirty, setDirty] = useState<Record<string, boolean>>({});
  const revisions = useRef(new Map<string, number>());
  function mark(id: string, value: boolean) {
    revisions.current.set(id, (revisions.current.get(id) ?? 0) + 1);
    setDirty((old) => (!!old[id] === value ? old : { ...old, [id]: value }));
  }
  useEffect(() => {
    window.closeActive = () => {
      const back = document.querySelector<HTMLButtonElement>(
        "section:not([hidden]) header .back",
      );
      if (back) back.click();
      else
        document
          .querySelector<HTMLButtonElement>(".tab.chosen button+button")
          ?.click();
    };
  }, []);
  async function start() {
    try {
      warn("");
      if (!restored.current) {
        const saved = await native<{
          projects: Project[];
          active: string;
          skipped: number;
        }>("restore");
        restored.current = true;
        set(saved.projects);
        focus(saved.active);
        if (saved.skipped)
          warn(
            "Proyectos no disponibles o con identidad distinta · " +
              saved.skipped,
          );
      } else await native("connect");
      connect("Legion local");
    } catch (e) {
      warn(reason(e));
      connect("Reconectar");
    }
  }
  async function open(test?: string) {
    try {
      if (!restored.current && status === "Conectando…") return;
      const p = await native<Project>("open", test ? { test } : {});
      if (!p.project) return;
      restored.current = true;
      set((all) =>
        all.some((x) => x.project === p.project) ? all : [...all, p],
      );
      focus(p.project);
      connect("Legion local");
      warn("");
    } catch (e) {
      warn(reason(e));
    }
  }
  const closing = useRef(new Set<string>());
  const latest = useRef(projects);
  latest.current = projects;
  async function remove(p: Project) {
    if (closing.current.has(p.project)) return;
    closing.current.add(p.project);
    try {
      // Capture the document before yielding. Undo or typing during a close
      // request must never silently turn it into permission to close.
      const guard = guards.get(p.project);
      if (guard && !(await guard())) return;
      const revision = revisions.current.get(p.project);
      if (!(await confirmWork(p.project))) return;
      await savers.get(p.project)?.();
      if (!(await confirmTerminalEnd(p.project))) return;
      if (revision !== revisions.current.get(p.project)) return;
      await native("forget", {
        project: p.project,
        operation: { action: "close" },
      });
      mark(p.project, false);
      revisions.current.delete(p.project);
      clearWork(p.project);
      const remaining = latest.current.filter((x) => x.project !== p.project);
      latest.current = remaining;
      set((all) => all.filter((x) => x.project !== p.project));
      focus((id) =>
        id === p.project ? (remaining.at(-1)?.project ?? "") : id,
      );
    } catch (e) {
      warn(reason(e));
    } finally {
      closing.current.delete(p.project);
    }
  }
  useEffect(() => {
    start();
  }, []);
  const drag = (e: React.MouseEvent) => {
    if (e.target === e.currentTarget) native("drag");
  };
  return (
    <div className={fold ? "app folded" : "app"}>
      <div className="brand" onMouseDown={drag}>
        <button title="Barra lateral" onClick={() => toggle(!fold)}>
          <PanelLeft />
        </button>
        <div className="identity">
          <img src="mark-inline.png" alt="" />
          Daedalus
        </div>
      </div>
      <nav onMouseDown={drag}>
        {!projects.length && (
          <div className="tab chosen">
            <FolderOpen />
            Inicio
          </div>
        )}
        {projects.map((p) => (
          <div
            key={p.project}
            className={"tab " + (active === p.project ? "chosen" : "")}
          >
            <button
              title={p.path}
              onClick={() => {
                focus(p.project);
                native("focus", {
                  project: p.project,
                  operation: { action: "activate" },
                }).catch((e) => warn(reason(e)));
              }}
            >
              <Folder />
              <span>{p.name}</span>
              {dirty[p.project] && (
                <i className="unsavedDot" title="Cambios sin guardar" />
              )}
            </button>
            <button title="Cerrar proyecto" onClick={() => remove(p)}>
              <X />
            </button>
          </div>
        ))}
        <button
          id="open"
          title={"Abrir proyecto · " + modifier + "O"}
          onClick={(e) => open(e.currentTarget.dataset.test)}
        >
          <Plus />
        </button>
      </nav>
      {!projects.length && (
        <section>
          <aside>
            <button className="openSide" onClick={() => open()}>
              <FolderPlus />
              Abrir proyecto
            </button>
            <div className="label split">Conversaciones</div>
            <small>Abre una carpeta para ver sus conversaciones.</small>
          </aside>
          <main className="home">
            <div className="welcome">
              <img src="mark-inline.png" alt="" />
              <h1>Daedalus</h1>
              <p>Abre un proyecto para empezar a trabajar con Legion.</p>
              <button className="primary" onClick={() => open()}>
                <FolderOpen />
                Abrir proyecto<kbd>{modifier}O</kbd>
              </button>
            </div>
          </main>
        </section>
      )}
      {projects.map((p) => (
        <Workspace
          key={p.project}
          p={p}
          visible={active === p.project}
          mark={mark}
        />
      ))}
      <button className="status" onClick={start} title="Comprobar conexión">
        <i className={status === "Legion local" ? "ok" : ""} />
        {status}
      </button>
      {error && (
        <div className="toast" role="alert">
          {error}
          <button onClick={() => warn("")}>
            <X />
          </button>
        </div>
      )}
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
