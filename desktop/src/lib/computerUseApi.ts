export interface LiveEvalMetrics {
  tasks_total: number;
  uia_grounding_hits: number;
  pixel_grounding_hits: number;
  uia_accuracy: number;
  pixel_accuracy: number;
  avg_latency_ms: number;
}

export async function fetchComputerUseEvals(): Promise<{ live: boolean; data: LiveEvalMetrics }> {
  try {
    const res = await fetch("/px1/desktop/evals");
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const data = (await res.json()) as LiveEvalMetrics;
    return { live: true, data };
  } catch {
    return {
      live: false,
      data: {
        tasks_total: 4,
        uia_grounding_hits: 4,
        pixel_grounding_hits: 3,
        uia_accuracy: 1.0,
        pixel_accuracy: 0.75,
        avg_latency_ms: 1.2,
      },
    };
  }
}

export async function triggerEmergencyStop(): Promise<boolean> {
  try {
    const res = await fetch("/px1/desktop/stop", { method: "POST" });
    return res.ok;
  } catch {
    return false;
  }
}
