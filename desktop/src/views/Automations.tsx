import { useCallback, useEffect, useMemo, useState } from 'react';
import Activity from 'lucide-react/dist/esm/icons/activity.js';
import Bot from 'lucide-react/dist/esm/icons/bot.js';
import CheckCircle2 from 'lucide-react/dist/esm/icons/check-circle-2.js';
import CircleSlash from 'lucide-react/dist/esm/icons/circle-slash.js';
import Layers from 'lucide-react/dist/esm/icons/layers.js';
import PauseCircle from 'lucide-react/dist/esm/icons/pause-circle.js';
import Play from 'lucide-react/dist/esm/icons/play.js';
import Power from 'lucide-react/dist/esm/icons/power.js';
import RefreshCw from 'lucide-react/dist/esm/icons/refresh-cw.js';
import Repeat from 'lucide-react/dist/esm/icons/repeat.js';
import Trash2 from 'lucide-react/dist/esm/icons/trash-2.js';
import Download from 'lucide-react/dist/esm/icons/download.js';
import Upload from 'lucide-react/dist/esm/icons/upload.js';
import WorkflowIcon from 'lucide-react/dist/esm/icons/workflow.js';
import XCircle from 'lucide-react/dist/esm/icons/x-circle.js';
import Zap from 'lucide-react/dist/esm/icons/zap.js';
import { api, errorText, onJarvisEvent } from '../lib/api';
import { relativeTime } from '../lib/format';
import type { ToastFn } from '../App';

interface Props {
  onToast: ToastFn;
}

const pick = (row: any, ...keys: string[]): any => {
  for (const key of keys) {
    const value = row?.[key];
    if (value !== undefined && value !== null) return value;
  }
  return undefined;
};

function statusTone(status?: string): 'ok' | 'warn' | 'bad' | 'plain' {
  const value = String(status ?? '').toLowerCase();
  if (['ok', 'success', 'done', 'finished', 'completed'].includes(value)) return 'ok';
  if (['running', 'pending', 'starting'].includes(value)) return 'warn';
  if (['failed', 'error', 'cancelled', 'canceled', 'interrupted'].includes(value)) return 'bad';
  return 'plain';
}

