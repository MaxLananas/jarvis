import React from "react";

export function UiButton({
  children,
  variant = "primary",
  onClick,
  disabled,
}: {
  children: React.ReactNode;
  variant?: "primary" | "secondary" | "danger";
  onClick?: () => void;
  disabled?: boolean;
}) {
  const cls =
    variant === "danger"
      ? "bg-rose-600 hover:bg-rose-500 text-white"
      : variant === "secondary"
      ? "border border-white/15 bg-white/5 hover:bg-white/10 text-zinc-200"
      : "bg-amber-500 hover:bg-amber-400 text-black font-semibold";
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className={`px-3 py-1.5 rounded text-xs transition disabled:opacity-40 ${cls}`}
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
  tone?: "neutral" | "ok" | "warn" | "danger";
}) {
  const cls =
    tone === "ok"
      ? "bg-emerald-500/20 text-emerald-300 border-emerald-500/30"
      : tone === "warn"
      ? "bg-amber-500/20 text-amber-200 border-amber-500/30"
      : tone === "danger"
      ? "bg-rose-500/20 text-rose-200 border-rose-500/30"
      : "bg-black/40 text-zinc-300 border-white/10";
  return <span className={`px-2 py-0.5 rounded border text-[11px] ${cls}`}>{children}</span>;
}
