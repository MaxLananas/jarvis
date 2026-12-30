import { useEffect, useState } from 'react';
import CheckCircle2 from 'lucide-react/dist/esm/icons/check-circle-2.js';
import Moon from 'lucide-react/dist/esm/icons/moon.js';
import Play from 'lucide-react/dist/esm/icons/play.js';
import Plus from 'lucide-react/dist/esm/icons/plus.js';
import RefreshCw from 'lucide-react/dist/esm/icons/refresh-cw.js';
import Square from 'lucide-react/dist/esm/icons/square.js';
import Trash2 from 'lucide-react/dist/esm/icons/trash-2.js';
import Zap from 'lucide-react/dist/esm/icons/zap.js';
import { api, errorText, type Json } from '../lib/api';

type ToastFn = (title: string, body?: string, kind?: 'info' | 'error') => void;

const str = (v: unknown, fallback = ''): string =>
  typeof v === 'string' ? v : v == null ? fallback : String(v);
const num = (v: unknown, fallback = 0): number =>
  typeof v === 'number' ? v : Number(v) || fallback;

const STATUS_FR: Record<string, string> = {
  queued: 'En attente',
  running: 'En cours',
  validated_awaiting_approval: 'Validée — à décider',
  integrated: 'Intégrée',
  failed: 'Échec',
  interrupted: 'Interrompue',
};

function statusStyle(status: string): React.CSSProperties {
  const base: React.CSSProperties = {
    borderRadius: 999, padding: '1px 8px', fontSize: 11, fontWeight: 650, whiteSpace: 'nowrap',
  };
  switch (status) {
    case 'running': return { ...base, background: 'rgba(168,168,164,0.18)', color: '#b8b8b4' };
    case 'validated_awaiting_approval': return { ...base, background: 'rgba(111,211,176,0.16)', color: '#6fd3b0' };
    case 'failed': return { ...base, background: 'rgba(242,147,124,0.16)', color: '#f2937c' };
    case 'integrated': return { ...base, background: 'rgba(111,211,176,0.16)', color: '#6fd3b0' };
    default: return { ...base, background: 'rgba(168,168,164,0.16)', color: '#b8b8b4' };
  }
}

const KINDS = [
  'improve_code', 'find_bug', 'research', 'refactor', 'write_tests',
  'security', 'performance', 'quality', 'consolidate', 'explore',
];

