import { useEffect, useRef, useState } from "react";
import { ShieldCheck, Lock, ShieldOff, ChevronDown, Check } from "lucide-react";
import type { ClockMode } from "./platform";

const modes = {
  off: [ShieldOff, "Desactivado", "Bloquear las pruebas de escritorio."],
  review: [Lock, "Pedir aprobación", "Preguntar antes de abrir Reloj."],
  auto: [
    ShieldCheck,
    "Automático",
    "Permitir la prueba de Reloj sin preguntar en cada turno.",
  ],
} as const;

export function ClockPermissions({
  mode,
  disabled,
  change,
}: {
  mode: ClockMode;
  disabled: boolean;
  change: (value: ClockMode) => Promise<void>;
}) {
  const [open, toggle] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const [Icon, label] = modes[mode];
  useEffect(() => {
    if (!open) return;
    const close = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) toggle(false);
    };
    document.addEventListener("pointerdown", close);
    return () => document.removeEventListener("pointerdown", close);
  }, [open]);
  return (
    <div
      ref={root}
      className="clockPermissions"
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          toggle(false);
          root.current?.querySelector("button")?.focus();
        }
      }}
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget)) toggle(false);
      }}
    >
      <button
        className="clockMode"
        title={"Computer Use · " + label}
        aria-label={"Computer Use · " + label}
        data-mode={mode}
        disabled={disabled}
        aria-expanded={open}
        onClick={() => toggle(!open)}
      >
        <Icon />
        <span>{label}</span>
        <ChevronDown />
      </button>
      {open && !disabled && (
        <div
          className="clockOptions"
          role="group"
          aria-label="Permisos del proyecto"
        >
          <small>Computer Use · Este proyecto</small>
          {(Object.keys(modes) as ClockMode[]).map((value) => {
            const [Symbol, name, description] = modes[value];
            return (
              <button
                key={value}
                data-clock={value}
                aria-pressed={mode === value}
                onClick={() => {
                  toggle(false);
                  if (mode !== value) void change(value);
                }}
              >
                <Symbol />
                <span>
                  {name}
                  <small>{description}</small>
                </span>
                {mode === value && <Check />}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
