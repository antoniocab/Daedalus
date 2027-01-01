import { useRef, useEffect, useState } from "react";
import {
  Plus,
  Undo2,
  Minus,
  GitCommitHorizontal,
  Upload,
  Ellipsis,
  ExternalLink,
  FolderSearch,
  AppWindow,
  ChevronRight,
  FileText,
  Folder,
  FolderOpen,
  GitBranch,
  Files,
  RefreshCw,
} from "lucide-react";

import {
  Mutation,
  Client,
  Project,
  Thread,
  Entry,
  Change,
  reason,
} from "./platform";

import { History } from "./History";
import { External, revealTitle } from "./Editor";
type Preview = (title: string, side?: string) => void;
type Menu = { path: string; directory: boolean; x: number; y: number };
function Tree({
  api,
  path,
  gitVersion,
  preview,
  menu,
  active,
}: {
  api: Client;
  path: string;
  gitVersion: number;
  preview: Preview;
  menu: (item: Menu) => void;
  active?: string;
}) {
  const [entries, setEntries] = useState<Entry[]>([]);
  const [error, setError] = useState("");
  const [expanded, setExpanded] = useState<string[]>([]);
  const [more, setMore] = useState(false);
  const [loading, setLoading] = useState(false);
  const generation = useRef(0);
  async function load(after?: string) {
    const current = ++generation.current;
    setError("");
    setLoading(true);
    try {
      const page = await api.files(path, after);
      if (current !== generation.current) return;
      if (page.more && !page.entries.length) throw Error("Página vacía");
      setEntries((old) => (after ? [...old, ...page.entries] : page.entries));
      setMore(page.more);
    } catch (e) {
      if (current === generation.current) setError(reason(e));
    } finally {
      if (current === generation.current) setLoading(false);
    }
  }
  useEffect(() => {
    void load();
    return () => {
      ++generation.current;
    };
  }, [path, api, gitVersion]);
  return (
    <div className="tree">
      {error && <small>{error}</small>}
      {entries.map((item) => {
        const full = path ? path + "/" + item.name : item.name;
        const open = expanded.includes(full);
        const FolderIcon = open ? FolderOpen : Folder;
        return (
          <div key={full}>
            <div
              className="fileEntry"
              data-active={active === full}
              onContextMenu={(e) => {
                e.preventDefault();
                menu({
                  path: full,
                  directory: item.directory,
                  x: e.clientX,
                  y: e.clientY,
                });
              }}
            >
              <button
                title={full}
                aria-expanded={item.directory ? open : undefined}
                onClick={() =>
                  item.directory
                    ? setExpanded(
                        open
                          ? expanded.filter((f) => f !== full)
                          : [...expanded, full],
                      )
                    : preview(full)
                }
              >
                {item.directory ? (
                  <>
                    <ChevronRight size={12} className={open ? "down" : ""} />
                    <FolderIcon className="folder" />
                  </>
                ) : (
                  <FileText className="file" />
                )}
                <span>{item.name}</span>
              </button>
              <button
                className="moreFile"
                title={"Acciones de " + item.name}
                aria-haspopup="menu"
                onClick={(e) => {
                  const rect = e.currentTarget.getBoundingClientRect();
                  menu({
                    path: full,
                    directory: item.directory,
                    x: rect.left,
                    y: rect.bottom,
                  });
                }}
              >
                <Ellipsis />
              </button>
            </div>
            {open && (
              <Tree
                gitVersion={gitVersion}
                api={api}
                path={full}
                preview={preview}
                menu={menu}
                active={active}
              />
            )}
          </div>
        );
      })}
      {more && (
        <button
          className="loadFiles"
          disabled={loading}
          onClick={() => load(entries.at(-1)?.name)}
        >
          Mostrar más archivos
        </button>
      )}
    </div>
  );
}
export function Sidebar({
  project,
  api,
  threads,
  changed,
  current,
  select,
  create,
  preview,
  branch,
  external,
  command,
  gitVersion,
  onChanged,
  dirtyPath,
  active,
}: {
  project: Project;
  api: Client;
  threads: Thread[];
  changed: (item: Thread, removed: boolean) => void;
  current?: string;
  select: (t: Thread) => void;
  create: () => void;
  preview: Preview;
  branch: (b: string) => void;
  external: External;
  command?: { name: string };
  gitVersion: number;
  onChanged: (discarded?: string) => void;
  dirtyPath?: string;
  active?: string;
}) {
  const [menu, popup] = useState<Menu>();
  useEffect(() => {
    if (!menu) return;
    function dismiss(event: Event) {
      if (!(event.target as Element)?.closest?.(".fileMenu")) popup(undefined);
    }
    function key(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.stopPropagation();
        popup(undefined);
      }
    }
    window.addEventListener("pointerdown", dismiss);
    window.addEventListener("keydown", key, true);
    window.addEventListener("blur", dismiss);
    return () => {
      window.removeEventListener("pointerdown", dismiss);
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("blur", dismiss);
    };
  }, [menu]);
  function act(action: Parameters<External>[1]) {
    if (menu) external(menu.path, action);
    popup(undefined);
  }
  const [git, setGit] = useState(false);
  const [version, refresh] = useState(0);
  const history = useRef<HTMLDivElement>(null);
  const messageBox = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    if (!command) return;
    if (command.name === "resume") {
      history.current?.querySelector("button")?.focus();
      return;
    }
    setGit(true);
    refresh((v) => v + 1);
    if (command.name === "commit") {
      const frame = requestAnimationFrame(() => messageBox.current?.focus());
      return () => cancelAnimationFrame(frame);
    }
  }, [command]);
  const [changes, setChanges] = useState<Change[]>([]);
  const [message, setMessage] = useState("");
  const [busy, working] = useState(false);
  const [result, report] = useState("");
  const [head, setHead] = useState("");
  const [refName, setRef] = useState("");
  const staged = changes.filter((c) => c.staged).length;
  const conflict = changes.some((c) => c.worktree === "conflict");
  const tooLong = new TextEncoder().encode(message).length > 4096;
  const blocked = busy || !refName || conflict;
  async function mutate(change: Mutation) {
    if (blocked) return;
    working(true);
    report("");
    try {
      const answer = await api.gitChange(change);
      if (answer.cancelled) {
        report("Operación cancelada");
        return;
      }
      if (change.action === "commit") setMessage("");
      const hash = answer.head?.slice(0, 8) ?? "";
      report(
        {
          commit: "Commit creado · " + hash,
          publish: "Publicado en origin · " + hash,
          stage: "Cambio preparado",
          unstage: "Cambio retirado",
          discard: "Cambios descartados",
        }[change.action],
      );
      onChanged(change.action === "discard" ? change.path : undefined);
    } catch (error) {
      const code = error instanceof Error ? error.message : String(error);
      const errors: Record<string, string> = {
        invalid_request:
          change.action === "discard"
            ? "Solo se pueden restaurar archivos de texto modificados y bajo seguimiento. Actualiza Git y revisa el archivo."
            : reason(error),
        patch_conflict:
          "El repositorio cambió durante la revisión. Comprueba los cambios de nuevo.",
        git_identity_missing:
          "Configura tu nombre y correo en Git antes de hacer commit.",
        git_index_locked: "Otra operación tiene bloqueado el índice.",
        git_rejected:
          "Git rechazó la operación. Revisa los hooks y el estado del remoto.",
        git_signing_failed:
          "No se pudo firmar el commit. Comprueba la configuración de firma.",
        git_limit:
          "La revisión supera el límite de Legion. Reduce el conjunto de cambios.",
        invalid_transition:
          "Comprueba la rama, los conflictos y los cambios preparados.",
        task_conflict:
          "Hay una operación Git pendiente. Termínala antes de continuar.",
        operation_uncertain:
          "Resultado incierto. Comprueba el historial y el remoto antes de repetir.",
        git_unavailable:
          change.action === "publish"
            ? "Comprueba el destino de publicación de origin."
            : "Git no está disponible.",
      };
      report(errors[code] ?? reason(error));
    } finally {
      refresh((v) => v + 1);
      working(false);
    }
  }
  const [notice, setNotice] = useState("");
  useEffect(() => {
    let live = true;
    setRef("");
    setNotice("Consultando…");
    api
      .status()
      .then((result) => {
        if (!live) return;
        setChanges(result.changes);
        setRef(result.branch ?? "");
        setHead(result.head ?? "");
        branch(result.branch ?? "HEAD");
        setNotice(result.changes.length ? "" : "Sin cambios");
      })
      .catch((e) => {
        if (!live) return;
        setChanges([]);
        setHead("");
        branch("");
        setNotice(reason(e));
      });
    return () => {
      live = false;
    };
  }, [version, api, branch, gitVersion]);
  return (
    <>
      <div className="switch">
        <button aria-pressed={!git} onClick={() => setGit(false)}>
          <Files />
          Archivos
        </button>
        <button
          aria-pressed={git}
          onClick={() => {
            setGit(true);
            refresh((v) => v + 1);
          }}
        >
          <GitBranch />
          Git {changes.length || ""}
        </button>
      </div>
      <div className="label">
        <strong title={project.path}>{project.name}</strong>
        <button title="Actualizar" onClick={() => refresh((v) => v + 1)}>
          <RefreshCw />
        </button>
      </div>
      <div className="scroll explorer">
        {git ? (
          <>
            <div className="gitPanel">
              <div className="gitRef">
                <GitBranch />
                <strong>{refName || (head ? "HEAD separado" : "Git")}</strong>
                <small>{head.slice(0, 8)}</small>
              </div>
              <textarea
                aria-label="Mensaje del commit"
                ref={messageBox}
                placeholder="Mensaje del commit"
                disabled={busy}
                value={message}
                onChange={(e) => setMessage(e.target.value)}
              />
              <div className="gitActions">
                <button
                  className="commit"
                  disabled={blocked || !staged || !message.trim() || tooLong}
                  onClick={() => mutate({ action: "commit", message })}
                >
                  <GitCommitHorizontal />
                  Commit · {staged}
                </button>
                <button
                  className="publish"
                  disabled={blocked || !head}
                  title="Publicar la rama en origin"
                  onClick={() => mutate({ action: "publish" })}
                >
                  <Upload />
                  Publicar
                </button>
              </div>
              {tooLong && <small>El mensaje supera los 4096 bytes.</small>}
              {conflict && (
                <small>
                  Resuelve los conflictos en Git antes de continuar.
                </small>
              )}
              {dirtyPath && (
                <small>Guarda {dirtyPath} para incluir tu edición.</small>
              )}
              <small role="status">
                {busy ? "Operación en curso…" : result}
              </small>
              {notice && <small>{notice}</small>}
            </div>
            {(["staged", "worktree"] as const).map(
              (side) =>
                changes.some((c) => c[side]) && (
                  <div key={side}>
                    <small>
                      {side === "staged" ? "Preparados" : "Cambios"}
                    </small>
                    {changes
                      .filter((c) => c[side])
                      .map((c) => (
                        <div className="gitRow" key={c.path}>
                          <button
                            title={c.path}
                            onClick={() => preview(c.path, side)}
                          >
                            <FileText />
                            <span>{c.path}</span>
                            <b>{c[side]?.[0].toUpperCase()}</b>
                          </button>
                          {side === "worktree" &&
                            c.worktree === "modified" &&
                            (!c.staged || c.staged === "modified") && (
                              <button
                                className="discard"
                                title={"Descartar cambios de " + c.path}
                                aria-label={"Descartar cambios de " + c.path}
                                disabled={blocked || dirtyPath === c.path}
                                onClick={() =>
                                  mutate({ action: "discard", path: c.path })
                                }
                              >
                                <Undo2 />
                              </button>
                            )}
                          {side === "worktree" ? (
                            <button
                              className="stage"
                              title={"Preparar " + c.path}
                              disabled={blocked || dirtyPath === c.path}
                              onClick={() =>
                                mutate({ action: "stage", path: c.path })
                              }
                            >
                              <Plus />
                            </button>
                          ) : (
                            <button
                              className="unstage"
                              title={"Retirar " + c.path}
                              disabled={blocked}
                              onClick={() =>
                                mutate({ action: "unstage", path: c.path })
                              }
                            >
                              <Minus />
                            </button>
                          )}
                        </div>
                      ))}
                  </div>
                ),
            )}
          </>
        ) : (
          <Tree
            gitVersion={gitVersion}
            key={version}
            api={api}
            path=""
            preview={preview}
            menu={popup}
            active={active}
          />
        )}
      </div>
      {menu && (
        <div
          className="fileMenu"
          role="menu"
          onMouseDown={(e) => e.preventDefault()}
          style={{
            left: Math.min(menu.x, innerWidth - 230),
            top: Math.min(menu.y, innerHeight - 160),
          }}
          onBlur={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget)) popup(undefined);
          }}
        >
          <strong>{menu.path}</strong>
          {!menu.directory && (
            <>
              <button autoFocus role="menuitem" onClick={() => act("open")}>
                <ExternalLink />
                Abrir externamente
              </button>
              <button role="menuitem" onClick={() => act("choose")}>
                <AppWindow />
                Abrir con…
              </button>
            </>
          )}
          <button
            autoFocus={menu.directory}
            role="menuitem"
            onClick={() => act("reveal")}
          >
            <FolderSearch />
            {revealTitle}
          </button>
        </div>
      )}
      <History
        history={history}
        api={api}
        project={project.project}
        threads={threads}
        current={current}
        select={select}
        create={create}
        changed={changed}
      />
    </>
  );
}
