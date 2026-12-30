import { useEffect, useState } from "react";
import {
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
  MessageSquare,
  SquarePen,
} from "lucide-react";
import { Client, Project, Thread, Entry, Change, reason } from "./platform";

import { External, revealTitle } from "./Editor";
type Preview = (title: string, side?: string) => void;
type Menu = { path: string; directory: boolean; x: number; y: number };
function Tree({
  api,
  path,
  preview,
  menu,
  active,
}: {
  api: Client;
  path: string;
  preview: Preview;
  menu: (item: Menu) => void;
  active?: string;
}) {
  const [entries, setEntries] = useState<Entry[]>([]);
  const [error, setError] = useState("");
  const [expanded, setExpanded] = useState<string[]>([]);
  useEffect(() => {
    api
      .files(path)
      .then(setEntries)
      .catch((e) => setError(reason(e)));
  }, [path, api]);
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
    </div>
  );
}
export function Sidebar({
  project,
  api,
  threads,
  current,
  select,
  create,
  preview,
  branch,
  external,
  gitVersion,
  active,
}: {
  project: Project;
  api: Client;
  threads: Thread[];
  current?: string;
  select: (t: Thread) => void;
  create: () => void;
  preview: Preview;
  branch: (b: string) => void;
  external: External;
  gitVersion: number;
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
  const [changes, setChanges] = useState<Change[]>([]);
  const [notice, setNotice] = useState("");
  useEffect(() => {
    let live = true;
    setNotice("Consultando…");
    api
      .status()
      .then((result) => {
        if (!live) return;
        setChanges(result.changes);
        branch(result.branch ?? "HEAD");
        setNotice(result.changes.length ? "" : "Sin cambios");
      })
      .catch((e) => {
        if (!live) return;
        setChanges([]);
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
            {notice && <small>{notice}</small>}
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
                        <button
                          key={c.path}
                          title={c.path}
                          onClick={() => preview(c.path, side)}
                        >
                          <FileText />
                          <span>{c.path}</span>
                          <b>{c[side]?.[0].toUpperCase()}</b>
                        </button>
                      ))}
                  </div>
                ),
            )}
          </>
        ) : (
          <Tree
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
      <div className="label split">
        Conversaciones
        <button title="Nueva conversación" onClick={create}>
          <SquarePen />
        </button>
      </div>
      <div className="scroll history">
        {threads.map((t) => (
          <button
            title={t.title}
            key={t.thread}
            aria-current={current === t.thread}
            onClick={() => select(t)}
          >
            <MessageSquare />
            <span>{t.title}</span>
          </button>
        ))}
      </div>
    </>
  );
}
