export type ClockMode = "off" | "review" | "auto";
export type Project = {
  project: string;
  name: string;
  path: string;
  thread?: string;
};
export type Thread = { thread: string; title: string; archived?: boolean };
export type Entry = { name: string; directory: boolean };
export const liveTerminals = new Set<string>();
export function confirmTerminalEnd(project?: string, group?: number) {
  if (project ? !liveTerminals.has(project) : !liveTerminals.size)
    return Promise.resolve(true);
  return native<boolean>("confirmTerminalEnd", { project, group });
}
export const pendingGit = new Set<string>();
const activity = new Map<string, Set<string>>();
export function trackWork(project: string, job: string, active: boolean) {
  const jobs = activity.get(project) ?? new Set<string>();
  if (active) jobs.add(job);
  else jobs.delete(job);
  if (jobs.size) activity.set(project, jobs);
  else activity.delete(project);
}
export function clearWork(project: string) {
  activity.delete(project);
}
export async function confirmWork(project?: string) {
  const git = project ? pendingGit.has(project) : pendingGit.size > 0;
  if (git || (project ? activity.has(project) : activity.size > 0))
    return (await native<boolean>("confirmWork", { project, git })) && !git;
  return true;
}
export type Mutation =
  | { action: "stage" | "unstage" | "discard"; path: string }
  | { action: "commit"; message: string }
  | { action: "publish" };
export type Change = { path: string; worktree?: string; staged?: string };
export type Body = {
  kind: string;
  message?: { text: string };
  provider?: string;
  text?: string;
  cause?: string;
  request?: string;
};
type Operation = Record<string, unknown>;
declare global {
  interface Window {
    webkit: {
      messageHandlers: {
        desktop: { postMessage: (input: Operation) => Promise<unknown> };
      };
    };
    flushDrafts: () => Promise<boolean>;
    prepareQuit: () => Promise<boolean>;
    closeActive: () => void;
  }
}
export const platform = /Mac/.test(navigator.platform)
  ? "mac"
  : /Win/.test(navigator.platform)
    ? "windows"
    : "linux";
export const modifier = platform === "mac" ? "⌘" : "Ctrl+";
export async function native<T>(op: string, args: Operation = {}): Promise<T> {
  const result = await window.webkit.messageHandlers.desktop.postMessage(
    JSON.parse(JSON.stringify({ op, ...args })),
  );
  return result as T;
}
export function client(project: string) {
  function call<T>(op: string, operation: Operation) {
    return native<T>(op, { project, operation });
  }
  return {
    clockProfile: (mode?: ClockMode) =>
      call<{ mode: ClockMode; pending?: boolean; unreadable?: boolean }>(
        "computer",
        {
          action: "profile",
          mode,
        },
      ),
    clockFormat: (thread: string, mode: string) =>
      call<{
        status: string;
        initial?: number;
        hours?: number;
        pending?: boolean;
      }>("computer", { action: "clock_format", thread, mode }),
    testClock: (thread: string) =>
      call<{
        status?: "off" | "denied";
        original?: string;
        corrected?: string;
      }>("computer", { action: "test_clock", thread }),
    observeClock: (thread: string, key?: string) =>
      call<{ status: "visible" | "denied" | "unverified" | "off" }>(
        "computer",
        {
          action: key ? "agent_clock" : "observe_clock",
          key,
          thread,
        },
      ),
    terminal: <T>(operation: Operation) => call<T>("terminal", operation),
    usage: <T>(operation: Operation) => call<T>("usage", operation),
    preferences: <T>(operation: Operation) => call<T>("preferences", operation),
    goal: <T>(operation: Operation) => call<T>("goal", operation),
    memory: <T>(operation: Operation) => call<T>("memory", operation),
    chat: <T>(operation: Operation) => call<T>("chat", operation),
    files: (path: string, after?: string) =>
      call<{ entries: Entry[]; more: boolean }>("files", {
        action: "list",
        path,
        after,
      }),
    read: (path: string) =>
      call<{ text: string; revision: string }>("files", {
        action: "read",
        path,
      }),
    save: (path: string, revision: string, text: string) =>
      call<{ revision: string }>("files", {
        action: "save",
        path,
        revision,
        text,
      }),
    desktop: (path: string, action: "open" | "choose" | "reveal") =>
      native("desktop", {
        project,
        choose: action === "choose",
        operation: {
          path,
          action: action === "reveal" ? "reveal" : "open_external",
        },
      }),
    async gitChange(change: Mutation) {
      if (pendingGit.has(project))
        throw Error("Ya hay una operación Git en curso.");
      pendingGit.add(project);
      try {
        return await call<{ cancelled?: boolean; head?: string }>(
          "git_change",
          change,
        );
      } finally {
        pendingGit.delete(project);
      }
    },
    async status() {
      let head: string | undefined;
      let cursor: unknown, branch: string | undefined;
      const changes: Change[] = [];
      do {
        const page = await call<{
          changes: Change[];
          branch?: string;
          head?: string;
          next?: unknown;
        }>("git", { action: "status", cursor });
        changes.push(...page.changes);
        branch = page.branch;
        head = page.head;
        cursor = page.next;
      } while (cursor);
      return { changes, branch, head };
    },
    async diff(path: string, side: string) {
      let cursor: unknown,
        patch = "";
      do {
        const page = await call<{
          binary: boolean;
          patch: string;
          next?: unknown;
        }>("git", { action: "diff", path, side, cursor });
        if (page.binary) return "Archivo binario";
        patch += page.patch;
        cursor = page.next;
      } while (cursor);
      return patch;
    },
  };
}
export type Client = ReturnType<typeof client>;
export function reason(e: unknown) {
  const text = e instanceof Error ? e.message : String(e);
  const messages: Record<string, string> = {
    patch_conflict:
      "El archivo cambió en disco. Tu edición sigue aquí. Copia los cambios que quieras conservar antes de recargar.",
    operation_uncertain:
      "Legion no pudo confirmar el resultado. Comprueba el estado del proyecto antes de repetir la operación.",
    draft_conflict: "El borrador cambió en otra sesión. Tu texto sigue aquí.",
    provider_unavailable:
      "El proveedor no está disponible. Comprueba su CLI y el modelo.",
    terminal_unavailable: "La terminal no está disponible.",
    not_active: "La sesión de terminal terminó. Abre otra para continuar.",
    terminal_busy: "La terminal está ocupada.",
    git_config_unsupported: "La configuración local de Git incluye rutas externas o core.worktree. Usa Git en la terminal.",
    git_filtered_path: "Este archivo usa un filtro de Git. Usa la terminal con Git LFS o el filtro configurado.",
    not_repository: "Esta carpeta no es un repositorio Git.",
    task_conflict:
      "El contexto cambió. Revisa la selección antes de volver a enviar.",
    permission_denied: "Legion denegó el acceso.",
    invalid_request: "Solicitud no válida. Comprueba el tamaño y el formato.",
    project_identity_conflict:
      "La carpeta cambió de identidad. Revisa el vínculo del proyecto en Legion.",
  };
  return messages[text] ?? text;
}
