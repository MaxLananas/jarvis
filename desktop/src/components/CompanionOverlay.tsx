import React, { useEffect, useState } from "react";

export interface CompanionTarget {
  x: number;
  y: number;
  width: number;
  height: number;
  label: string;
}

export function CompanionOverlay({
  active,
  target,
  onStop,
}: {
  active: boolean;
  target: CompanionTarget | null;
  onStop: () => void;
}) {
  const [escCount, setEscCount] = useState(0);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setEscCount((c) => {
          if (c + 1 >= 2) {
            onStop();
            return 0;
          }
          return c + 1;
        });
      } else {
        setEscCount(0);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onStop]);

  if (!active || !target) return null;

  return (
    <div className="fixed inset-0 pointer-events-none z-50">
      <div
        className="absolute border-2 border-amber-400 rounded shadow-[0_0_24px_rgba(251,191,36,0.45)] transition-all duration-200"
        style={{
          left: target.x,
          top: target.y,
          width: target.width,
          height: target.height,
        }}
      >
        <span className=" -top-6 left-0 absolute px-2 py-0.5 rounded bg-amber-500 text-black text-[11px] font-semibold">
          {target.label}
        </span>
      </div>
      <div className="fixed bottom-4 right-4 pointer-events-auto flex items-center gap-2 px-3 py-1.5 rounded-full bg-black/80 border border-white/15 text-xs text-zinc-200">
        <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse" />
        <span>JARVIS Companion</span>
        <button
          type="button"
          onClick={onStop}
          className="px-2 py-0.5 rounded bg-rose-600 text-white font-semibold"
        >
          STOP (Esc x2{escCount === 1 ? " • 1 more" : ""})
        </button>
      </div>
    </div>
  );
}
export default CompanionOverlay;
