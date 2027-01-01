import { useEffect, useRef, useState } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import {
  ChevronDown,
  SquareTerminal,
  Trash2,
  Activity,
  OctagonPause,
  X,
} from "lucide-react";
import { Client, reason, liveTerminals, confirmTerminalEnd } from "./platform";
import "@xterm/xterm/css/xterm.css";
import "./terminal.css";

type Opened = {
  id: string;
  cwd: string;
  shell: string;
  pid: number;
  branch?: string;
  cancelled?: boolean;
};
type Output = { bytes: string; exit?: number };
type Job = { pid: number; group: number; foreground: boolean };

// Scope the packaged style nonce to xterm's generated font and colour rules.
function terminalDocument() {
  const nonce = document.querySelector<HTMLMetaElement>(
    'meta[name="editor-style"]',
  )!.content;
  return new Proxy(document, {
    get(doc, key) {
      if (key === "createElement")
        return (name: string, opts?: ElementCreationOptions) => {
          const element = doc.createElement(name, opts);
          if (name === "style") element.nonce = nonce;
          return element;
        };
      const value = Reflect.get(doc, key, doc);
      return typeof value === "function" ? value.bind(doc) : value;
    },
  });
}

export function TerminalPanel({
  project,
  api,
  active,
  hide,
  dispose,
}: {
  project: string;
  api: Client;
  active: boolean;
  hide: () => void;
  dispose: () => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const [session, opened] = useState<Opened>();
  const [status, report] = useState("Abriendo…");
  const [jobs, list] = useState<Job[]>();
  const [height, size] = useState(240);
  const [finished, finish] = useState(false);
  const visible = useRef(active);
  const focus = useRef<() => void>(() => {});
  const control = useRef<(action: string, group?: number) => void>(() => {});
  useEffect(() => {
    visible.current = active;
    if (active) focus.current();
  }, [active]);
  useEffect(() => {
    const term = new Terminal({
      documentOverride: terminalDocument(),
      fontFamily: "Menlo, monospace",
      fontSize: 12,
      scrollback: 3000,
      cursorBlink: true,
      theme: {
        background: "#14161a",
        foreground: "#e1e6ef",
        cursor: "#91cdff",
        selectionBackground: "#3e5370",
      },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    const node = host.current!;
    term.open(node);
    fit.fit();
    let live = true,
      stopped = false,
      id = "",
      timer = 0,
      frame = 0;
    function resize() {
      if (!live || !visible.current || !node.clientWidth || !node.clientHeight)
        return;
      fit.fit();
    }
    focus.current = () => {
      resize();
      term.focus();
    };
    term.attachCustomKeyEventHandler(
      (event) => !(event.ctrlKey && event.code === "Backquote"),
    );
    if (visible.current) term.focus();
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(resize);
    });
    observer.observe(node);
    const call = <T,>(action: string, extra: Record<string, unknown> = {}) =>
      api.terminal<T>({ action, id, ...extra });
    let idle = 0;
    function fail(error: unknown) {
      if (!live || (stopped && !id)) return;
      if (
        !id ||
        (error instanceof Error ? error.message : String(error)) ===
          "not_active"
      ) {
        id = "";
        liveTerminals.delete(project);
      } else {
        void call("close")
          .then(() => {
            if (live) {
              id = "";
              liveTerminals.delete(project);
            }
          })
          .catch(() => {
            /* Keep the warning if a process may still be alive. */
          });
      }
      stopped = true;
      finish(true);
      report(reason(error));
    }
    function schedule(ms: number) {
      timer = window.setTimeout(read, ms);
    }
    async function read() {
      if (!live || stopped) return;
      try {
        const data = await call<Output>("read");
        if (!live || stopped) return;
        if (data.bytes) {
          idle = 0;
          const bytes = Uint8Array.from(atob(data.bytes), (c) =>
            c.charCodeAt(0),
          );
          term.write(bytes, () => {
            if (live && !stopped) schedule(0);
          });
        } else if (data.exit != null) {
          stopped = true;
          await call("close");
          id = "";
          liveTerminals.delete(project);
          finish(true);
          report("Salida · " + data.exit);
        } else schedule(visible.current ? Math.min(300, 45 * ++idle) : 900);
      } catch (e) {
        fail(e);
      }
    }
    // Serialize keyboard and paste. Retry only an explicit refusal of a whole block.
    let sending = false,
      queued = 0;
    const queue: Uint8Array[] = [];
    async function drain() {
      if (sending) return;
      sending = true;
      try {
        while (live && !stopped && queue.length) {
          const block = queue[0];
          try {
            await call("write", { bytes: btoa(String.fromCharCode(...block)) });
          } catch (e) {
            if (
              (e instanceof Error ? e.message : String(e)) !== "terminal_busy"
            )
              throw e;
            await new Promise((resolve) => setTimeout(resolve, 40));
            continue;
          }
          queued -= block.length;
          queue.shift();
        }
      } catch (e) {
        fail(e);
      } finally {
        sending = false;
      }
    }
    function input(bytes: Uint8Array) {
      if (!id || stopped || !live) return;
      if (queued + bytes.length > 262144) {
        report("Entrada demasiado larga. Pega bloques más pequeños.");
        return;
      }
      for (let i = 0; i < bytes.length; i += 8192)
        queue.push(bytes.subarray(i, i + 8192));
      queued += bytes.length;
      idle = 0;
      void drain();
    }
    term.onData((data) => input(new TextEncoder().encode(data)));
    term.onBinary((data) =>
      input(Uint8Array.from(data, (c) => c.charCodeAt(0))),
    );
    term.onResize(({ rows, cols }) => {
      if (id && !stopped) call("resize", { rows, cols }).catch(fail);
    });
    control.current = async (action, group) => {
      if (!live) return;
      try {
        if (
          (action === "stop_job" || action === "close") &&
          id &&
          !(await confirmTerminalEnd(project, group))
        )
          return;
        if (action === "close") {
          stopped = true;
          if (id) await call("close");
          id = "";
          dispose();
        } else if (action === "processes") {
          const data = await call<{ processes: Job[] }>("processes");
          list(data.processes);
        } else {
          await call(action, group ? { group } : {});
          list(undefined);
          term.focus();
        }
      } catch (e) {
        if (
          action === "close" &&
          (e instanceof Error ? e.message : String(e)) === "not_active"
        ) {
          dispose();
          return;
        }
        report(reason(e));
      }
    };
    api
      .terminal<Opened>({ action: "open", rows: term.rows, cols: term.cols })
      .then((r) => {
        if (!live) return;
        if (r.cancelled) {
          dispose();
          return;
        }
        id = r.id;
        liveTerminals.add(project);
        opened(r);
        report("");
        resize();
        return call("resize", { rows: term.rows, cols: term.cols }).then(read);
      })
      .catch(fail);
    return () => {
      liveTerminals.delete(project);
      live = false;
      clearTimeout(timer);
      cancelAnimationFrame(frame);
      observer.disconnect();
      term.dispose();
    };
  }, [api, project]);
  return (
    <div className="pty" hidden={!active} style={{ height }}>
      <div
        className="grip"
        role="separator"
        aria-label="Altura de la terminal"
        onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
        onPointerMove={(e) => {
          if (e.currentTarget.hasPointerCapture(e.pointerId))
            size(Math.max(144, innerHeight - e.clientY));
        }}
      />
      <div className="ptyBar">
        <SquareTerminal />
        <b>{session?.shell.split("/").pop() ?? "Terminal"}</b>
        {session && (
          <strong title={"Inicio · " + session.cwd}>
            {session.cwd} · {session.branch ?? "sin rama"}
          </strong>
        )}
        <span className="grow" />
        <button
          title="Procesos"
          disabled={!session || finished}
          onClick={() =>
            jobs ? list(undefined) : control.current("processes")
          }
        >
          <Activity />
        </button>
        <button
          title="Interrumpir · Ctrl+C"
          disabled={!session || finished}
          onClick={() => control.current("interrupt")}
        >
          <OctagonPause />
        </button>
        <button title="Ocultar terminal" onClick={hide}>
          <ChevronDown />
        </button>
        <button
          title="Cerrar terminal"
          disabled={!session && !finished}
          onClick={() => control.current("close")}
        >
          <Trash2 />
        </button>
      </div>
      {status && <small role="status">{status}</small>}
      {jobs && !finished && (
        <div className="ptyJobs">
          {jobs.map((j) => (
            <div key={j.pid}>
              PID {j.pid} · {j.foreground ? "Primer plano" : "Fondo"}{" "}
              {j.group !== session?.pid && (
                <button
                  title={"Detener grupo " + j.group}
                  onClick={() => control.current("stop_job", j.group)}
                >
                  <X />
                </button>
              )}
            </div>
          ))}
        </div>
      )}
      <div className="ptyScreen" ref={host} />
    </div>
  );
}
