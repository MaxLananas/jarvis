import React, { useState } from "react";
import CompanionOverlay from "./components/CompanionOverlay";
import GlobalTopbar from "./components/GlobalTopbar";
import SessionRecorder from "./components/SessionRecorder";
import UnifiedMissionControl from "./components/UnifiedMissionControl";
import { UiCommandPalette } from "./components/ui/DesignSystem";
import AgentRuns from "./views/AgentRuns";
import Costs from "./views/Costs";
import Forge from "./views/Forge";
import Goals from "./views/Goals";
import HexSettings from "./views/HexSettings";
import Memory from "./views/Memory";
import NightReview from "./views/NightReview";
import NowFleet from "./views/NowFleet";
import OnboardingWizard from "./views/OnboardingWizard";
import Px1Pairing from "./views/Px1Pairing";
import Skills from "./views/Skills";

export type ViewId = string;
export type Navigate = (view: ViewId, opts?: unknown) => void;
export type ToastFn = (title: string, detail?: string, tone?: "ok" | "error" | "err" | "info") => void;

type NavId =
  | "now"
  | "runs"
  | "computer"
  | "goals"
  | "memory"
  | "night"
  | "forge"
  | "px1"
  | "costs"
  | "skills"
  | "settings"
  | "wizard";

const NAV_ITEMS: { id: NavId; label: string }[] = [
  { id: "now", label: "Now / Fleet" },
  { id: "runs", label: "Agent Runs" },
  { id: "computer", label: "Computer Use" },
  { id: "goals", label: "Goals" },
  { id: "memory", label: "Memory" },
  { id: "night", label: "Night Review" },
  { id: "forge", label: "Forge" },
  { id: "px1", label: "px1 Relay" },
  { id: "costs", label: "Costs & Savings" },
  { id: "skills", label: "Skills" },
  { id: "settings", label: "Settings" },
  { id: "wizard", label: "Setup Wizard" },
];

export default function App() {
  const [active, setActive] = useState<NavId>("computer");
  const [companionActive, setCompanionActive] = useState(false);

  const commands = NAV_ITEMS.map((item) => ({
    id: item.id,
    label: `Go to ${item.label}`,
    action: () => setActive(item.id),
  }));

  const renderView = () => {
    switch (active) {
      case "now":
        return <NowFleet />;
      case "runs":
        return <AgentRuns />;
      case "computer":
        return <UnifiedMissionControl />;
      case "goals":
        return <Goals />;
      case "memory":
        return <Memory />;
      case "night":
        return <NightReview />;
      case "forge":
        return <Forge />;
      case "px1":
        return <Px1Pairing />;
      case "costs":
        return <Costs />;
      case "skills":
        return <Skills />;
      case "settings":
        return <HexSettings />;
      case "wizard":
        return (
          <OnboardingWizard
            onComplete={() => setActive("computer")}
            onEnableDemo={() => setActive("computer")}
          />
        );
    }
  };

  return (
    <div className="min-h-screen bg-zinc-950 text-zinc-100 flex flex-col">
      <GlobalTopbar
        pendingApprovals={1}
        tunnelOnline={true}
        tokensSpent={45}
        tokensLimit={100}
        onEmergencyStop={() => setCompanionActive(false)}
      />

      <div className="flex flex-1 overflow-hidden">
        <aside className="w-52 border-r border-white/10 bg-zinc-950 p-3 flex flex-col justify-between">
          <nav className="space-y-1">
            {NAV_ITEMS.map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => setActive(item.id)}
                className={`w-full text-left px-3 py-2 rounded text-xs transition ${
                  active === item.id
                    ? "bg-amber-500/20 text-amber-200 border border-amber-400/40 font-medium"
                    : "text-zinc-400 hover:bg-white/5 hover:text-zinc-200"
                }`}
              >
                {item.label}
              </button>
            ))}
          </nav>

          <button
            type="button"
            onClick={() => setCompanionActive((c) => !c)}
            className="px-3 py-2 rounded border border-white/15 bg-white/5 text-xs text-zinc-200 hover:bg-white/10"
          >
            Companion: {companionActive ? "ON" : "OFF"}
          </button>
        </aside>

        <main className="flex-1 overflow-y-auto">
          <div className="p-4 pb-0">
            <SessionRecorder />
          </div>
          {renderView()}
        </main>
      </div>

      <UiCommandPalette commands={commands} />
      <CompanionOverlay
        active={companionActive}
        target={{ x: 500, y: 400, width: 120, height: 40, label: "Submit Form" }}
        onStop={() => setCompanionActive(false)}
      />
    </div>
  );
}
