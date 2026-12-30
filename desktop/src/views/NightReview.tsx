import React, { useState } from "react";

interface DiffStep {
  file: string;
  summary: string;
  before: string;
  after: string;
}

const STEPS: DiffStep[] = [
  {
    file: "crates/platform/src/cdp_client.rs",
    summary: "Enforce 16MB frame cap & typed disconnect error",
    before: "let mut payload = vec![0u8; payload_len];",
    after: "if payload_len > 16 * 1024 * 1024 { return Err(CdpError::Protocol(\"frame exceeds 16MB cap\".into())); }",
  },
  {
    file: "crates/platform/src/token_brain.rs",
    summary: "Collision-resistant SemanticCache key equality check",
    before: "if let Some((val, saved)) = self.entries.get(&key)",
    after: "if let Some((stored_raw, val, saved)) = self.entries.get(&key.0) { if stored_raw == &key.1 { ... } }",
  },
];

export function NightReview() {
  const [stepIdx, setStepIdx] = useState(0);
  const [approved, setApproved] = useState(false);
  const step = STEPS[stepIdx];

  return (
    <div className="p-6 space-y-5 text-zinc-100">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-semibold">Night Engine — Guided Walkthrough</h1>
          <p className="text-xs text-zinc-400">Step-by-step human review before any merge</p>
        </div>
        <span className="text-xs text-zinc-400">
          Step {stepIdx + 1} / {STEPS.length}
        </span>
      </div>

      <div className="p-4 rounded-lg border border-white/10 bg-white/5 space-y-3">
        <div className="text-sm font-mono text-amber-300">{step.file}</div>
        <div className="text-xs text-zinc-300">{step.summary}</div>
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-xs font-mono">
          <pre className="p-3 rounded bg-rose-950/30 border border-rose-500/20 overflow-x-auto">{step.before}</pre>
          <pre className="p-3 rounded bg-emerald-950/30 border border-emerald-500/20 overflow-x-auto">{step.after}</pre>
        </div>
      </div>

      <div className="flex items-center justify-between">
        <div className="flex gap-2">
          <button
            type="button"
            disabled={stepIdx === 0}
            onClick={() => setStepIdx((i) => Math.max(0, i - 1))}
            className="px-3 py-1.5 rounded border border-white/15 bg-white/5 text-xs disabled:opacity-40"
          >
            Previous
          </button>
          <button
            type="button"
            disabled={stepIdx === STEPS.length - 1}
            onClick={() => setStepIdx((i) => Math.min(STEPS.length - 1, i + 1))}
            className="px-3 py-1.5 rounded border border-white/15 bg-white/5 text-xs disabled:opacity-40"
          >
            Next
          </button>
        </div>
        <button
          type="button"
          onClick={() => setApproved(true)}
          className="px-4 py-1.5 rounded bg-emerald-600 hover:bg-emerald-500 text-xs font-semibold text-white"
        >
          {approved ? "Approved for Merge" : "Approve & Merge"}
        </button>
      </div>
    </div>
  );
}
export default NightReview;
