import React from "react";

interface SkillCard {
  name: string;
  runs: number;
  successRate: string;
  tokensSaved: number;
  demoted: boolean;
}

const SKILLS: SkillCard[] = [
  { name: "open-explorer-path", runs: 14, successRate: "100%", tokensSaved: 18200, demoted: false },
  { name: "terminal-run-cargo-test", runs: 9, successRate: "100%", tokensSaved: 12400, demoted: false },
  { name: "cdp-navigate-and-fill", runs: 5, successRate: "80%", tokensSaved: 6100, demoted: false },
];

export function Skills() {
  return (
    <div className="p-6 space-y-5 text-zinc-100">
      <div>
        <h1 className="text-xl font-semibold">Learned Skills — 0-Token Macros</h1>
        <p className="text-xs text-zinc-400">Distilled from verified trajectories; auto-demoted after 2 consecutive failures</p>
      </div>
      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        {SKILLS.map((s) => (
          <div key={s.name} className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-2 text-xs">
            <div className="font-mono text-amber-300 font-semibold">{s.name}</div>
            <div className="text-zinc-400">Executions: {s.runs} • Success: {s.successRate}</div>
            <div className="text-emerald-300 font-medium">{s.tokensSaved.toLocaleString()} tokens saved</div>
          </div>
        ))}
      </div>
    </div>
  );
}
export default Skills;