export default function Automations({ onToast }: Props) {
  const [workflows, setWorkflows] = useState<any[]>([]);
  const [templates, setTemplates] = useState<any[]>([]);
  const [runs, setRuns] = useState<any[]>([]);
  const [subagents, setSubagents] = useState<any[]>([]);
  const [controls, setControls] = useState<any>(null);
  const [events, setEvents] = useState<{ label: string; at: number }[]>([]);
  const [loading, setLoading] = useState(true);

  const reload = useCallback(async () => {
    const [w, t, r, s, c] = await Promise.allSettled([
      api.listWorkflows(),
      api.workflowTemplates(),
      api.listWorkflowRuns(null, 25),
      api.subagentsHistory(15),
      api.controls(),
    ]);
    if (w.status === 'fulfilled') setWorkflows(w.value ?? []);
    if (t.status === 'fulfilled') setTemplates(t.value ?? []);
    if (r.status === 'fulfilled') setRuns(r.value ?? []);
    if (s.status === 'fulfilled') setSubagents(s.value ?? []);
    if (c.status === 'fulfilled') setControls(c.value);
    setLoading(false);
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  useEffect(() => {
    let stop: (() => void) | null = null;
    void onJarvisEvent((event) => {
      const type = String(event.type ?? '');
      if (!/workflow|subagent|gateway|run/i.test(type)) return;
      setEvents((current) => [{ label: type, at: event.at ?? Date.now() }, ...current].slice(0, 12));
      if (/workflow|subagent|run/i.test(type)) void reload();
    }).then((unlisten) => {
      stop = unlisten;
    });
    return () => stop?.();
  }, [reload]);

  const toggle = async (key: 'relaunch' | 'tunnel' | 'gateway', value: boolean) => {
    try {
      const next = await api.setControl(key, value);
      setControls({ ...(controls ?? {}), ...next });
      onToast(
        key === 'relaunch' ? (value ? 'Relance réactivée' : 'Jarvis restera fermé') : key === 'tunnel' ? (value ? 'Rétablissement du tunnel actif' : 'Tunnel laissé tel quel') : value ? 'Reprise du tunnel au démarrage' : 'Plus de reprise automatique',
        value ? 'Le gardien obéira au prochain tour.' : 'Il ne le fera plus tant que tu ne le réactives pas.',
      );
    } catch (error) {
      onToast('Réglage impossible', errorText(error), 'error');
    }
  };

  const run = async (workflow: any) => {
    try {
      await api.runWorkflow(pick(workflow, 'id'));
      onToast('Exécution lancée', String(pick(workflow, 'name') ?? ''));
      setTimeout(() => void reload(), 900);
    } catch (error) {
      onToast('Lancement impossible', errorText(error), 'error');
    }
  };

  const remove = async (workflow: any) => {
    try {
      await api.deleteWorkflow(pick(workflow, 'id'));
      await reload();
      onToast('Automatisation supprimée');
    } catch (error) {
      onToast('Suppression impossible', errorText(error), 'error');
    }
  };

  const createFrom = async (template: any) => {
    try {
      await api.saveWorkflow({
        id: null,
        name: String(pick(template, 'name') ?? 'Nouvelle automatisation'),
        description: String(pick(template, 'description') ?? ''),
        graph: pick(template, 'graph') ?? { nodes: [], edges: [] },
        enabled: true,
      });
      await reload();
      onToast('Automatisation créée', String(pick(template, 'name') ?? ''));
    } catch (error) {
      onToast('Création impossible', errorText(error), 'error');
    }
  };

  const exportWorkflow = (workflow: any) => {
    const payload = {
      format: 'proxtrace-workflow/1',
      name: String(pick(workflow, 'name') ?? 'Workflow'),
      description: String(pick(workflow, 'description') ?? ''),
      graph: pick(workflow, 'graph') ?? { nodes: [], edges: [] },
      enabled: pick(workflow, 'enabled') !== false,
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement('a');
    anchor.href = url;
    anchor.download = `workflow-${String(pick(workflow, 'name') ?? 'sans-nom').toLowerCase().replace(/[^a-z0-9]+/g, '-')}.json`;
    anchor.click();
    URL.revokeObjectURL(url);
    onToast('Workflow exporté', String(pick(workflow, 'name') ?? ''));
  };

  const importWorkflow = async (file: File) => {
    try {
      const data = JSON.parse(await file.text());
      if (!data || typeof data !== 'object' || !data.graph || !Array.isArray(data.graph.nodes)) {
        throw new Error('Fichier invalide : workflow Proxtrace attendu (champ graph.nodes manquant).');
      }
      await api.saveWorkflow({
        id: null,
        name: String(data.name ?? 'Workflow importé'),
        description: String(data.description ?? ''),
        graph: data.graph,
        enabled: data.enabled !== false,
      });
      await reload();
      onToast('Workflow importé', String(data.name ?? ''));
    } catch (error) {
      onToast('Import impossible', errorText(error), 'error');
    }
  };

  const running = useMemo(() => runs.filter((item) => statusTone(pick(item, 'status')) === 'warn').length, [runs]);
  const succeeded = useMemo(() => runs.filter((item) => statusTone(pick(item, 'status')) === 'ok').length, [runs]);

  return (
    <div className="view cb-page au-view">
      <style>{STYLE}</style>

      <header className="cb-pagehead">
        <div>
          <h1 className="cb-pagetitle">Actions — Workflows</h1>
          <div className="cb-pagesub">Tes workflows façon GitHub Actions : ils compilent et tournent sur cette machine, avec l'historique de chaque exécution.</div>
        </div>
        <div className="cb-pageactions">
          <button className="btn" onClick={() => void reload()}>
            <RefreshCw size={14} /> Rafraîchir
          </button>
        </div>
      </header>

      <section className="au-controls">
        <div className="au-controls-head">
          <Power size={16} />
          <div>
            <strong>Contrôles</strong>
            <p>Le gardien lit ces trois interrupteurs à chaque tour. Ce que tu coupes ici, il ne le fait plus.</p>
          </div>
        </div>
        <div className="au-controls-grid">
          <Toggle
            label="Me rouvrir quand je ferme"
            hint="Coupé : quand tu fermes Jarvis à la main, il reste fermé. Personne ne le relance derrière toi."
            value={!!controls?.relaunch}
            disabled={!controls}
            onChange={(value) => void toggle('relaunch', value)}
          />
          <Toggle
            label="Rétablir le tunnel tout seul"
            hint="Coupé : un tunnel tombé ne déclenche plus de redémarrage de l'application."
            value={!!controls?.tunnel}
            disabled={!controls}
            onChange={(value) => void toggle('tunnel', value)}
          />
          <Toggle
            label="Reprendre le tunnel au démarrage"
            hint="Ouvert : un tunnel qui était ouvert se rouvre seul au lancement suivant."
            value={!!controls?.gateway}
            disabled={!controls}
            onChange={(value) => void toggle('gateway', value)}
          />
        </div>
        {controls?.file ? <code className="au-path">{controls.file}</code> : null}
      </section>

      <div className="au-stats">
        <Stat icon={WorkflowIcon} value={workflows.length} label="automatisations" />
        <Stat icon={Zap} value={running} label="en cours" tone={running ? 'warn' : undefined} />
        <Stat icon={CheckCircle2} value={succeeded} label="réussies récemment" tone="ok" />
        <Stat icon={Bot} value={subagents.length} label="sous-agents" />
      </div>

      <div className="au-cols">
        <section className="au-panel">
          <h2 className="au-h2">
            <WorkflowIcon size={14} /> Workflows
          </h2>
          <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
            <label className="au-btn" style={{ cursor: 'pointer' }}>
              <Upload size={13} /> Importer un workflow (.json)
              <input
                type="file"
                accept="application/json,.json"
                style={{ display: 'none' }}
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  e.target.value = '';
                  if (f) void importWorkflow(f);
                }}
              />
            </label>
          </div>
          {loading && <p className="au-empty">Chargement…</p>}
          {!loading && workflows.length === 0 && (
            <p className="au-empty">Aucun workflow. Prends un modèle ci-dessous : il arrive tout prêt, tu le renommes, puis tu le lances (« Run »).</p>
          )}
          <ul className="au-list">
            {workflows.map((workflow) => {
              const id = pick(workflow, 'id');
              const last = runs.find((item) => pick(item, 'workflowId', 'workflow_id') === id);
              const tone = statusTone(pick(last, 'status'));
              return (
                <li key={id} className="au-card">
                  <div className="au-card-head">
                    <strong>{pick(workflow, 'name') ?? 'Sans nom'}</strong>
                    <span className={`au-chip au-chip-${tone}`}>{pick(last, 'status') ?? 'jamais lancée'}</span>
                  </div>
                  {pick(workflow, 'description') ? <p className="au-card-sub">{pick(workflow, 'description')}</p> : null}
                  <div className="au-card-foot">
                    <span>{last ? relativeTime(pick(last, 'startedAt', 'started_at')) : `créée ${relativeTime(pick(workflow, 'createdAt', 'created_at'))}`}</span>
                    <div className="au-actions">
                      <button className="au-btn au-btn-go" onClick={() => void run(workflow)}>
                        <Play size={13} /> Lancer
                      </button>
                      <button className="au-icon" title="Exporter le workflow (JSON)" onClick={() => exportWorkflow(workflow)}>
                        <Download size={13} />
                      </button>
                      <button className="au-icon au-danger" title="Supprimer" onClick={() => void remove(workflow)}>
                        <Trash2 size={13} />
                      </button>
                    </div>
                  </div>
                </li>
              );
            })}
          </ul>

          {templates.length > 0 && (
            <>
              <h2 className="au-h2">
                <Layers size={14} /> Modèles prêts à l'emploi
              </h2>
              <div className="au-templates">
                {templates.map((template) => (
                  <button key={pick(template, 'id') ?? pick(template, 'name')} className="au-template" onClick={() => void createFrom(template)}>
                    <Zap size={13} />
                    <span>{pick(template, 'name') ?? 'Modèle'}</span>
                    <em>{pick(template, 'description') ?? ''}</em>
                  </button>
                ))}
              </div>
            </>
          )}
        </section>

        <section className="au-panel">
          <h2 className="au-h2">
            <Repeat size={14} /> Exécutions — historique des runs
          </h2>
          {runs.length === 0 ? (
            <p className="au-empty">Aucune exécution enregistrée. Lance un workflow pour voir son run ici, comme dans GitHub Actions.</p>
          ) : (
            <ul className="au-runs">
              {runs.slice(0, 14).map((item) => {
                const tone = statusTone(pick(item, 'status'));
                const started = pick(item, 'startedAt', 'started_at');
                const ended = pick(item, 'endedAt', 'ended_at');
                const seconds = started && ended ? Math.max(1, Math.round((ended - started) / 1000)) : null;
                const name = workflows.find((workflow) => pick(workflow, 'id') === pick(item, 'workflowId', 'workflow_id'))?.name ?? 'automatisation';
                return (
                  <li key={pick(item, 'id')} className={`au-run au-run-${tone}`}>
                    <span className="au-run-dot">{tone === 'ok' ? <CheckCircle2 size={13} /> : tone === 'bad' ? <XCircle size={13} /> : tone === 'warn' ? <Activity size={13} /> : <CircleSlash size={13} />}</span>
                    <div>
                      <div className="au-run-title">{name}</div>
                      <div className="au-run-meta">
                        {pick(item, 'status')} · {relativeTime(started)}
                        {seconds ? ` · ${seconds}s` : ''}
                      </div>
                      {pick(item, 'error') ? <div className="au-run-error">{String(pick(item, 'error')).slice(0, 160)}</div> : null}
                    </div>
                    {tone === 'warn' && (
                      <button
                        className="au-icon"
                        title="Arrêter"
                        onClick={async () => {
                          try {
                            await api.cancelWorkflowRun(pick(item, 'id'));
                            await reload();
                          } catch (error) {
                            onToast('Arrêt impossible', errorText(error), 'error');
                          }
                        }}
                      >
                        <PauseCircle size={14} />
                      </button>
                    )}
                  </li>
                );
              })}
            </ul>
          )}

          <h2 className="au-h2">
            <Bot size={14} /> Sous-agents récents
          </h2>
          {subagents.length === 0 ? (
            <p className="au-empty">Aucun sous-agent n'a encore tourné. Demande à Jarvis de découper un travail en parallèle.</p>
          ) : (
            <ul className="au-runs">
              {subagents.slice(0, 8).map((item, index) => (
                <li key={`${pick(item, 'name')}-${index}`} className={`au-run au-run-${statusTone(pick(item, 'status'))}`}>
                  <span className="au-run-dot">
                    <Bot size={13} />
                  </span>
                  <div>
                    <div className="au-run-title">{pick(item, 'name') ?? 'sous-agent'}</div>
                    <div className="au-run-meta">
                      {pick(item, 'model') || pick(item, 'preset') || 'modèle courant'} · {pick(item, 'status')} ·{' '}
                      {pick(item, 'ms') ? `${Math.round(Number(pick(item, 'ms')) / 1000)}s` : '—'}
                    </div>
                  </div>
                </li>
              ))}
            </ul>
          )}

          {events.length > 0 && (
            <>
              <h2 className="au-h2">
                <Activity size={14} /> En direct
              </h2>
              <ul className="au-events">
                {events.map((event, index) => (
                  <li key={`${event.label}-${index}`}>
                    <span>{event.label}</span>
                    <em>{relativeTime(event.at)}</em>
                  </li>
                ))}
              </ul>
            </>
          )}
        </section>
      </div>
    </div>
  );
}

function Toggle({
  label,
  hint,
  value,
  disabled,
  onChange,
}: {
  label: string;
  hint: string;
  value: boolean;
  disabled?: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <div className={`au-toggle${value ? ' au-toggle-on' : ''}${disabled ? ' au-toggle-wait' : ''}`}>
      <button className="au-switch" role="switch" aria-checked={value} disabled={disabled} onClick={() => onChange(!value)}>
        <span />
      </button>
      <div>
        <strong>{label}</strong>
        <p>{hint}</p>
      </div>
    </div>
  );
}

function Stat({ icon: Icon, value, label, tone }: { icon: any; value: number; label: string; tone?: 'ok' | 'warn' }) {
  return (
    <div className={`au-stat${tone ? ` au-stat-${tone}` : ''}`}>
      <Icon size={15} />
      <span className="au-stat-value">{value}</span>
      <span className="au-stat-label">{label}</span>
    </div>
  );
}

const STYLE = `
.au-view { --au-line: var(--border, rgba(255,255,255,.09)); --au-card: var(--panel-2, rgba(255,255,255,.03)); }
.au-controls { border: 1px solid var(--au-line); border-radius: 16px; background: linear-gradient(180deg, rgba(255,255,255,.10), transparent 70%), var(--au-card); padding: 15px 16px; margin-bottom: 14px; }
.au-controls-head { display: flex; gap: 10px; align-items: flex-start; margin-bottom: 12px; }
.au-controls-head strong { font-size: 14px; }
.au-controls-head p { margin: 3px 0 0; font-size: 12.5px; opacity: .68; max-width: 70ch; }
.au-controls-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(230px, 1fr)); gap: 10px; }
.au-toggle { display: flex; gap: 11px; align-items: flex-start; padding: 11px 12px; border: 1px solid var(--au-line); border-radius: 13px; background: rgba(0,0,0,.16); }
.au-toggle-on { border-color: rgba(111,211,176,.4); }
.au-toggle-wait { opacity: .5; }
.au-toggle strong { font-size: 12.8px; }
.au-toggle p { margin: 3px 0 0; font-size: 11.5px; opacity: .62; line-height: 1.45; }
.au-switch { width: 38px; height: 22px; border-radius: 999px; border: 1px solid var(--au-line); background: rgba(255,255,255,.06); position: relative; cursor: pointer; flex: none; transition: background .18s, border-color .18s; }
.au-switch span { position: absolute; top: 2px; left: 2px; width: 16px; height: 16px; border-radius: 999px; background: rgba(255,255,255,.6); transition: transform .18s, background .18s; }
.au-toggle-on .au-switch { background: rgba(111,211,176,.28); border-color: rgba(111,211,176,.65); }
.au-toggle-on .au-switch span { transform: translateX(16px); background: #6fd3b0; }
.au-path { display: block; margin-top: 10px; font-size: 10.5px; opacity: .45; word-break: break-all; }
.au-stats { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; margin-bottom: 16px; }
.au-stat { display: flex; align-items: center; gap: 8px; padding: 11px 13px; border: 1px solid var(--au-line); border-radius: 13px; background: var(--au-card); }
.au-stat-value { font-size: 18px; font-weight: 650; }
.au-stat-label { font-size: 11.5px; opacity: .6; }
.au-stat-ok { color: #6fd3b0; }
.au-stat-warn { color: #f2937c; }
.au-cols { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; align-items: start; }
.au-panel { border: 1px solid var(--au-line); border-radius: 16px; background: var(--au-card); padding: 14px; }
.au-h2 { display: flex; align-items: center; gap: 7px; font-size: 12px; text-transform: uppercase; letter-spacing: .09em; opacity: .6; margin: 4px 0 10px; font-weight: 600; }
.au-h2:not(:first-child) { margin-top: 18px; }
.au-list, .au-runs, .au-events { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
.au-card { border: 1px solid var(--au-line); border-radius: 13px; padding: 12px; background: rgba(0,0,0,.14); }
.au-card-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.au-card-head strong { font-size: 13.2px; }
.au-card-sub { margin: 6px 0 0; font-size: 12px; opacity: .62; }
.au-card-foot { display: flex; align-items: center; justify-content: space-between; margin-top: 10px; font-size: 11.5px; opacity: .62; }
.au-actions { display: flex; gap: 6px; align-items: center; opacity: 1; }
.au-btn { display: inline-flex; align-items: center; gap: 5px; border: 1px solid var(--au-line); background: transparent; color: inherit; border-radius: 999px; padding: 5px 11px; font-size: 11.5px; cursor: pointer; }
.au-btn-go:hover { border-color: rgba(111,211,176,.6); color: #6fd3b0; }
.au-icon { background: transparent; border: 1px solid transparent; color: inherit; opacity: .65; border-radius: 8px; width: 26px; height: 26px; display: grid; place-items: center; cursor: pointer; }
.au-icon:hover { opacity: 1; background: rgba(255,255,255,.07); }
.au-danger:hover { color: #e8bd62; }
.au-chip { font-size: 10.5px; padding: 2px 8px; border-radius: 999px; border: 1px solid var(--au-line); text-transform: lowercase; }
.au-chip-ok { border-color: rgba(111,211,176,.5); color: #6fd3b0; }
.au-chip-warn { border-color: rgba(255,176,146,.5); color: #f2937c; }
.au-chip-bad { border-color: rgba(255,138,91,.55); color: #e8bd62; }
.au-templates { display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 8px; }
.au-template { display: flex; flex-direction: column; gap: 4px; text-align: left; border: 1px dashed var(--au-line); border-radius: 12px; background: transparent; color: inherit; padding: 10px; cursor: pointer; }
.au-template:hover { border-color: rgba(255,255,255,.6); background: rgba(255,255,255,.08); }
.au-template span { font-size: 12.5px; font-weight: 550; }
.au-template em { font-size: 11px; opacity: .55; font-style: normal; }
.au-run { display: flex; gap: 9px; align-items: flex-start; padding: 9px 11px; border: 1px solid var(--au-line); border-radius: 12px; background: rgba(0,0,0,.14); }
.au-run-dot { margin-top: 2px; opacity: .8; }
.au-run-ok .au-run-dot { color: #6fd3b0; }
.au-run-bad .au-run-dot { color: #e8bd62; }
.au-run-warn .au-run-dot { color: #f2937c; }
.au-run-title { font-size: 12.8px; }
.au-run-meta { font-size: 11px; opacity: .58; margin-top: 2px; }
.au-run-error { font-size: 11px; color: #f2937c; margin-top: 4px; font-family: ui-monospace, Menlo, monospace; }
.au-events { gap: 4px; }
.au-events li { display: flex; justify-content: space-between; font-size: 11.5px; opacity: .7; border-bottom: 1px dashed var(--au-line); padding: 4px 0; }
.au-events em { font-style: normal; opacity: .55; }
.au-empty { font-size: 12.5px; opacity: .55; border: 1px dashed var(--au-line); border-radius: 12px; padding: 12px; }
@media (max-width: 980px) { .au-cols { grid-template-columns: 1fr; } .au-stats { grid-template-columns: repeat(2, 1fr); } }
`;
