import React, { useState } from "react";

interface ProviderCard {
  id: string;
  name: string;
  subtitle: string;
  endpoint: string;
  badge: string;
}

const PROVIDERS: ProviderCard[] = [
  {
    id: "freellm",
    name: "FreeLLMAPI (Local)",
    subtitle: "Router on localhost:3001 — $0.00/task",
    endpoint: "http://127.0.0.1:3001/v1/models",
    badge: "0-Cost Local",
  },
  {
    id: "ollama",
    name: "Ollama",
    subtitle: "Local models on localhost:11434",
    endpoint: "http://127.0.0.1:11434/api/tags",
    badge: "Offline",
  },
  {
    id: "openai",
    name: "OpenAI / Compatible",
    subtitle: "GPT-4o / o3-mini / custom endpoint",
    endpoint: "https://api.openai.com/v1/models",
    badge: "Cloud",
  },
];

export function OnboardingWizard({
  onComplete,
  onEnableDemo,
}: {
  onComplete: (providerId: string) => void;
  onEnableDemo: () => void;
}) {
  const [selected, setSelected] = useState<string>("freellm");
  const [apiKey, setApiKey] = useState("");
  const [testResult, setTestResult] = useState<{ ok: boolean; msg: string } | null>(null);
  const [testing, setTesting] = useState(false);

  const runTest = async () => {
    setTesting(true);
    const t0 = performance.now();
    const provider = PROVIDERS.find((p) => p.id === selected);
    try {
      const res = await fetch(provider?.endpoint ?? "", {
        headers: apiKey ? { Authorization: `Bearer ${apiKey}` } : undefined,
      });
      const ms = Math.round(performance.now() - t0);
      if (res.ok) {
        setTestResult({ ok: true, msg: `Ça marche (${ms} ms)` });
      } else {
        setTestResult({ ok: false, msg: `HTTP ${res.status} (${ms} ms)` });
      }
    } catch {
      const ms = Math.round(performance.now() - t0);
      setTestResult({ ok: false, msg: `Endpoint unreachable (${ms} ms) — try Demo Mode` });
    } finally {
      setTesting(false);
    }
  };

  return (
    <div className="max-w-2xl mx-auto p-6 space-y-6 text-zinc-100">
      <div>
        <h1 className="text-2xl font-semibold">Welcome to JARVIS</h1>
        <p className="text-sm text-zinc-400">
          Choose a provider, test the connection, or launch Demo Mode without any key.
        </p>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
        {PROVIDERS.map((p) => (
          <button
            key={p.id}
            type="button"
            onClick={() => setSelected(p.id)}
            className={`p-4 rounded-lg border text-left space-y-1 ${
              selected === p.id
                ? "border-amber-400 bg-amber-500/10"
                : "border-white/10 bg-white/5 hover:bg-white/10"
            }`}
          >
            <div className="text-[11px] text-amber-300 font-mono">{p.badge}</div>
            <div className="font-medium text-sm">{p.name}</div>
            <div className="text-xs text-zinc-400">{p.subtitle}</div>
          </button>
        ))}
      </div>

      <div className="space-y-2">
        <label className="text-xs text-zinc-400 block">API Key (optional for local routers)</label>
        <div className="flex gap-2">
          <input
            type="password"
            value={apiKey}
            onChange={(e) => setApiKey(e.target.value)}
            placeholder="sk-..."
            className="flex-1 px-3 py-2 rounded bg-black/40 border border-white/15 text-sm"
          />
          <button
            type="button"
            onClick={runTest}
            disabled={testing}
            className="px-4 py-2 rounded bg-sky-600 hover:bg-sky-500 text-sm font-medium"
          >
            {testing ? "Testing..." : "Test"}
          </button>
        </div>
        {testResult && (
          <div className={`text-xs ${testResult.ok ? "text-emerald-300" : "text-amber-300"}`}>
            {testResult.msg}
          </div>
        )}
      </div>

      <div className="flex items-center justify-between pt-2">
        <button
          type="button"
          onClick={onEnableDemo}
          className="px-4 py-2 rounded border border-white/15 bg-white/5 hover:bg-white/10 text-sm"
        >
          Launch Demo Mode (no key)
        </button>
        <button
          type="button"
          onClick={() => onComplete(selected)}
          className="px-5 py-2 rounded bg-amber-500 hover:bg-amber-400 text-black font-semibold text-sm"
        >
          Continue
        </button>
      </div>
    </div>
  );
}
export default OnboardingWizard;