export default function NightEnginePanel({ onToast }: { onToast: ToastFn }) {
  const [status, setStatus] = useState<Json | null>(null);
  const [providers, setProviders] = useState<Json[]>([]);
  const [hasKey, setHasKey] = useState(false);
  const [jobs, setJobs] = useState<Json[]>([]);
  const [decisions, setDecisions] = useState<Json[]>([]);
  const [usage, setUsage] = useState<Json | null>(null);
  const [newTitle, setNewTitle] = useState('');
  const [newObjective, setNewObjective] = useState('');
  const [newKind, setNewKind] = useState('improve_code');
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const [busy, setBusy] = useState('');

  const load = async () => {
    const [s, pool, q, d, u] = await Promise.all([
      api.nightEngineStatus().catch(() => null),
      api.nightProviderPool().catch(() => null),
      api.nightQueue(80).catch(() => [] as Json[]),
      api.nightDecisions(8).catch(() => [] as Json[]),
      api.nightUsageToday().catch(() => null),
    ]);
    setUsage(u);
    setStatus(s);
    if (pool) {
      setProviders((pool.providers as Json[] | undefined) ?? []);
      setHasKey(pool.has_api_key === true);
    }
    setJobs(q);
    setDecisions(d);
  };

  useEffect(() => { void load(); }, []);

  const act = async (label: string, fn: () => Promise<Json>, okMsg: string) => {
    setBusy(label);
    try {
      const r = await fn();
      onToast(okMsg, str(r.summary) || str(r.note));
      await load();
    } catch (e) {
      onToast('Erreur', errorText(e), 'error');
    } finally {
      setBusy('');
    }
  };

  const addJob = async () => {
    const objective = newObjective.trim();
    if (!objective) return;
    setBusy('add');
    try {
      const title = newTitle.trim() || objective.slice(0, 56);
      await api.nightEnqueueV2(title, newKind, objective, 5);
      onToast('Tâche ajoutée', 'Elle sera traitée par le prochain cycle.');
      setNewTitle(''); setNewObjective('');
      await load();
    } catch (e) {
      onToast('Erreur', errorText(e), 'error');
    } finally {
      setBusy('');
    }
  };

  const removeJob = async (job: Json) => {
    const id = str(job.id);
    setBusy('del');
    try {
      await api.nightDeleteJob(id);
      onToast('Tâche supprimée', str(job.title));
      setConfirmDelete(null);
      await load();
    } catch (e) {
      onToast('Suppression impossible', errorText(e), 'error');
    } finally {
      setBusy('');
    }
  };

  const validated = jobs.filter((j) => str(j.status) === 'validated_awaiting_approval');
  const counts = (status?.counts_by_status as Record<string, unknown> | undefined) ?? {};
  // Le compteur du panneau ne doit JAMAIS venir de la liste tronquée (80 jobs) :
  // counts_by_status est le total exact en base (le « 51 vs 752 » venait de là).
  const validatedTotal = typeof counts['validated_awaiting_approval'] === 'number' ? (counts['validated_awaiting_approval'] as number) : validated.length;
  const workers = typeof status?.workers === 'number' ? status.workers : 1;
  const keylessCount = providers.filter((p) => p.keyless === true).length;
  const lastCycle = status?.last_cycle as Json | undefined;

  return (
    <div style={{ display: 'grid', gap: 14 }}>
      {/* ── État en une ligne ─────────────────────────────────────────────── */}
      <div className="panel">
        <div className="panel-head">
          <div className="panel-title"><Moon size={15} /> Worker de nuit — état</div>
          <button className="btn small" onClick={() => void load()}><RefreshCw size={12} /> Actualiser</button>
        </div>
        <div className="panel-body">
          {!status ? (
            <p className="hint">Moteur indisponible — relance Jarvis avec la dernière version compilée.</p>
          ) : (
            <>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center', marginBottom: 8 }}>
                <span style={statusStyle(status.enabled ? 'validated_awaiting_approval' : 'queued')}>
                  {status.enabled ? '● Activé' : '○ Arrêté'}
                </span>
                <span style={statusStyle(status.running ? 'running' : 'queued')}>
                  {status.running ? '● Boucle en cours' : '○ Boucle en pause'}
                </span>
                {str(status.prompt_version) ? (
                  <span className="hint" style={{ border: '1px solid rgba(255,255,255,0.12)', borderRadius: 999, padding: '1px 8px' }}>
                    Prompts {str(status.prompt_version)}{status.readonly === true ? ' · lecture seule' : ''}{num(status.db_errors_24h) > 0 ? ` · ${num(status.db_errors_24h)} erreurs DB/24h` : ''}
                  </span>
                ) : null}
                {Object.entries(counts).map(([k, v]) => (
                  <span key={k} className="hint" style={{ border: '1px solid rgba(255,255,255,0.12)', borderRadius: 999, padding: '1px 8px' }}>
                    {STATUS_FR[k] ?? k} : {num(v)}
                  </span>
                ))}
              </div>
              {usage && (
                <p className="hint" style={{ marginBottom: 8 }}>
                  <b>Usage du jour :</b> {num(usage.tokens_today)} tokens · {num(usage.calls_today)} appels
                  {Number(usage.estimated_calls) > 0 ? ` (${num(usage.estimated_calls)} estimés)` : ''}
                  {' · '}coût {Number(usage.cost_usd_today) > 0 ? `$${Number(usage.cost_usd_today).toFixed(4)}` : 'non tarifé'}
                  {usage.cost_per_validation != null ? ` · $${Number(usage.cost_per_validation).toFixed(4)}/validation` : ''}
                </p>
              )}
              {lastCycle ? (
                <p className="hint" style={{ marginBottom: 8 }}><b>Dernier cycle :</b> {str(lastCycle.summary)}</p>
              ) : (
                <p className="hint" style={{ marginBottom: 8 }}>Aucun cycle pour le moment. « Lancer un cycle » fait un premier tour complet : primaire → critique → décision → vérification.</p>
              )}
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                <button className="btn primary" disabled={busy !== ''} onClick={() => void act('start', () => api.nightEngineStart(), 'Worker de nuit démarré')}><Play size={14} /> Démarrer</button>
                <button className="btn" disabled={busy !== ''} onClick={() => void act('stop', () => api.nightEngineStop(), 'Worker de nuit arrêté')}><Square size={14} /> Arrêter</button>
                <span className="hint" style={{ display: 'inline-flex', gap: 4, alignItems: 'center' }}>
                  Workers
                  <button className="btn small" disabled={busy !== ''} onClick={() => void act('workers', () => api.nightSetWorkers(Math.max(1, workers - 1)), 'Pool ajusté')} aria-label="Moins de workers">−</button>
                  <b>{workers}</b>
                  <button className="btn small" disabled={busy !== ''} onClick={() => void act('workers', () => api.nightSetWorkers(Math.min(6, workers + 1)), 'Pool ajusté')} aria-label="Plus de workers">+</button>
                </span>
                <button className="btn" disabled={busy !== ''} onClick={() => void act('cycle', () => api.nightCycle(), 'Cycle terminé')}><Moon size={14} /> Lancer un cycle</button>
                <button className="btn" disabled={busy !== ''} onClick={() => void act('seed', () => api.nightSeed(), 'Auto-analyse amorcée')}><Zap size={14} /> Amorcer l'auto-analyse</button>
                <button className="btn" disabled={busy !== ''} onClick={() => void act('consolidate', () => api.nightConsolidate(), 'Mémoire consolidée')}><RefreshCw size={14} /> Consolider la mémoire</button>
              </div>
            </>
          )}
        </div>
      </div>

      {/* ── Pool providers : TOUS les presets enregistrés ─────────────────── */}
      <div className="panel">
        <div className="panel-head">
          <div className="panel-title">Providers IA — {providers.length} enregistrés</div>
          <span className="hint">
            {keylessCount} sans clé · clé API configurée : <b>{hasKey ? 'oui' : 'non'}</b> · le moteur essaie les uns après les autres jusqu'à réponse
          </span>
        </div>
        <div className="panel-body">
          {providers.length === 0 ? (
            <p className="hint">Pool indisponible (rebuild nécessaire ?).</p>
          ) : (
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill,minmax(215px,1fr))', gap: 8 }}>
              {providers.map((p) => {
                const used = num(p.used_today); const limit = Math.max(1, num(p.daily_limit, 200));
                const pct = Math.min(100, Math.round((used / limit) * 100));
                const cooldownS = Math.ceil(num(p.cooldown_remaining_ms) / 1000);
                const last = str(p.last_status, 'ready');
                return (
                  <div key={str(p.id)} style={{ padding: 10, borderRadius: 10, border: '1px solid rgba(255,255,255,0.09)', background: 'rgba(255,255,255,0.02)' }}>
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6 }}>
                      <b style={{ fontSize: 13 }}>{str(p.name)}</b>
                      <span style={{ ...statusStyle(last === 'ok' ? 'validated_awaiting_approval' : last === 'error' ? 'failed' : 'queued'), fontSize: 10 }}>{last}</span>
                    </div>
                    <div className="hint mono" style={{ fontSize: 10.5, margin: '2px 0' }}>{str(p.id)} · {str(p.model)}</div>
                    <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap', marginBottom: 6 }}>
                      {p.needs_key === true ? (
                        <span style={{ ...statusStyle('failed'), fontSize: 10 }}>Clé requise — ignoré sans clé</span>
                      ) : p.keyless === true ? (
                        <span style={{ ...statusStyle('validated_awaiting_approval'), fontSize: 10 }}>Sans clé</span>
                      ) : (
                        <span style={{ ...statusStyle('running'), fontSize: 10 }}>Avec clé configurée</span>
                      )}
                      {cooldownS > 0 ? <span style={{ ...statusStyle('failed'), fontSize: 10 }}>Pause {cooldownS} s</span> : null}
                    </div>
                    <div style={{ height: 5, borderRadius: 3, background: 'rgba(255,255,255,0.08)', overflow: 'hidden' }}>
                      <div style={{ width: `${pct}%`, height: '100%', background: pct > 85 ? '#f2937c' : '#6fd3b0' }} />
                    </div>
                    <div className="hint" style={{ fontSize: 10.5, marginTop: 3 }}>{used}/{limit} aujourd'hui</div>
                    <div className="hint" style={{ fontSize: 10.5 }}>
                      {(p.roles as string[] | undefined)?.join(' · ') || '—'}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      {/* ── Ajouter une tâche ─────────────────────────────────────────────── */}
      <div className="panel">
        <div className="panel-head"><div className="panel-title">Confier une tâche au worker</div></div>
        <div className="panel-body" style={{ display: 'grid', gap: 8 }}>
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
            <input className="input" style={{ flex: '1 1 220px' }} placeholder="Titre court (optionnel)" value={newTitle} onChange={(e) => setNewTitle(e.target.value)} />
            <select className="input" style={{ flex: '0 1 200px' }} value={newKind} onChange={(e) => setNewKind(e.target.value)}>
              {KINDS.map((k) => <option key={k} value={k}>{k}</option>)}
            </select>
          </div>
          <textarea className="input" rows={2} placeholder="Objectif précis pour le modèle (ex : « Vérifier les warnings cargo et proposer un résumé »)" value={newObjective} onChange={(e) => setNewObjective(e.target.value)} />
          <div>
            <button className="btn primary" disabled={!newObjective.trim() || busy !== ''} onClick={() => void addJob()}>
              <Plus size={14} /> Ajouter à la file
            </button>
          </div>
        </div>
      </div>

      {/* ── Validées : à décider ──────────────────────────────────────────── */}
      {validated.length > 0 ? (
        <div className="panel" style={{ borderColor: 'rgba(111,211,176,0.35)' }}>
          <div className="panel-head"><div className="panel-title">Validées — à vous de décider ({validatedTotal})</div></div>
          <div className="panel-body" style={{ display: 'grid', gap: 10 }}>
            {validatedTotal > validated.length && (
              <p className="hint">Aperçu limité aux {validated.length} plus récentes parmi les 80 jobs chargés — total réel : {validatedTotal}.</p>
            )}
            {validated.slice(0, 6).map((j) => (
              <div key={str(j.id)} style={{ paddingBottom: 10, borderBottom: '1px solid rgba(255,255,255,0.06)' }}>
                <b>{str(j.title)}</b> <span className="hint">· {str(j.kind)} · {str(j.provider_used, '—')}{str(j.critic_provider) ? ` → critique ${str(j.critic_provider)}` : ''} · vérification : {str(j.validation, '—')}{str(j.cycle_id) ? ` · cycle ${str(j.cycle_id).slice(0, 8)}` : ''}</span>
                {str(j.proposed_patch) ? (
                  <details style={{ marginTop: 4 }}>
                    <summary className="hint">Voir la proposition</summary>
                    <pre className="hint" style={{ whiteSpace: 'pre-wrap', maxHeight: 220, overflow: 'auto', marginTop: 4 }}>{str(j.proposed_patch).slice(0, 4000)}</pre>
                  </details>
                ) : null}
                <div style={{ display: 'flex', gap: 8, marginTop: 6 }}>
                  <button className="btn primary" onClick={() => void act('integrate', () => api.nightIntegrate(str(j.id)), 'Intégration enregistrée')}>
                    <CheckCircle2 size={14} /> Valider l'intégration
                  </button>
                  {confirmDelete === str(j.id) ? (
                    <button className="btn" disabled={busy !== ''} onClick={() => void removeJob(j)} style={{ color: '#f2937c' }}><Trash2 size={14} /> Confirmer la suppression</button>
                  ) : (
                    <button className="btn" onClick={() => setConfirmDelete(str(j.id))}><Trash2 size={14} /> Supprimer</button>
                  )}
                </div>
              </div>
            ))}
          </div>
        </div>
      ) : null}

      {/* ── File de travail ───────────────────────────────────────────────── */}
      <div className="panel">
        <div className="panel-head"><div className="panel-title">File de travail — {jobs.length} dernières chargées</div></div>
        <div className="panel-body" style={{ display: 'grid', gap: 6 }}>
          {jobs.length === 0 && <p className="hint">File vide. Démarrez le moteur ou ajoutez une tâche ci-dessus.</p>}
          {jobs.slice(0, 24).map((j) => {
            const st = str(j.status);
            const id = str(j.id);
            return (
              <div key={id} style={{ display: 'flex', gap: 8, alignItems: 'center', padding: '6px 8px', borderRadius: 8, background: 'rgba(255,255,255,0.02)' }}>
                <span style={statusStyle(st)}>{STATUS_FR[st] ?? st}</span>
                <div className="grow" style={{ minWidth: 0 }}>
                  <div className="truncate" style={{ fontWeight: 550, fontSize: 13 }}>{str(j.title)}</div>
                  <div className="hint" style={{ fontSize: 11 }}>
                    {str(j.kind)} · tentatives {num(j.attempts)}/{num(j.max_attempts)}
                    {str(j.provider_used) ? ` · ${str(j.provider_used)}` : ''}
                    {str(j.critic_provider) ? ` → ${str(j.critic_provider)}` : ''}
                    {str(j.validation) ? ` · vérif. ${str(j.validation)}` : ''}
                    {typeof j.checkpoint === 'object' && j.checkpoint?.stage ? ` · étape ${j.checkpoint.stage}` : ''}
                    {j.parent_id ? ` · enfant de ${String(j.parent_id).slice(0, 14)}…` : ''}
                  </div>
                </div>
                {(st === 'running' || st === 'queued') ? (
                  <button className="btn small" disabled={busy !== ''} onClick={() => void act('cancel', () => api.nightCancelJob(id), 'Annulation enregistrée')}>Annuler</button>
                ) : null}
                {st === 'running' ? (
                  <span className="hint">en cours…</span>
                ) : confirmDelete === id ? (
                  <button className="btn small" disabled={busy !== ''} onClick={() => void removeJob(j)} style={{ color: '#f2937c' }}><Trash2 size={12} /> Confirmer ?</button>
                ) : (
                  <button className="btn small" onClick={() => setConfirmDelete(id)} aria-label={`Supprimer ${str(j.title)}`}><Trash2 size={12} /> Supprimer</button>
                )}
              </div>
            );
          })}
        </div>
      </div>

      {/* ── Décisions (autocritique) ──────────────────────────────────────── */}
      <div className="panel">
        <div className="panel-head"><div className="panel-title">Dernières décisions — autocritique des modèles</div></div>
        <div className="panel-body" style={{ display: 'grid', gap: 6 }}>
          {decisions.length === 0 && <p className="hint">Aucune décision pour le moment. Après chaque cycle : pourquoi changer, problème réellement résolu, risques, accord entre modèles.</p>}
          {decisions.slice(0, 6).map((d) => (
            <p key={str(d.id)} className="hint">
              <b>Pourquoi :</b> {str(d.why) || '—'} · <b>Résolu :</b> {d.problem_solved ? 'oui' : 'non'} · <b>Risque :</b> {str(d.new_bugs_risk, '—')} · <b>Modèles d'accord :</b> {d.models_agree == null ? 'n/a' : d.models_agree ? 'oui' : 'non'}{str(d.perf_note) ? ` · ${str(d.perf_note)}` : ''}
            </p>
          ))}
        </div>
      </div>
    </div>
  );
}
