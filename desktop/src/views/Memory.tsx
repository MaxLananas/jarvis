import React, { useState } from "react";

interface MemoryRule {
  id: string;
  project: string;
  rule: string;
  provenance: string;
  confidence: number;
  pinned: boolean;
}

export function Memory() {
  const [query, setQuery] = useState("");
  const [rules, setRules] = useState<MemoryRule[]>([
    { id: "m1", project: "jarvis", rule: "Never call clipboard::read_text on Windows (D-119)", provenance: "PROCESS-TESTS.md", confidence: 0.99, pinned: true },
    { id: "m2", project: "jarvis", rule: "Always run clippy --no-deps -p proxtrace-platform -p proxtrace-server", provenance: "ci.yml", confidence: 0.98, pinned: true },
    { id: "m3", project: "jarvis", rule: "Use UIA-first grounding with pixel fallback", provenance: "computer_use.rs", confidence: 0.95, pinned: false },
  ]);

  const filtered = rules.filter(
    (r) => r.rule.toLowerCase().includes(query.toLowerCase()) || r.project.toLowerCase().includes(query.toLowerCase())
  );

  const togglePin = (id: string) => {
    setRules((prev) => prev.map((r) => (r.id === id ? { ...r, pinned: !r.pinned } : r)));
  };

  return (
    <div className="p-6 space-y-5 text-zinc-100">
      <div>
        <h1 className="text-xl font-semibold">Memory — Rules, Provenance &amp; Confidence</h1>
        <p className="text-xs text-zinc-400">Instant search across project rules and verified decisions</p>
      </div>
      <input
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="Search memory..."
        className="w-full px-3 py-2 rounded bg-black/40 border border-white/15 text-xs"
      />
      <div className="space-y-2">
        {filtered.map((r) => (
          <div key={r.id} className="p-3 rounded border border-white/10 bg-white/5 flex items-center justify-between gap-3 text-xs">
            <div>
              <div className="font-medium">{r.rule}</div>
              <div className="text-zinc-400">
                Project: {r.project} • Source: {r.provenance} • Confidence: {Math.round(r.confidence * 100)}%
              </div>
            </div>
            <button
              type="button"
              onClick={() => togglePin(r.id)}
              className={`px-2.5 py-1 rounded border ${r.pinned ? "border-amber-400 text-amber-300" : "border-white/15 text-zinc-400"}`}
            >
              {r.pinned ? "Pinned" : "Pin"}
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
export default Memory;
