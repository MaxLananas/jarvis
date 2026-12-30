import React, { useEffect, useState } from "react";
import { fetchComputerUseEvals, LiveEvalMetrics, triggerEmergencyStop } from "../lib/computerUseApi";
import { UiBadge, UiButton, UiProgress, UiTabs } from "./ui/DesignSystem";

interface Mark {
  id: number;
  role: string;
  name: string;
  x: number;
  y: number;
  w: number;
  h: number;
  source: "uia" | "ocr";
}

const MARKS: Mark[] = [
  { id: 1, role: "Edit", name: "Address and search bar", x: 120, y: 42, w: 800, h: 32, source: "uia" },
  { id: 2, role: "Button", name: "Submit Form", x: 500, y: 400, w: 120, h: 40, source: "uia" },
  { id: 3, role: "Edit", name: "Terminal Input", x: 150, y: 500, w: 650, h: 40, source: "uia" },
];

export function UnifiedMissionControl() {
  const [tab, setTab] = useState("marks");
  const [hoveredMark, setHoveredMark] = useState<Mark | null>(MARKS[1]);
  const [demoMode, setDemoMode] = useState(false);
  const [stopped, setStopped] = useState(false);
  const [scrubber, setScrubber] = useState(1);
  const [backendLive, setBackendLive] = useState(false);
  const [evals, setEvals] = useState<LiveEvalMetrics | null>(null);

  useEffect(() => {
    let mounted = true;
    fetchComputerUseEvals().then((res) => {
      if (mounted) {
        setBackendLive(res.live);
        setEvals(res.data);
      }
    });
    return () => {
      mounted = false;
    };
  }, []);

  return (
    <div className="p-6 space-y-5 text-zinc-100">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold">JARVIS Mission Control</h1>
          <p className="text-xs text-zinc-400">
            Set-of-Marks grounding, TokenBrain bandit &amp; cache, trajectory scrubber, and fail-closed STOP
          </p>
        </div>
        <div className="flex items-center gap-2">
          <UiBadge tone={demoMode ? "warn" : backendLive ? "ok" : "neutral"}>
            {demoMode ? "DEMO MODE" : backendLive ? "LIVE BACKEND" : "OFFLINE FALLBACK"}
          </UiBadge>
          <UiButton variant="secondary" onClick={() => setDemoMode((d) => !d)}>
            Toggle Demo
          </UiButton>
          <UiButton
            variant="danger"
            onClick={() => {
              setStopped(true);
              void triggerEmergencyStop();
            }}
          >
            STOP (Esc x2)
          </UiButton>
        </div>
      </div>

      {stopped && (
        <div className="p-3 rounded border border-rose-500/40 bg-rose-500/10 text-xs text-rose-200 flex justify-between items-center">
          <span>Emergency STOP active — all queued actions halted.</span>
          <UiButton size="sm" variant="secondary" onClick={() => setStopped(false)}>
            Resume
          </UiButton>
        </div>
      )}

      <UiTabs
        active={tab}
        onChange={setTab}
        tabs={[
          { id: "marks", label: "Set-of-Marks" },
          { id: "brain", label: "TokenBrain" },
          { id: "replay", label: "Trajectory Scrubber" },
        ]}
      />

      {tab === "marks" && (
        <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
          <div className="lg:col-span-2 relative h-72 rounded-lg border border-white/10 bg-zinc-950 overflow-hidden">
            {MARKS.map((m) => (
              <button
                key={m.id}
                type="button"
                onMouseEnter={() => setHoveredMark(m)}
                onClick={() => setHoveredMark(m)}
                style={{
                  left: `${(m.x / 1920) * 100}%`,
                  top: `${(m.y / 1080) * 100}%`,
                  width: `${(m.w / 1920) * 100}%`,
                  height: `${(m.h / 1080) * 100}%`,
                }}
                className={`absolute border-2 text-[10px] font-mono flex items-start justify-start p-0.5 transition ${
                  hoveredMark?.id === m.id
                    ? "border-amber-400 bg-amber-400/20 text-amber-200"
                    : "border-sky-400/60 bg-sky-400/10 text-sky-200"
                }`}
              >
                [{m.id}]
              </button>
            ))}
          </div>
          <div className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-2 text-xs">
            <div className="font-semibold text-sm">Inspected Mark</div>
            {hoveredMark ? (
              <>
                <div>ID: #{hoveredMark.id} ({hoveredMark.source.toUpperCase()})</div>
                <div>Role: {hoveredMark.role}</div>
                <div>Name: {hoveredMark.name}</div>
                <div>Bounds: [{hoveredMark.x}, {hoveredMark.y}, {hoveredMark.w}, {hoveredMark.h}]</div>
              </>
            ) : (
              <div className="text-zinc-400">Hover a mark on the canvas</div>
            )}
          </div>
        </div>
      )}

      {tab === "brain" && (
        <div className="grid grid-cols-1 md:grid-cols-3 gap-4 text-xs">
          <div className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-2">
            <div className="text-zinc-400">Task Budget (Fail-Closed)</div>
            <div className="text-lg font-semibold text-emerald-300">45 / 100 tok</div>
            <UiProgress value={45} max={100} />
          </div>
          <div className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-2">
            <div className="text-zinc-400">Semantic Cache Hit-Rate</div>
            <div className="text-lg font-semibold text-sky-300">68% (1,420 saved)</div>
            <UiProgress value={68} max={100} />
          </div>
          <div className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-2">
            <div className="text-zinc-400">UIA vs Pixel Grounding ({evals?.tasks_total ?? 4} tasks)</div>
            <div className="text-lg font-semibold text-amber-300">
              {Math.round((evals?.uia_accuracy ?? 1) * 100)}% UIA / {Math.round((evals?.pixel_accuracy ?? 0.75) * 100)}% Pixel ({evals?.avg_latency_ms ?? 1.2} ms)
            </div>
            <UiProgress value={Math.round((evals?.uia_accuracy ?? 1) * 100)} max={100} />
          </div>
        </div>
      )}

      {tab === "replay" && (
        <div className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-3 text-xs">
          <div className="flex justify-between">
            <span>Step {scrubber} / 5</span>
            <span className="font-mono text-amber-300">UiaElement([1, 2]) -&gt; Click(560, 420)</span>
          </div>
          <input
            type="range"
            min={1}
            max={5}
            value={scrubber}
            onChange={(e) => setScrubber(Number(e.target.value))}
            className="w-full accent-amber-500"
          />
        </div>
      )}
    </div>
  );
}
export default UnifiedMissionControl;
