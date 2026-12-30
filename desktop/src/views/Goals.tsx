import React, { useState } from "react";

interface GoalItem {
  id: string;
  title: string;
  finishLine: string;
  status: "active" | "awaiting_review" | "completed";
  progress: number;
  nightEngine: boolean;
}

export function Goals() {
  const [goals, setGoals] = useState<GoalItem[]>([
    {
      id: "g1",
      title: "Harden Computer-Use OS",
      finishLine: "cargo test -p proxtrace-platform -p proxtrace-server green on Linux & Windows MSVC",
      status: "completed",
      progress: 100,
      nightEngine: true,
    },
    {
      id: "g2",
      title: "Wire TokenBrain Live Metrics",
      finishLine: "Live budget, cache hit-rate, and compression ratio streamed to UI",
      status: "awaiting_review",
      progress: 90,
      nightEngine: true,
    },
  ]);

  const approveGoal = (id: string) => {
    setGoals((prev) => prev.map((g) => (g.id === id ? { ...g, status: "completed", progress: 100 } : g)));
  };

  return (
    <div className="p-6 space-y-5 text-zinc-100">
      <div>
        <h1 className="text-xl font-semibold">Goals — Autonomous Finish Lines</h1>
        <p className="text-xs text-zinc-400">JARVIS verifies progress every turn; human review always required before merge</p>
      </div>
      <div className="space-y-3">
        {goals.map((g) => (
          <div key={g.id} className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-2">
            <div className="flex items-center justify-between">
              <span className="font-medium text-sm">{g.title}</span>
              <span className="text-xs px-2 py-0.5 rounded bg-black/40 border border-white/10">{g.status}</span>
            </div>
            <div className="text-xs text-zinc-400">Finish line: {g.finishLine}</div>
            <div className="w-full h-1.5 rounded-full bg-white/10 overflow-hidden">
              <div className="h-full bg-amber-500" style={{ width: `${g.progress}%` }} />
            </div>
            {g.status === "awaiting_review" && (
              <button
                type="button"
                onClick={() => approveGoal(g.id)}
                className="px-3 py-1 rounded bg-emerald-600 hover:bg-emerald-500 text-xs font-semibold text-white"
              >
                Approve &amp; Complete
              </button>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
export default Goals;
