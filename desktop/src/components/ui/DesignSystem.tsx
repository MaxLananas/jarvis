import React, { useEffect, useMemo, useState } from "react";

export const DESIGN_TOKENS = {
  colors: {
    bg: "#09090b",
    surface: "#18181b",
    border: "rgba(255,255,255,0.1)",
    accent: "#f59e0b",
    ok: "#10b981",
    danger: "#f43f5e",
    info: "#0ea5e9",
  },
  radius: { sm: "4px", md: "8px", lg: "12px", full: "9999px" },
  spacing: { xs: "4px", sm: "8px", md: "16px", lg: "24px" },
} as const;

export function UiButton({
  children,
  variant = "primary",
  size = "md",
  onClick,
  disabled,
  type = "button",
}: {
  children: React.ReactNode;
  variant?: "primary" | "secondary" | "danger" | "ghost";
  size?: "sm" | "md" | "lg";
  onClick?: () => void;
  disabled?: boolean;
  type?: "button" | "submit" | "reset";
}) {
  const vCls =
    variant === "danger"
      ? "bg-rose-600 hover:bg-rose-500 text-white"
      : variant === "secondary"
      ? "border border-white/15 bg-white/5 hover:bg-white/10 text-zinc-200"
      : variant === "ghost"
      ? "hover:bg-white/10 text-zinc-300"
      : "bg-amber-500 hover:bg-amber-400 text-black font-semibold";
  const sCls =
    size === "sm" ? "px-2.5 py-1 text-xs" : size === "lg" ? "px-5 py-2.5 text-sm" : "px-3.5 py-1.5 text-xs";
  return (
    <button
      type={type}
      onClick={onClick}
      disabled={disabled}
      className={`rounded transition focus-visible:outline-2 focus-visible:outline-amber-400 disabled:opacity-40 ${vCls} ${sCls}`}
    >
      {children}
    </button>
  );
}

export function UiBadge({
  children,
  tone = "neutral",
}: {
  children: React.ReactNode;
  tone?: "neutral" | "ok" | "warn" | "danger" | "info";
}) {
  const cls =
    tone === "ok"
      ? "bg-emerald-500/20 text-emerald-300 border-emerald-500/30"
      : tone === "warn"
      ? "bg-amber-500/20 text-amber-200 border-amber-500/30"
      : tone === "danger"
      ? "bg-rose-500/20 text-rose-200 border-rose-500/30"
      : tone === "info"
      ? "bg-sky-500/20 text-sky-200 border-sky-500/30"
      : "bg-black/40 text-zinc-300 border-white/10";
  return <span className={`px-2 py-0.5 rounded border text-[11px] inline-flex items-center ${cls}`}>{children}</span>;
}

export function UiInput({
  value,
  onChange,
  placeholder,
  type = "text",
  label,
}: {
  value: string;
  onChange: (val: string) => void;
  placeholder?: string;
  type?: string;
  label?: string;
}) {
  return (
    <label className="block space-y-1">
      {label && <span className="text-xs text-zinc-400">{label}</span>}
      <input
        type={type}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={placeholder}
        className="w-full px-3 py-2 rounded bg-black/40 border border-white/15 text-xs text-zinc-100 focus:border-amber-400 outline-none"
      />
    </label>
  );
}

export function UiModal({
  open,
  title,
  onClose,
  children,
}: {
  open: boolean;
  title: string;
  onClose: () => void;
  children: React.ReactNode;
}) {
  if (!open) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4">
      <div className="w-full max-w-lg rounded-lg border border-white/15 bg-zinc-900 p-5 space-y-4">
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-semibold text-zinc-100">{title}</h3>
          <button type="button" onClick={onClose} className="text-xs text-zinc-400 hover:text-white">
            Close
          </button>
        </div>
        {children}
      </div>
    </div>
  );
}

export function UiToast({ message, tone = "info" }: { message: string | null; tone?: "info" | "ok" | "danger" }) {
  if (!message) return null;
  const cls =
    tone === "ok"
      ? "border-emerald-500/40 bg-emerald-950/90 text-emerald-200"
      : tone === "danger"
      ? "border-rose-500/40 bg-rose-950/90 text-rose-200"
      : "border-sky-500/40 bg-sky-950/90 text-sky-200";
  return <div className={`fixed bottom-4 left-4 z-50 px-4 py-2 rounded border text-xs ${cls}`}>{message}</div>;
}

export function UiTabs({
  tabs,
  active,
  onChange,
}: {
  tabs: { id: string; label: string }[];
  active: string;
  onChange: (id: string) => void;
}) {
  return (
    <div className="flex gap-1 border-b border-white/10 pb-2">
      {tabs.map((t) => (
        <button
          key={t.id}
          type="button"
          onClick={() => onChange(t.id)}
          className={`px-3 py-1 rounded text-xs ${
            active === t.id ? "bg-amber-500/20 text-amber-200 border border-amber-400/40" : "text-zinc-400 hover:text-zinc-200"
          }`}
        >
          {t.label}
        </button>
      ))}
    </div>
  );
}

