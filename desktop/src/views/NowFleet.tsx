import React, { useState } from "react";

interface FleetJob {
  id: string;
  agent: string;
  title: string;
  status: "running" | "needs_approval" | "done" | "failed";
  costUsd: number;
  tokensSaved: number;
  elapsed: string;
}

const INITIAL_JOBS: FleetJob[] = [
  { id: "run-101", agent: "Harness-1", title: "Fix clippy lints in proxtrace-platform", status: "done", costUsd: 0.007, tokensSaved: 14200, elapsed: "42s" },
  { id: "run-102", agent: "Night-2", title: "Generate regression tests for CDP framing", status: "needs_approval", costUsd: 0.011, tokensSaved: 21500, elapsed: "1m 18s" },
  { id: "run-103", agent: "ComputerUse-1", title: "Verify Explorer UIA ValuePattern", status: "running", costUsd: 0.002, tokensSaved: 8900, elapsed: "12s" },
];

export function NowFleet() {
  const [jobs, setJobs] = useState<FleetJob[]>(INITIAL_JOBS);
  const [filter, setFilter] = useState<string>("all");
  const [sortBy, setSortBy] = useState<"cost" | "saved">("saved");

  const visible = (filter === "all" ? jobs : jobs.filter((j) => j.status === filter))
    .slice()
    .sort((a, b) => (sortBy === "cost" ? a.costUsd - b.costUsd : b.tokensSaved - a.tokensSaved));

  const approve = (id: string) => {
    setJobs((prev) => prev.map((j) => (j.id === id ? { ...j, status: "done" } : j)));
  };

  return (
    <div className="p-6 space-y-5 text-zinc-100">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-semibold">Now — Fleet Overview</h1>
          <p className="text-xs text-zinc-400">Real-time status of all active runs, agents, and Night Engine tasks</p>
        </div>
        <div className="flex gap-1.5 text-xs">
          {["all", "running", "needs_approval", "done", "failed"].map((f) => (
            <button
              key={f}
              type="button"
              onClick={() => setFilter(f)}
              className={`px-2.5 py-1 rounded border ${
                filter === f ? "border-amber-400 bg-amber-500/15 text-amber-200" : "border-white/10 bg-white/5 text-zinc-300"
              }`}
            >
              {f}
            </button>
          ))}
          <button
            type="button"
            onClick={() => setSortBy((s) => (s === "saved" ? "cost" : "saved"))}
            className="px-2.5 py-1 rounded border border-sky-400/40 bg-sky-500/10 text-sky-200"
          >
            Sort: {sortBy}
          </button>
        </div>
      </div>

      <div className="space-y-2">
        {visible.map((j) => (
          <div key={j.id} className="p-3.5 rounded-lg border border-white/10 bg-white/5 flex items-center justify-between gap-4">
            <div className="space-y-0.5">
              <div className="flex items-center gap-2 text-sm font-medium">
                <span className="font-mono text-xs text-amber-300">{j.agent}</span>
                <span>{j.title}</span>
              </div>
              <div className="text-xs text-zinc-400">
                {j.id} • {j.elapsed} • ${j.costUsd.toFixed(3)} • {j.tokensSaved.toLocaleString()} tokens saved
              </div>
            </div>
            <div className="flex items-center gap-2">
              {j.status === "needs_approval" && (
                <button
                  type="button"
                  onClick={() => approve(j.id)}
                  className="px-3 py-1 rounded bg-emerald-600 hover:bg-emerald-500 text-xs font-semibold text-white"
                >
                  Approve
                </button>
              )}
              <span className="text-xs px-2 py-0.5 rounded bg-black/40 border border-white/10">{j.status}</span>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
export default NowFleet;
