import React from "react";

export function Forge() {
  const prs = [
    { num: 6, title: "docs(research): carte au tresor & spikes", ci: "green", status: "merged" },
    { num: 3, title: "feat(harness): runtime d'agent autonome", ci: "green", status: "merged" },
    { num: 7, title: "feat(security/fleet): hardened px1 & SBOM", ci: "green", status: "merged" },
    { num: 4, title: "feat(computer-use): universal perception & UIA", ci: "green", status: "merged" },
  ];

  return (
    <div className="p-6 space-y-5 text-zinc-100">
      <div>
        <h1 className="text-xl font-semibold">Forge — Issue → PR → CI → Merge</h1>
        <p className="text-xs text-zinc-400">Full GitHub workflow inside JARVIS</p>
      </div>
      <div className="space-y-2">
        {prs.map((p) => (
          <div key={p.num} className="p-3.5 rounded border border-white/10 bg-white/5 flex items-center justify-between text-xs">
            <div>
              <span className="font-mono text-amber-300">#{p.num}</span>{" "}
              <span className="font-medium">{p.title}</span>
            </div>
            <div className="flex items-center gap-2">
              <span className="px-2 py-0.5 rounded bg-emerald-500/20 text-emerald-300">{p.ci}</span>
              <span className="px-2 py-0.5 rounded bg-black/40 border border-white/10">{p.status}</span>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
export default Forge;
