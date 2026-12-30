import { useCallback, useEffect, useRef, useState } from 'react';
import Play from 'lucide-react/dist/esm/icons/play.js';
import RefreshCw from 'lucide-react/dist/esm/icons/refresh-cw.js';
import Square from 'lucide-react/dist/esm/icons/square.js';
import RotateCcw from 'lucide-react/dist/esm/icons/rotate-ccw.js';
import Bot from 'lucide-react/dist/esm/icons/bot.js';
import { api, errorText, onJarvisEvent } from '../lib/api';
import type { ToastFn } from '../App';

interface Props {
  onToast: ToastFn;
}

function statusChip(status: string): string {
  if (status === 'running') return 'accent';
  if (status === 'failed' || status === 'budget_exceeded') return 'warn';
  return '';
}

export default function AgentRuns({ onToast }: Props) {
  const [runs, setRuns] = useState<any[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [detail, setDetail] = useState<any>(null);
  const [journal, setJournal] = useState<string[]>([]);
  const [goal, setGoal] = useState('');
  const [root, setRoot] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const journalRef = useRef<HTMLPreElement | null>(null);
  const selectedRef = useRef<string | null>(null);
  selectedRef.current = selected;

  const refreshList = useCallback(async () => {
    try {
      const res = await api.harnessListRuns();
      setRuns(res.runs ?? []);
      setError(null);
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  const refreshDetail = useCallback(async (runId: string) => {
    try {
      const d = await api.harnessRunDetail(runId);
      setDetail(d);
      const lines = (d.events ?? []).map((e: any) => `[${e.kind}] ${JSON.stringify(e.payload)}`);
      setJournal(lines.slice(-300));
      setError(null);
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void refreshList();
  }, [refreshList]);

  // Selected run: load once, then poll the durable store so the panel
  // stays truthful across relaunches and crashes (live events also
  // stream through `harness.event` below).
  useEffect(() => {
    if (!selected) {
      setDetail(null);
      setJournal([]);
      return;
    }
    void refreshDetail(selected);
    const timer = window.setInterval(() => void refreshDetail(selected), 2500);
    return () => window.clearInterval(timer);
  }, [selected, refreshDetail]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    onJarvisEvent((event) => {
      if (event.type === 'harness.event' && event.runId === selectedRef.current) {
        const kind = (event.event as any)?.kind ?? '?';
        setJournal((prev) => [...prev.slice(-299), `[${kind}] ${JSON.stringify(event.event)}`]);
      }
      if (event.type === 'harness.finished') {
        void refreshList();
        if (event.runId === selectedRef.current) void refreshDetail(event.runId as string);
        onToast(event.ok ? 'Run terminé' : 'Run en échec', String(event.detail ?? ''));
      }
    })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [refreshList, refreshDetail, onToast]);

  useEffect(() => {
    const el = journalRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [journal]);

  const start = async () => {
    const trimmed = goal.trim();
    if (!trimmed) {
      onToast('Objectif vide', 'Décris d’abord ce que l’agent doit accomplir.', 'error');
      return;
    }
    setBusy(true);
    try {
      const res = await api.harnessStartRun(trimmed, root.trim() || undefined);
      setGoal('');
      setSelected(res.runId);
      void refreshList();
      onToast('Run démarré', res.runId);
    } catch (err) {
      onToast('Démarrage impossible', errorText(err), 'error');
    } finally {
      setBusy(false);
    }
  };

  const cancel = async () => {
    if (!selected) return;
    try {
      const ok = await api.harnessCancelRun(selected);
      onToast(ok ? 'Annulation demandée' : 'Run déjà terminé', selected);
      void refreshDetail(selected);
    } catch (err) {
      onToast('Annulation impossible', errorText(err), 'error');
    }
  };

  const resume = async () => {
    if (!selected) return;
    setBusy(true);
    try {
      await api.harnessResumeRun(selected);
      onToast('Reprise lancée', selected);
      void refreshList();
      void refreshDetail(selected);
    } catch (err) {
      onToast('Reprise impossible', errorText(err), 'error');
    } finally {
      setBusy(false);
    }
  };

  const run = detail?.run;
  const active = Boolean(run?.active);

  return (
    <div className="view cb-page">
      <div className="cb-pagehead">
        <div>
          <h1 className="cb-pagetitle">Agent Runs</h1>
          <div className="cb-pagesub">Harness autonome : plans vérifiés, outils jaillés, budgets, reprise après crash.</div>
        </div>
        <div className="cb-pageactions">
          <button className="btn" onClick={() => void refreshList()}>
            <RefreshCw size={14} /> Refresh
          </button>
        </div>
      </div>
      {error ? (
        <div className="msg error" style={{ marginBottom: 14 }}>
          {error}
        </div>
      ) : null}

      <div className="cb-cols">
        <div className="cb-colmain">
          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">
                <Bot size={15} /> Nouveau run
              </div>
            </div>
            <div className="panel-body" style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              <textarea
                value={goal}
                onChange={(e) => setGoal(e.target.value)}
                placeholder="Objectif pour l’agent — ex. « Corrige le parseur dans src/parser.rs et fais passer les tests »"
                rows={3}
                style={{ resize: 'vertical' }}
              />
              <input
                value={root}
                onChange={(e) => setRoot(e.target.value)}
                placeholder="Dossier workspace (vide = workspace de l’app)"
                spellCheck={false}
              />
              <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
                <button className="btn primary" onClick={() => void start()} disabled={busy || !goal.trim()}>
                  <Play size={14} /> Lancer
                </button>
              </div>
            </div>
          </div>

          {run ? (
            <div className="panel">
              <div className="panel-head">
                <div className="panel-title">
                  <Bot size={15} /> {run.goal}
                </div>
                <span className={`chip ${statusChip(run.status)}`}>{run.status}</span>
              </div>
              <div className="panel-body flush">
                <div className="list-row">
                  <span className="hint mono" style={{ fontSize: 12 }}>{run.runId}</span>
                  <span className="grow" />
                  <span className="hint">{(detail.tokens ?? 0).toLocaleString('fr-FR')} tokens</span>
                  <span className="hint">{((detail.costMillicents ?? 0) / 1000).toFixed(2)} $</span>
                  {active ? (
                    <button className="btn small danger" onClick={() => void cancel()}>
                      <Square size={12} /> Annuler
                    </button>
                  ) : (
                    <button className="btn small" onClick={() => void resume()} disabled={busy}>
                      <RotateCcw size={12} /> Reprendre
                    </button>
                  )}
                </div>
                {(detail.steps ?? []).map((step: any) => (
                  <div className="list-row" key={step.stepId}>
                    <span className={`dot ${step.status === 'done' ? 'ok' : step.status === 'running' ? 'warn' : ''}`} />
                    <div className="grow" style={{ minWidth: 0 }}>
                      <div className="truncate">{step.title}</div>
                      {step.detail ? <div className="hint truncate">{step.detail}</div> : null}
                    </div>
                    <span className="hint">×{step.attempts}</span>
                    <span className={`chip ${statusChip(step.status)}`}>{step.status}</span>
                  </div>
                ))}
                {(detail.steps ?? []).length === 0 ? (
                  <div className="empty">
                    <strong>Aucune étape pour l’instant</strong>
                    Les étapes apparaîtront ici dès que le plan sera décomposé.
                  </div>
                ) : null}
              </div>
            </div>
          ) : null}

          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">Journal</div>
              <span className="hint">{selected ? 'streamé en direct + relu depuis le store' : 'sélectionne un run'}</span>
            </div>
            <div className="panel-body flush">
              <pre
                ref={journalRef}
                className="mono"
                style={{ margin: 0, padding: '12px 14px', maxHeight: 320, overflow: 'auto', fontSize: 11, whiteSpace: 'pre-wrap', wordBreak: 'break-word' }}
              >
                {journal.length > 0 ? journal.join('\n') : '—'}
              </pre>
            </div>
          </div>
        </div>

        <div>
          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">Runs</div>
              <span className="chip">{runs.length}</span>
            </div>
            <div className="panel-body flush">
              {runs.map((r: any) => (
                <button
                  key={r.runId}
                  className="list-row"
                  style={{ width: '100%', textAlign: 'left', background: r.runId === selected ? 'rgba(255,255,255,0.06)' : undefined, cursor: 'pointer' }}
                  onClick={() => setSelected(r.runId)}
                >
                  <span className={`dot ${r.active ? 'ok' : ''}`} />
                  <span className="grow" style={{ minWidth: 0 }}>
                    <span className="truncate" style={{ display: 'block' }}>{r.goal}</span>
                    <span className="hint mono" style={{ fontSize: 11 }}>{r.runId}</span>
                  </span>
                  <span className={`chip ${statusChip(r.status)}`}>{r.status}</span>
                </button>
              ))}
              {runs.length === 0 ? (
                <div className="empty">
                  <strong>Aucun run pour l’instant</strong>
                  Lance ton premier objectif ci-dessus : chaque run est journalisé et reprenable après un crash.
                </div>
              ) : null}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
