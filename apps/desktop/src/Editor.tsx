import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { EditorState, Text } from "@codemirror/state";
import {
  EditorView,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
  ViewUpdate,
} from "@codemirror/view";
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
  undo,
  redo,
} from "@codemirror/commands";
import { bracketMatching } from "@codemirror/language";
import { openSearchPanel, searchKeymap, search } from "@codemirror/search";
import { rust } from "@codemirror/lang-rust";
import { javascript } from "@codemirror/lang-javascript";
import { python } from "@codemirror/lang-python";
import { markdown } from "@codemirror/lang-markdown";
import { html } from "@codemirror/lang-html";
import { css } from "@codemirror/lang-css";
import { json } from "@codemirror/lang-json";
import { oneDark } from "@codemirror/theme-one-dark";
import {
  ArrowLeft,
  ExternalLink,
  FilePenLine,
  FolderSearch,
  RotateCcw,
  Search,
  Undo2,
  Redo2,
} from "lucide-react";
import { FileBuffer, useDocument } from "./documents";
import { modifier, platform } from "./platform";
import "./editor.css";

function language(path: string) {
  const ext = path.split(".").at(-1)?.toLowerCase();
  switch (ext) {
    case "rs":
      return { label: "Rust", mode: rust() };
    case "ts":
    case "tsx":
      return {
        label: "TypeScript",
        mode: javascript({ typescript: true, jsx: ext === "tsx" }),
      };
    case "jsx":
    case "js":
    case "mjs":
    case "cjs":
      return { label: "JavaScript", mode: javascript({ jsx: ext === "jsx" }) };
    case "py":
      return { label: "Python", mode: python() };
    case "md":
    case "markdown":
      return { label: "Markdown", mode: markdown() };
    case "html":
    case "htm":
      return { label: "HTML", mode: html() };
    case "css":
      return { label: "CSS", mode: css() };
    case "json":
      return { label: "JSON", mode: json() };
    default:
      return { label: "Texto", mode: [] };
  }
}

// CodeMirror indexes line breaks as one character. Keep the original delimiter
// on untouched lines (including mixed files), and the original UTF-8 BOM.
function source(file: FileBuffer) {
  const bom = file.text.startsWith("\uFEFF") ? "\uFEFF" : "";
  const raw = file.text.slice(bom.length);
  const original = raw.match(/\r\n?|\n/g) ?? [];
  const eol = original[0] ?? "\n";
  let breaks = original.slice();
  const initial = Text.of(raw.split(/\r\n?|\n/));
  function update(u: ViewUpdate) {
    if (u.state.doc.eq(initial)) {
      breaks = original.slice();
      file.text = bom + raw;
      return;
    }
    const next: string[] = [];
    let start = 0;
    u.changes.iterChanges((from, to, _a, _b, inserted) => {
      const first = u.startState.doc.lineAt(from).number - 1;
      const last = u.startState.doc.lineAt(to).number - 1;
      for (let i = start; i < first; i++) next.push(breaks[i]);
      for (let i = 0; i < inserted.lines - 1; i++)
        next.push(first + i < last ? breaks[first + i] : eol);
      start = last;
    });
    breaks = next.concat(breaks.slice(start));
    let index = 0;
    file.text =
      bom + u.state.doc.toString().replace(/\n/g, () => breaks[index++]);
  }
  return {
    initial,
    update,
    ending:
      new Set(original).size > 1
        ? "Mixto"
        : eol === "\r\n"
          ? "CRLF"
          : eol === "\r"
            ? "CR"
            : "LF",
  };
}

// Same scalar boundaries as the reader, now as jumps in one editable document.
function offsets(doc: Text) {
  const text = doc.toString(),
    pages = [0];
  let count = 0,
    lastBreak = 0,
    start = 0;
  for (let i = 0; i < text.length;) {
    const code = text.codePointAt(i)!;
    i += code > 0xffff ? 2 : 1;
    if (code === 10) lastBreak = i;
    if (++count === 8192 && i < text.length) {
      if (lastBreak - start >= 4096) i = lastBreak;
      pages.push(i);
      start = i;
      count = 0;
    }
  }
  return pages;
}

export const revealTitle =
  platform === "mac" ? "Mostrar en Finder" : "Mostrar en carpeta";
