import React, { useState } from "react";

interface PairedAgent {
  id: string;
  name: string;
  lastSeen: string;
  active: boolean;
}

export function Px1Pairing() {
  const [qrToken, setQrToken] = useState("PX1-8492-A7F1");
  const [agents, setAgents] = useState<PairedAgent[]>([
    { id: "ag-1", name: "Phone-Remote", lastSeen: "2m ago", active: true },
  ]);

  const rotateQr = () => {
    const code = Math.floor(1000 + Math.random() * 9000);
    setQrToken(`PX1-${code}-${Date.now().toString(16).slice(-4).toUpperCase()}`);
  };

  const revoke = (id: string) => {
    setAgents((prev) => prev.filter((a) => a.id !== id));
  };

  return (
    <div className="p-6 space-y-6 text-zinc-100">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-semibold">px1 Private Relay &amp; Pairing</h1>
          <p className="text-xs text-zinc-400">Ed25519 signed sessions, ephemeral QR pairing, one-click revocation</p>
        </div>
        <button
          type="button"
          onClick={rotateQr}
          className="px-3 py-1.5 rounded bg-sky-600 hover:bg-sky-500 text-xs font-semibold text-white"
        >
          Rotate Ephemeral QR
        </button>
      </div>

      <div className="p-4 rounded-lg border border-white/10 bg-white/5 flex items-center justify-between">
        <div>
          <div className="text-xs text-zinc-400">Ephemeral Pairing Token</div>
          <div className="text-lg font-mono text-amber-300">{qrToken}</div>
        </div>
        <span className="text-xs px-2.5 py-1 rounded bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
          Tunnel Active
        </span>
      </div>

      <div className="space-y-2">
        <h2 className="text-sm font-medium">Paired Agents ({agents.length})</h2>
        {agents.map((a) => (
          <div key={a.id} className="p-3 rounded border border-white/10 bg-white/5 flex items-center justify-between text-xs">
            <div>
              <span className="font-medium">{a.name}</span>{" "}
              <span className="text-zinc-400">({a.lastSeen})</span>
            </div>
            <button
              type="button"
              onClick={() => revoke(a.id)}
              className="px-2.5 py-1 rounded bg-rose-600 hover:bg-rose-500 text-white font-semibold"
            >
              Revoke
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
export default Px1Pairing;
