import React, { useState } from "react";

interface RunVariant {
  id: string;
  model: string;
  status: "streaming" | "completed" | "steered";
  tokens: number;
  costUsd: number;
  output: string;
}

export function AgentRuns() {
  const [steering, setSteering] = useState("");
  const [fusedOutput, setFusedOutput] = useState<string | null>(null);
  const [variants, setVariants] = useState<RunVariant[]>([
    { id: "v1", model: "FreeLLMAPI-local", status: "completed", tokens: 420, costUsd: 0.0, output: "Patched clippy sort_by_key in computer_use.rs" },
    { id: "v2", model: "Ollama-qwen2.5-coder", status: "streaming", tokens: 610, costUsd: 0.0, output: "Adding TcpListener mock CDP server test..." },
  ]);

  const sendSteer = () => {
    if (!steering.trim()) return;
    setVariants((prev) =>
      prev.map((v) =>
        v.status === "streaming" ? { ...v, status: "steered", output: `${v.output}\n[STEER]: ${steering}` } : v
      )
    );
    setSteering("");
  };

  return (
    <div className="p-6 space-y-5 text-zinc-100">
      <div>
        <h1 className="text-xl font-semibold">Agent Runs — Live Streaming &amp; Multi-Run Compare</h1>
        <p className="text-xs text-zinc-400">Live steering, interrupt-redirect, and up to 5-variant Fusion</p>
      </div>

      <div className="flex gap-2">
        <input
          value={steering}
          onChange={(e) => setSteering(e.target.value)}
          placeholder="Steer active run (e.g. 'use std::net::TcpStream only')..."
          className="flex-1 px-3 py-2 rounded bg-black/40 border border-white/15 text-xs"
        />
        <button
          type="button"
          onClick={sendSteer}
          className="px-4 py-2 rounded bg-amber-500 hover:bg-amber-400 text-black font-semibold text-xs"
        >
          Steer
        </button>
        <button
          type="button"
          onClick={() => setFusedOutput(variants.map((v) => `[${v.model}] ${v.output}`).join("\n---\n"))}
          className="px-4 py-2 rounded bg-emerald-600 hover:bg-emerald-500 text-white font-semibold text-xs"
        >
          Fuse Variants
        </button>
      </div>

      {fusedOutput && (
        <div className="p-4 rounded-lg border border-emerald-500/30 bg-emerald-950/20 space-y-1 text-xs">
          <div className="font-semibold text-emerald-300">Fusion Result</div>
          <pre className="font-mono whitespace-pre-wrap text-zinc-200">{fusedOutput}</pre>
        </div>
      )}

      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        {variants.map((v) => (
          <div key={v.id} className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-2">
            <div className="flex items-center justify-between text-xs">
              <span className="font-mono text-amber-300">{v.model}</span>
              <span className="text-zinc-400">
                {v.tokens} tok • ${v.costUsd.toFixed(3)} • {v.status}
              </span>
            </div>
            <pre className="p-3 rounded bg-black/40 text-xs font-mono whitespace-pre-wrap">{v.output}</pre>
          </div>
        ))}
      </div>
    </div>
  );
}
export default AgentRuns;