export type External = (
  path: string,
  action: "open" | "choose" | "reveal",
) => void;
export function Editor({
  state,
  file,
  external,
  visible,
}: {
  state: ReturnType<typeof useDocument>;
  file: FileBuffer;
  external: External;
  visible: boolean;
}) {
  const mount = useRef<HTMLDivElement>(null);
  const editor = useRef<EditorView | null>(null);
  const [cursor, locate] = useState({ line: 1, col: 1, index: 0 });
  const [pages, setPages] = useState([0]);
  const [format, describe] = useState("");
  useLayoutEffect(() => {
    const lang = language(file.title);
    const doc = source(file);
    describe("UTF-8 · " + doc.ending + " · " + lang.label);
    let jumps = offsets(doc.initial);
    setPages(jumps);
    locate({ line: 1, col: 1, index: 0 });
    const view = new EditorView({
      parent: mount.current!,
      doc: doc.initial,
      extensions: [
        EditorView.cspNonce.of(
          document.querySelector<HTMLMetaElement>('meta[name="editor-style"]')!
            .content,
        ),
        EditorView.contentAttributes.of({
          "aria-label": "Contenido de " + file.title,
          spellcheck: "false",
          autocorrect: "off",
          autocapitalize: "off",
        }),
        EditorState.phrases.of({
          Find: "Buscar",
          Replace: "Reemplazar",
          next: "Siguiente",
          previous: "Anterior",
          all: "Todos",
          "match case": "Mayúsculas",
          regexp: "Expresión regular",
          "by word": "Palabra completa",
          replace: "Reemplazar",
          "replace all": "Reemplazar todo",
          close: "Cerrar",
        }),
        history(),
        lineNumbers(),
        highlightActiveLine(),
        highlightActiveLineGutter(),
        bracketMatching(),
        lang.mode,
        oneDark,
        search({ top: true }),
        keymap.of([
          ...searchKeymap,
          ...historyKeymap,
          ...defaultKeymap,
          indentWithTab,
        ]),
        EditorView.updateListener.of((u) => {
          if (u.docChanged) {
            doc.update(u);
            state.edited();
            jumps = offsets(u.state.doc);
            setPages(jumps);
          }
          if (u.docChanged || u.selectionSet) {
            const at = u.state.selection.main.head,
              line = u.state.doc.lineAt(at);
            const after = jumps.findIndex((p) => p > at);
            locate({
              line: line.number,
              col: at - line.from + 1,
              index: (after === -1 ? jumps.length : after) - 1,
            });
          }
        }),
      ],
    });
    editor.current = view;
    return () => {
      view.destroy();
      editor.current = null;
    };
  }, [file]);
  useEffect(() => {
    if (visible) {
      editor.current?.requestMeasure();
      editor.current?.focus();
    }
  }, [visible, file]);
  function jump(n: number) {
    const view = editor.current;
    if (!view || pages[n] === undefined) return;
    const anchor = pages[n];
    view.dispatch({
      selection: { anchor },
      effects: EditorView.scrollIntoView(anchor, { y: "start", x: "start" }),
    });
    view.focus();
  }
  return (
    <>
      <header className="editorTools">
        <button className="back" onClick={state.close}>
          <ArrowLeft />
          Volver al chat
        </button>
        <div className="grow" />
        <button title="Deshacer" onClick={() => undo(editor.current!)}>
          <Undo2 />
        </button>
        <button title="Rehacer" onClick={() => redo(editor.current!)}>
          <Redo2 />
        </button>
        <button
          title={"Buscar · " + modifier + "F"}
          onClick={() => openSearchPanel(editor.current!)}
        >
          <Search />
        </button>
        <button
          title="Recargar desde disco"
          disabled={state.saving}
          onClick={() => state.open(file.title, undefined, true)}
        >
          <RotateCcw />
        </button>
        <button
          title="Abrir con otra aplicación…"
          onClick={() => external(file.title, "choose")}
        >
          <ExternalLink />
        </button>
        <button
          title={revealTitle}
          onClick={() => external(file.title, "reveal")}
        >
          <FolderSearch />
        </button>
        <button
          className="saveFile"
          title={"Guardar · " + modifier + "S"}
          disabled={!state.dirty || state.saving}
          onClick={state.save}
        >
          {state.saving ? "Guardando…" : "Guardar"}
        </button>
      </header>
      <div className="filePath">
        <FilePenLine />
        <strong title={file.title}>{file.title}</strong>
        <div className="grow" />
        <small className={state.dirty ? "modified" : ""}>
          {state.dirty ? "Sin guardar" : "Guardado"}
        </small>
      </div>
      <div className="code" ref={mount} />
      <div className="fileStatus">
        <span>
          Línea {cursor.line} · Col. {cursor.col}
        </span>
        {pages.length > 1 && (
          <div className="pager">
            <button
              disabled={!cursor.index}
              onClick={() => jump(cursor.index - 1)}
            >
              Anterior
            </button>
            <span>
              {cursor.index + 1} / {pages.length}
            </span>
            <button
              disabled={cursor.index + 1 === pages.length}
              onClick={() => jump(cursor.index + 1)}
            >
              Siguiente
            </button>
          </div>
        )}
        <span>{format}</span>
      </div>
    </>
  );
}
