import React, { useState } from "react";
import { UiBadge, UiButton, UiSwitch } from "../components/ui/DesignSystem";

export function HexSettings() {
  const [section, setSection] = useState<"providers" | "shortcuts" | "labs">("providers");
  const [labsOcr, setLabsOcr] = useState(false);
  const [labsCdp, setLabsCdp] = useState(true);

  return (
    <div className="p-6 grid grid-cols-1 md:grid-cols-4 gap-6 text-zinc-100">
      <div className="space-y-1 text-xs">
        <div className="text-zinc-400 font-semibold uppercase tracking-wider mb-2">Settings</div>
        {(["providers", "shortcuts", "labs"] as const).map((s) => (
          <button
            key={s}
            type="button"
            onClick={() => setSection(s)}
            className={`w-full text-left px-3 py-2 rounded capitalize ${
              section === s ? "bg-amber-500/20 text-amber-200 border border-amber-400/40" : "text-zinc-400 hover:bg-white/5"
            }`}
          >
            {s}
          </button>
        ))}
      </div>

      <div className="md:col-span-3 p-5 rounded-lg border border-white/10 bg-white/5 space-y-4 text-xs">
        {section === "providers" && (
          <>
            <h2 className="text-sm font-semibold">Providers &amp; Fallback</h2>
            <div className="p-3 rounded bg-black/30 flex items-center justify-between">
              <div>
                <div className="font-medium">FreeLLMAPI (localhost:3001)</div>
                <div className="text-zinc-400">Primary 0-cost local router</div>
              </div>
              <UiBadge tone="ok">Connected</UiBadge>
            </div>
            <UiButton variant="secondary" size="sm">
              Test All Providers
            </UiButton>
          </>
        )}

        {section === "shortcuts" && (
          <>
            <h2 className="text-sm font-semibold">Keyboard Shortcuts</h2>
            <div className="space-y-2 font-mono">
              <div className="flex justify-between p-2 rounded bg-black/30">
                <span>Command Palette</span>
                <span className="text-amber-300">Ctrl + K</span>
              </div>
              <div className="flex justify-between p-2 rounded bg-black/30">
                <span>Emergency STOP</span>
                <span className="text-rose-300">Esc x2</span>
              </div>
            </div>
          </>
        )}

        {section === "labs" && (
          <>
            <h2 className="text-sm font-semibold">Labs (Experimental)</h2>
            <div className="space-y-3">
              <UiSwitch checked={labsOcr} onChange={setLabsOcr} label="Windows.Media.Ocr WinRT (Stub)" />
              <UiSwitch checked={labsCdp} onChange={setLabsCdp} label="Native RFC 6455 CDP Client" />
            </div>
          </>
        )}
      </div>
    </div>
  );
}
export default HexSettings;
