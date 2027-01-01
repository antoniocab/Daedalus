import { useEffect, useRef, useState } from "react";
import {
  confirmTerminalEnd,
  confirmWork,
  Client,
  native,
  pendingGit,
  reason,
} from "./platform";

export type FileBuffer = {
  kind: "file";
  title: string;
  revision: string;
  saved: string;
  text: string;
};
export type DocumentState =
  | FileBuffer
  | {
      kind: "diff" | "loading" | "error";
      side?: string;
      title: string;
      text: string;
    };

export const guards = new Map<string, () => Promise<boolean>>();
window.prepareQuit = async () => {
  if (!(await confirmWork())) return false;
  await window.flushDrafts();
  for (const allow of guards.values()) if (!(await allow())) return false;
  return pendingGit.size === 0 && (await confirmTerminalEnd());
};

export function useDocument(
  project: string,
  api: Client,
  mark: (id: string, dirty: boolean) => void,
) {
  const [doc, display] = useState<DocumentState>();
  const current = useRef<DocumentState | undefined>(undefined);
  const seq = useRef(0);
  const pending = useRef(false);
  const [saving, setSaving] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [notice, warn] = useState("");
  const [gitVersion, refresh] = useState(0);

  function edited() {
    const d = current.current;
    const modified = d?.kind === "file" && d.text !== d.saved;
    setDirty(modified);
    mark(project, modified);
  }
  function show(d?: DocumentState) {
    current.current = d;
    display(d);
    warn("");
    edited();
  }

  async function save() {
    const file = current.current;
    if (pending.current) return false;
    if (file?.kind !== "file" || file.text === file.saved) return true;
    const snapshot = file.text;
    if (
      snapshot.includes("\0") ||
      new TextEncoder().encode(snapshot).length > 128 * 1024
    ) {
      warn(
        "El texto debe ocupar como máximo 128 KiB en UTF-8 y no contener caracteres nulos.",
      );
      return false;
    }
    pending.current = true;
    setSaving(true);
    try {
      const result = await api.save(file.title, file.revision, snapshot);
      if (!result.revision)
        throw Error("Falta la revisión del archivo guardado.");
      file.revision = result.revision;
      file.saved = snapshot;
      edited();
      warn("");
      refresh((v) => v + 1);
      // A keystroke during the write belongs to a newer, still unsaved version.
      return file.text === snapshot;
    } catch (error) {
      warn(reason(error));
      return false;
    } finally {
      pending.current = false;
      setSaving(false);
    }
  }

  async function allow() {
    if (pendingGit.has(project)) {
      warn("Espera a que termine la operación Git.");
      return false;
    }
    if (pending.current) return false;
    const d = current.current;
    if (d?.kind !== "file" || d.text === d.saved) return true;
    const snapshot = d.text;
    pending.current = true;
    let choice: string;
    try {
      choice = await native<string>("unsaved", { name: d.title });
    } catch (e) {
      warn(reason(e));
      return false;
    } finally {
      pending.current = false;
    }
    if (d !== current.current || d.text !== snapshot) return false;
    if (choice === "save") return save();
    return choice === "discard";
  }
  useEffect(() => {
    guards.set(project, allow);
    return () => {
      guards.delete(project);
    };
  }, [project]);

  async function close() {
    if (!(await allow())) return false;
    ++seq.current;
    show();
    return true;
  }
  async function patchApplied() {
    refresh((v) => v + 1);
    const file = current.current;
    if (!file) return;
    if (file.kind === "diff") {
      ++seq.current;
      show();
      return;
    }
    if (file.kind === "loading") {
      await open(file.title, file.side);
      return;
    }
    if (file.kind !== "file") return;
    const request = ++seq.current;
    const revision = file.revision;
    try {
      const disk = await api.read(file.title);
      if (
        request !== seq.current ||
        file !== current.current ||
        file.revision !== revision ||
        disk.revision === revision
      )
        return;
      if (pending.current || file.text !== file.saved) {
        warn(
          "El parche cambió el archivo en disco. Conservamos tu edición. Copia tus cambios antes de recargar.",
        );
        return;
      }
      show({ kind: "file", title: file.title, ...disk, saved: disk.text });
    } catch (e) {
      if (request === seq.current) warn(reason(e));
    }
  }

  async function open(title: string, side?: string, reload = false) {
    if (
      !reload &&
      !side &&
      current.current?.kind === "file" &&
      current.current.title === title
    )
      return;
    if (!(await allow())) return;
    const request = ++seq.current;
    const previous = current.current;
    const snapshot = previous?.text;
    if (!reload) show({ kind: "loading", side, text: "Cargando…", title });
    try {
      const loaded: DocumentState = side
        ? { kind: "diff", title, text: await api.diff(title, side) }
        : await api.read(title).then((r) => ({
            kind: "file" as const,
            title,
            ...r,
            saved: r.text,
          }));
      if (request !== seq.current) return;
      if (reload && previous?.text !== snapshot) {
        warn("El texto ha cambiado durante la recarga.");
        return;
      }
      show(loaded);
    } catch (e) {
      if (request !== seq.current) return;
      if (reload) warn(reason(e));
      else show({ kind: side ? "diff" : "error", title, text: reason(e) });
    }
  }
  return {
    doc,
    open,
    close,
    save,
    edited,
    dirty,
    saving,
    notice,
    warn,
    gitVersion,
    patchApplied,
    gitChanged: (discarded?: string) => {
      const file = current.current;
      if (
        discarded &&
        file?.kind === "file" &&
        file.title === discarded &&
        file.text === file.saved
      ) {
        void open(discarded, undefined, true);
        return;
      }
      if (current.current?.kind === "diff") {
        ++seq.current;
        show();
      }
    },
  };
}