export function UiSkeleton({ className = "h-4 w-full" }: { className?: string }) {
  return <div className={`animate-pulse rounded bg-white/10 ${className}`} />;
}

export function UiSpinner({ size = 16 }: { size?: number }) {
  return (
    <span
      style={{ width: size, height: size }}
      className="inline-block rounded-full border-2 border-amber-400 border-t-transparent animate-spin"
    />
  );
}

export function UiTooltip({ text, children }: { text: string; children: React.ReactNode }) {
  return (
    <span title={text} className="inline-flex items-center">
      {children}
    </span>
  );
}

export function UiSwitch({ checked, onChange, label }: { checked: boolean; onChange: (v: boolean) => void; label?: string }) {
  return (
    <button
      type="button"
      onClick={() => onChange(!checked)}
      className="inline-flex items-center gap-2 text-xs text-zinc-200"
    >
      <span className={`w-8 h-4 rounded-full p-0.5 transition ${checked ? "bg-amber-500" : "bg-zinc-700"}`}>
        <span className={`block w-3 h-3 rounded-full bg-white transition-transform ${checked ? "translate-x-4" : ""}`} />
      </span>
      {label && <span>{label}</span>}
    </button>
  );
}

export function UiSlider({
  value,
  min = 0,
  max = 100,
  onChange,
}: {
  value: number;
  min?: number;
  max?: number;
  onChange: (v: number) => void;
}) {
  return (
    <input
      type="range"
      min={min}
      max={max}
      value={value}
      onChange={(e) => onChange(Number(e.target.value))}
      className="w-full accent-amber-500"
    />
  );
}

export function UiProgress({ value, max = 100 }: { value: number; max?: number }) {
  const pct = Math.min(100, Math.max(0, (value / Math.max(1, max)) * 100));
  return (
    <div className="w-full h-2 rounded-full bg-white/10 overflow-hidden">
      <div className="h-full bg-amber-500 transition-all" style={{ width: `${pct}%` }} />
    </div>
  );
}

export function UiTable<T>({
  columns,
  rows,
  keyFn,
}: {
  columns: { header: string; render: (row: T) => React.ReactNode }[];
  rows: T[];
  keyFn: (row: T, idx: number) => string;
}) {
  return (
    <div className="overflow-x-auto rounded border border-white/10">
      <table className="w-full text-left text-xs">
        <thead className="bg-white/5 text-zinc-400">
          <tr>
            {columns.map((c) => (
              <th key={c.header} className="px-3 py-2 font-medium">
                {c.header}
              </th>
            ))}
          </tr>
        </thead>
        <tbody className="divide-y divide-white/10">
          {rows.map((r, i) => (
            <tr key={keyFn(r, i)} className="hover:bg-white/5">
              {columns.map((c) => (
                <td key={c.header} className="px-3 py-2 text-zinc-200">
                  {c.render(r)}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function UiVirtualList<T>({
  items,
  itemHeight,
  height,
  renderItem,
}: {
  items: T[];
  itemHeight: number;
  height: number;
  renderItem: (item: T, idx: number) => React.ReactNode;
}) {
  const [scrollTop, setScrollTop] = useState(0);
  const start = Math.max(0, Math.floor(scrollTop / itemHeight) - 2);
  const visibleCount = Math.ceil(height / itemHeight) + 4;
  const end = Math.min(items.length, start + visibleCount);
  const slice = useMemo(() => items.slice(start, end), [items, start, end]);

  return (
    <div
      style={{ height }}
      onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
      className="overflow-y-auto relative"
    >
      <div style={{ height: items.length * itemHeight, position: "relative" }}>
        {slice.map((item, i) => (
          <div
            key={start + i}
            style={{ position: "absolute", top: (start + i) * itemHeight, left: 0, right: 0, height: itemHeight }}
          >
            {renderItem(item, start + i)}
          </div>
        ))}
      </div>
    </div>
  );
}

export function UiCommandPalette({
  commands,
}: {
  commands: { id: string; label: string; action: () => void }[];
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpen((o) => !o);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  if (!open) return null;
  const filtered = commands.filter((c) => c.label.toLowerCase().includes(query.toLowerCase()));

  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center pt-24 bg-black/70 p-4">
      <div className="w-full max-w-md rounded-lg border border-white/15 bg-zinc-900 p-3 space-y-2">
        <input
          autoFocus
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Type a command (Ctrl+K)..."
          className="w-full px-3 py-2 rounded bg-black/40 border border-white/15 text-xs text-zinc-100 outline-none"
        />
        <div className="max-h-60 overflow-y-auto space-y-1">
          {filtered.map((c) => (
            <button
              key={c.id}
              type="button"
              onClick={() => {
                c.action();
                setOpen(false);
              }}
              className="w-full text-left px-3 py-1.5 rounded text-xs text-zinc-200 hover:bg-white/10"
            >
              {c.label}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
