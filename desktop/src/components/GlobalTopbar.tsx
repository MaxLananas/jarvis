import React from "react";
import { UiBadge, UiButton } from "./ui/DesignSystem";

export function GlobalTopbar({
  pendingApprovals,
  tunnelOnline,
  tokensSpent,
  tokensLimit,
  onEmergencyStop,
}: {
  pendingApprovals: number;
  tunnelOnline: boolean;
  tokensSpent: number;
  tokensLimit: number;
  onEmergencyStop: () => void;
}) {
  return (
    <header className="h-12 px-4 border-b border-white/10 bg-zinc-950 flex items-center justify-between text-xs">
      <div className="flex items-center gap-3">
        <span className="font-semibold tracking-wide text-amber-400">JARVIS OS</span>
        <UiBadge tone={tunnelOnline ? "ok" : "warn"}>{tunnelOnline ? "px1: Online" : "px1: Offline"}</UiBadge>
        <UiBadge tone={pendingApprovals > 0 ? "warn" : "neutral"}>
          Approvals: {pendingApprovals}
        </UiBadge>
      </div>
      <div className="flex items-center gap-3">
        <span className="text-zinc-400 font-mono">
          Budget: {tokensSpent}/{tokensLimit} tok
        </span>
        <UiButton variant="danger" size="sm" onClick={onEmergencyStop}>
          STOP
        </UiButton>
      </div>
    </header>
  );
}
export default GlobalTopbar;
