import { useEffect, useState } from "react";
import {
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

type Preview = (title: string, load: Promise<string>, diff?: boolean) => void;
function Tree({
  api,
  path,
  preview,
}: {
  api: Client;
  path: string;
  preview: Preview;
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
                  : preview(
                      full,
                      api.read(full).then((r) => r.text),
                    )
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
            {open && <Tree api={api} path={full} preview={preview} />}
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
}: {
  project: Project;
  api: Client;
  threads: Thread[];
  current?: string;
  select: (t: Thread) => void;
  create: () => void;
  preview: Preview;
  branch: (b: string) => void;
}) {
  const [git, setGit] = useState(false);
  const [version, refresh] = useState(0);
  const [changes, setChanges] = useState<Change[]>([]);
  const [notice, setNotice] = useState("");
  useEffect(() => {
    setNotice("Consultando…");
    api
      .status()
      .then((result) => {
        setChanges(result.changes);
        branch(result.branch ?? "HEAD");
        setNotice(result.changes.length ? "" : "Sin cambios");
      })
      .catch((e) => {
        setChanges([]);
        branch("");
        setNotice(reason(e));
      });
  }, [version, api, branch]);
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
                          onClick={() =>
                            preview(c.path, api.diff(c.path, side), true)
                          }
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
          <Tree key={version} api={api} path="" preview={preview} />
        )}
      </div>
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
