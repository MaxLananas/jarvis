import React, { useState } from "react";
import { UiBadge, UiButton } from "./ui/DesignSystem";

export function SessionRecorder() {
  const [recording, setRecording] = useState(false);
  const [maskSecrets, setMaskSecrets] = useState(true);
  const [frames, setFrames] = useState(0);

  const toggle = () => {
    if (!recording) {
      setFrames((f) => f + 1);
    }
    setRecording((r) => !r);
  };

  return (
    <div className="p-4 rounded-lg border border-white/10 bg-white/5 flex flex-wrap items-center justify-between gap-3 text-xs">
      <div className="flex items-center gap-2">
        <UiBadge tone={recording ? "danger" : "neutral"}>{recording ? "REC" : "IDLE"}</UiBadge>
        <span className="font-medium">Demo Recorder</span>
        <span className="text-zinc-400">({frames} frames captured)</span>
      </div>
      <div className="flex items-center gap-2">
        <button
          type="button"
          onClick={() => setMaskSecrets((m) => !m)}
          className="px-2.5 py-1 rounded border border-white/15 bg-black/30 text-zinc-200"
        >
          Secret Masking: {maskSecrets ? "ON" : "OFF"}
        </button>
        <UiButton variant={recording ? "danger" : "primary"} size="sm" onClick={toggle}>
          {recording ? "Stop Recording" : "Record Demo"}
        </UiButton>
      </div>
    </div>
  );
}
export default SessionRecorder;
