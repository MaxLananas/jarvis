import React, { useState } from "react";

interface UiaNodeView {
  runtime_id: number[];
  role: string;
  name: string;
  state: string;
  value?: string;
  bounds: [number, number, number, number];
  children?: UiaNodeView[];
}

interface JournalEntryView {
  seq: number;
  timestamp_ms: number;
  action: string;
  justification: string;
  destructive: boolean;
  status: string;
}

interface PendingConfirmationView {
  id: number;
  summary: string;
  justification: string;
}

const INITIAL_UIA: UiaNodeView = {
  runtime_id: [1],
  role: "Window",
  name: "Chromium - JARVIS Portal",
  state: "Focused",
  bounds: [0, 0, 1280, 900],
  children: [
    {
      runtime_id: [1, 1],
      role: "Edit",
      name: "Address and search bar",
      state: "Focusable",
      value: "https://localhost:3000",
      bounds: [120, 42, 920, 74],
    },
    {
      runtime_id: [1, 2],
      role: "Button",
      name: "Submit Form",
      state: "Enabled",
      bounds: [500, 400, 620, 440],
    },
  ],
};

export function ComputerUse() {
  const [demoMode, setDemoMode] = useState(false);
  const [stopped, setStopped] = useState(false);
  const [recording, setRecording] = useState(false);
  const [selectedNode, setSelectedNode] = useState<UiaNodeView | null>(INITIAL_UIA.children?.[1] ?? null);
  const [journal, setJournal] = useState<JournalEntryView[]>([
    {
      seq: 1,
      timestamp_ms: Date.now() - 4000,
      action: "Perception(Full)",
      justification: "Initial multi-layer screen + UIA + OCR snapshot",
      destructive: false,
      status: "Executed",
    },
  ]);
  const [confirmations, setConfirmations] = useState<PendingConfirmationView[]>([
    {
      id: 1,
      summary: "Destructive action: Key(Delete) — Clear temporary build cache",
      justification: "User requested cleanup",
    },
  ]);

  const handleStop = () => {
    setStopped(true);
    setJournal((prev) => [
      ...prev,
      {
        seq: prev.length + 1,
        timestamp_ms: Date.now(),
        action: "STOP",
        justification: "Emergency human STOP triggered",
        destructive: false,
        status: "CancelledStop",
      },
    ]);
  };

  const handleConfirm = (id: number, approved: boolean) => {
    const item = confirmations.find((c) => c.id === id);
    setConfirmations((prev) => prev.filter((c) => c.id !== id));
    if (item) {
      setJournal((prev) => [
        ...prev,
        {
          seq: prev.length + 1,
          timestamp_ms: Date.now(),
          action: approved ? "ConfirmedAction" : "RejectedAction",
          justification: item.justification,
          destructive: true,
          status: approved ? (demoMode ? "DemoSkipped" : "Executed") : "CancelledStop",
        },
      ]);
    }
  };

  const renderUiaTree = (node: UiaNodeView, depth = 0) => (
    <div key={node.runtime_id.join("-")} style={{ marginLeft: depth * 14 }} className="py-1">
      <button
        type="button"
        onClick={() => setSelectedNode(node)}
        className={`text-left text-xs px-2 py-1 rounded w-full border ${
          selectedNode?.runtime_id.join("-") === node.runtime_id.join("-")
            ? "border-amber-400 bg-amber-500/10 text-amber-200"
            : "border-white/10 bg-white/5 text-zinc-200 hover:bg-white/10"
        }`}
      >
        <span className="font-mono text-amber-300">[{node.role}]</span> {node.name}{" "}
        <span className="text-zinc-400">({node.state})</span>
      </button>
      {node.children?.map((c) => renderUiaTree(c, depth + 1))}
    </div>
  );

  return (
    <div className="p-6 space-y-6 text-zinc-100">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold">Computer Use — Perception &amp; Control</h1>
          <p className="text-xs text-zinc-400">
            Multi-layer UIA + OCR perception, journal-before-act, human safety queue &amp; trajectory replay
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setDemoMode((d) => !d)}
            className={`px-3 py-1.5 rounded text-xs font-medium border ${
              demoMode
                ? "border-sky-400 bg-sky-500/20 text-sky-200"
                : "border-white/15 bg-white/5 text-zinc-300"
            }`}
          >
            Demo Mode: {demoMode ? "ON" : "OFF"}
          </button>
          <button
            type="button"
            onClick={() => setRecording((r) => !r)}
            className={`px-3 py-1.5 rounded text-xs font-medium border ${
              recording
                ? "border-emerald-400 bg-emerald-500/20 text-emerald-200"
                : "border-white/15 bg-white/5 text-zinc-300"
            }`}
          >
            {recording ? "Recording Trajectory..." : "Record Trajectory"}
          </button>
          <button
            type="button"
            onClick={handleStop}
            className="px-3 py-1.5 rounded text-xs font-semibold bg-rose-600 hover:bg-rose-500 text-white"
          >
            STOP
          </button>
        </div>
      </div>

      {stopped && (
        <div className="p-3 rounded border border-rose-500/40 bg-rose-500/10 text-xs text-rose-200 flex justify-between items-center">
          <span>Emergency STOP active — all queued actions halted.</span>
          <button
            type="button"
            onClick={() => setStopped(false)}
            className="underline text-rose-100"
          >
            Resume
          </button>
        </div>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        {/* Screen Preview + Forbidden Zone */}
        <div className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-2">
          <h2 className="text-sm font-medium">Screen Preview (1920x1080)</h2>
          <div className="relative h-48 rounded border border-white/10 bg-zinc-950 overflow-hidden flex items-center justify-center text-xs text-zinc-500">
            <span>Live Desktop / Mock Backend Frame</span>
            {selectedNode && (
              <div
                className="absolute border-2 border-amber-400 bg-amber-400/10 pointer-events-none"
                style={{
                  left: `${(selectedNode.bounds[0] / 1920) * 100}%`,
                  top: `${(selectedNode.bounds[1] / 1080) * 100}%`,
                  width: `${((selectedNode.bounds[2] - selectedNode.bounds[0]) / 1920) * 100}%`,
                  height: `${((selectedNode.bounds[3] - selectedNode.bounds[1]) / 1080) * 100}%`,
                }}
              />
            )}
          </div>
          <div className="grid grid-cols-3 gap-2 pt-2 text-xs">
            <div className="p-2 rounded bg-black/30">
              <div className="text-zinc-400">UIA Accuracy</div>
              <div className="font-semibold text-emerald-300">100%</div>
            </div>
            <div className="p-2 rounded bg-black/30">
              <div className="text-zinc-400">Pixel Accuracy</div>
              <div className="font-semibold text-amber-300">75%</div>
            </div>
            <div className="p-2 rounded bg-black/30">
              <div className="text-zinc-400">Avg Latency</div>
              <div className="font-semibold text-sky-300">1.2 ms</div>
            </div>
          </div>
        </div>

        {/* UIA Semantic Tree */}
        <div className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-2">
          <h2 className="text-sm font-medium">Windows UIA Semantic Tree</h2>
          <div className="max-h-60 overflow-y-auto pr-1">{renderUiaTree(INITIAL_UIA)}</div>
        </div>

        {/* Human Confirmation Queue + Action Timeline */}
        <div className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-3">
          <h2 className="text-sm font-medium">Human Confirmation Queue ({confirmations.length})</h2>
          {confirmations.map((c) => (
            <div key={c.id} className="p-2.5 rounded border border-amber-500/30 bg-amber-500/10 text-xs space-y-2">
              <div className="font-medium text-amber-200">{c.summary}</div>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => handleConfirm(c.id, true)}
                  className="px-2 py-1 rounded bg-emerald-600 text-white"
                >
                  Approve
                </button>
                <button
                  type="button"
                  onClick={() => handleConfirm(c.id, false)}
                  className="px-2 py-1 rounded bg-zinc-700 text-zinc-200"
                >
                  Reject
                </button>
              </div>
            </div>
          ))}

          <h2 className="text-sm font-medium pt-2">Journal-Before-Act Timeline</h2>
          <div className="max-h-40 overflow-y-auto space-y-1.5">
            {journal.map((j) => (
              <div key={j.seq} className="p-2 rounded bg-black/30 text-xs flex justify-between gap-2">
                <div>
                  <span className="font-mono text-zinc-400">#{j.seq}</span>{" "}
                  <span className="font-medium">{j.action}</span>
                  <div className="text-zinc-400">{j.justification}</div>
                </div>
                <span className="text-emerald-300 shrink-0">{j.status}</span>
              </div>
            ))}
          </div>
        </div>
      </div>

      {/* Token Brain Panel (Mock-labeled until live backend connected) */}
      <div className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-3">
        <div className="flex items-center justify-between">
          <h2 className="text-sm font-medium">Token Brain — Bandit Router, Cache &amp; Skills</h2>
          <span className="text-[11px] px-2 py-0.5 rounded bg-amber-500/20 text-amber-200 border border-amber-500/30">
            Mock Metrics (connect backend for live)
          </span>
        </div>
        <div className="grid grid-cols-2 md:grid-cols-4 gap-3 text-xs">
          <div className="p-3 rounded bg-black/30">
            <div className="text-zinc-400">Task Budget (Fail-Closed)</div>
            <div className="text-base font-semibold text-emerald-300">45 / 100 tok</div>
          </div>
          <div className="p-3 rounded bg-black/30">
            <div className="text-zinc-400">Semantic Cache Hit-Rate</div>
            <div className="text-base font-semibold text-sky-300">68% (1,420 saved)</div>
          </div>
          <div className="p-3 rounded bg-black/30">
            <div className="text-zinc-400">Context Compression</div>
            <div className="text-base font-semibold text-amber-300">12.4x (10k nodes)</div>
          </div>
          <div className="p-3 rounded bg-black/30">
            <div className="text-zinc-400">Learned Skills (0-tok)</div>
            <div className="text-base font-semibold text-purple-300">2 active (0 demoted)</div>
          </div>
        </div>
      </div>
    </div>
  );
}
export default ComputerUse;
