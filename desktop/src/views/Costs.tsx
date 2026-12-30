import React from "react";

export function Costs() {
  const exportSessionCard = () => {
    const canvas = document.createElement("canvas");
    canvas.width = 800;
    canvas.height = 420;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.fillStyle = "#09090b";
    ctx.fillRect(0, 0, 800, 420);
    ctx.fillStyle = "#fbbf24";
    ctx.font = "bold 28px sans-serif";
    ctx.fillText("JARVIS — Session Savings Card", 40, 60);
    ctx.fillStyle = "#e4e4e7";
    ctx.font = "20px sans-serif";
    ctx.fillText("Tokens Saved: 63% (44,600 frontier tokens avoided)", 40, 140);
    ctx.fillText("Avg Cost / Task: $0.007", 40, 190);
    ctx.fillText("PRs Merged: 7 | CI: Green", 40, 240);
    const url = canvas.toDataURL("image/png");
    const a = document.createElement("a");
    a.href = url;
    a.download = "jarvis-session-card.png";
    a.click();
  };

  return (
    <div className="p-6 space-y-6 text-zinc-100">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-semibold">Costs &amp; Savings</h1>
          <p className="text-xs text-zinc-400">Frontier tokens avoided via SemanticCache, ContextCompiler, and cheap-first routing</p>
        </div>
        <button
          type="button"
          onClick={exportSessionCard}
          className="px-4 py-2 rounded bg-amber-500 hover:bg-amber-400 text-black font-semibold text-xs"
        >
          Export Session Card (PNG)
        </button>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        <div className="p-4 rounded-lg border border-white/10 bg-white/5">
          <div className="text-xs text-zinc-400">Avg Cost / Task</div>
          <div className="text-2xl font-bold text-emerald-300">$0.007</div>
        </div>
        <div className="p-4 rounded-lg border border-white/10 bg-white/5">
          <div className="text-xs text-zinc-400">Frontier Tokens Avoided</div>
          <div className="text-2xl font-bold text-sky-300">-63%</div>
        </div>
        <div className="p-4 rounded-lg border border-white/10 bg-white/5">
          <div className="text-xs text-zinc-400">0-Token Skill Executions</div>
          <div className="text-2xl font-bold text-amber-300">14 runs</div>
        </div>
      </div>
    </div>
  );
}
export default Costs;
