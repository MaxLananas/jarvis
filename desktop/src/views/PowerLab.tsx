import { useEffect, useMemo, useState } from 'react';
import Brain from 'lucide-react/dist/esm/icons/brain.js';
import Copy from 'lucide-react/dist/esm/icons/copy.js';
import Cpu from 'lucide-react/dist/esm/icons/cpu.js';
import Globe from 'lucide-react/dist/esm/icons/globe.js';
import History from 'lucide-react/dist/esm/icons/history.js';
import Moon from 'lucide-react/dist/esm/icons/moon.js';
import RefreshCw from 'lucide-react/dist/esm/icons/refresh-cw.js';
import Sparkles from 'lucide-react/dist/esm/icons/sparkles.js';
import GitBranch from 'lucide-react/dist/esm/icons/git-branch.js';
import Users from 'lucide-react/dist/esm/icons/users.js';
import ShieldCheck from 'lucide-react/dist/esm/icons/shield-check.js';
import Activity from 'lucide-react/dist/esm/icons/activity.js';
import { api, errorText, type Json } from '../lib/api';
import NightEnginePanel from '../components/NightEnginePanel';

type TabId = 'equipe' | 'ops' | 'night' | 'apis' | 'tm' | 'memory' | 'mcp' | 'proactive' | 'worktrees';

export default function PowerLab({ onToast }: { onToast: (title: string, body?: string, kind?: 'info' | 'error') => void }) {
  const [tab, setTab] = useState<TabId>('equipe');
  const [apis, setApis] = useState<Json[]>([]);
  const [apiLatency, setApiLatency] = useState<Record<string, string>>({});
  const testApi = async (a: Json) => {
    const t0 = performance.now();
    setApiLatency((p) => ({ ...p, [a.id]: '…' }));
    try {
      const res = await fetch(a.base_url);
      const dt = Math.round(performance.now() - t0);
      setApiLatency((p) => ({ ...p, [a.id]: res.status + ' · ' + dt + 'ms' }));
    } catch {
      setApiLatency((p) => ({ ...p, [a.id]: 'CORS/err' }));
    }
  };
  const [apiCat, setApiCat] = useState('');
  const [apiSearch, setApiSearch] = useState('');
  const [keylessOnly, setKeylessOnly] = useState(true);
  const [snapshots, setSnapshots] = useState<Json[]>([]);
  const [snapLabel, setSnapLabel] = useState('');
  const [memQuery, setMemQuery] = useState('');
  const [memLayer, setMemLayer] = useState('fact');
  const [memTitle, setMemTitle] = useState('');
  const [memContent, setMemContent] = useState('');
  const [memories, setMemories] = useState<Json[]>([]);
  const [mcpServers, setMcpServers] = useState<Json[]>([]);
  const [mcpName, setMcpName] = useState('');
  const [mcpTransport, setMcpTransport] = useState('stdio');
  const [mcpEndpoint, setMcpEndpoint] = useState('');
  const [suggestions, setSuggestions] = useState<Json[]>([]);
  const [repoDir, setRepoDir] = useState('C:\Users\MAXENCE\Documents\Proxtrace\Mods');
  const [worktrees, setWorktrees] = useState<Json[]>([]);
  // ── Équipe d'agents (PowerLab v2) ──
  const [teamPresets, setTeamPresets] = useState<Json>({});
  const [teamGoal, setTeamGoal] = useState('');
  const [teamPresetId, setTeamPresetId] = useState('dev-squad');
  const [teamMaxCalls, setTeamMaxCalls] = useState(24);
  const [currentRun, setCurrentRun] = useState<Json | null>(null);
  const [runsList, setRunsList] = useState<Json[]>([]);
  // ── Ops : verifier / fan-out / skills / intégrité / perf ──
  const [verifierPatch, setVerifierPatch] = useState('');
  const [verifierFull, setVerifierFull] = useState(false);
  const [verifierResult, setVerifierResult] = useState<Json | null>(null);
  const [fanoutPrompt, setFanoutPrompt] = useState('');
  const [fanoutPresets, setFanoutPresets] = useState('groq,vireonix,kilo');
  const [fanoutResult, setFanoutResult] = useState<Json[] | null>(null);
  const [skillsAll, setSkillsAll] = useState<Json[]>([]);
  const [skillVerdicts, setSkillVerdicts] = useState<Record<string, string>>({});
  const [integrity, setIntegrity] = useState<Json | null>(null);
  const [perf, setPerf] = useState<Json | null>(null);
  const [memStats, setMemStats] = useState<Json | null>(null);

  const loadApis = async () => {
    try { setApis(await api.freeApisCatalog(apiCat || undefined, keylessOnly)); }
    catch (e) { onToast('Catalogue APIs', errorText(e), 'error'); }
  };
  const loadTm = async () => {
    try { setSnapshots(await api.tmList(50)); }
    catch (e) { onToast('Time-Machine', errorText(e), 'error'); }
  };
  const loadMemory = async () => {
    try { setMemories(await api.memoryRecall(memQuery, undefined, 40)); }
    catch (e) { onToast('Mémoire', errorText(e), 'error'); }
  };
  const loadMcp = async () => {
    try { setMcpServers(await api.mcpList()); }
    catch (e) { onToast('MCP Hub', errorText(e), 'error'); }
  };
  const loadProactive = async () => {
    try { setSuggestions(await api.proactiveSuggestions(0)); }
    catch (e) { onToast('Proactif', errorText(e), 'error'); }
  };

  const loadTeamPresets = async () => { try { setTeamPresets(await api.teamPresets()); } catch (e) { onToast('Équipe', errorText(e), 'error'); } };
  const loadRuns = async () => { try { setRunsList(await api.teamRunsList(15)); } catch { /* liste silencieuse */ } };
  const loadSkills = async () => { try { const r = await api.skillsList(); setSkillsAll(Array.isArray(r?.skills) ? r.skills : []); } catch (e) { onToast('Skills', errorText(e), 'error'); } };
  const loadIntegrity = async () => { try { setIntegrity(await api.dbIntegrity()); } catch (e) { onToast('Intégrité', errorText(e), 'error'); } };
  const loadMemStats = async () => { try { setMemStats(await api.memoryStats()); } catch { /* stats optionnelles */ } };
  const launchTeam = async () => {
    if (!teamGoal.trim()) return;
    try {
      const r = await api.teamRunStart(teamGoal.trim(), teamPresetId, teamMaxCalls || null, null);
      setCurrentRun({ id: r.runId, status: 'running', preset: r.preset, goal: teamGoal.trim(), startedAt: Date.now() });
      onToast('Équipe d’agents', 'Run lancé — suivez-le en direct ci-dessous');
      void loadRuns();
    } catch (e) { onToast('Équipe d’agents', errorText(e), 'error'); }
  };
  const openRun = async (id: string) => {
    try { setCurrentRun(await api.teamRunStatus(id)); } catch (e) { onToast('Équipe', errorText(e), 'error'); }
  };

  useEffect(() => {
    if (tab === 'apis') void loadApis();
    if (tab === 'tm') void loadTm();
    if (tab === 'memory') { void loadMemory(); void loadMemStats(); }
    if (tab === 'mcp') void loadMcp();
    if (tab === 'proactive') void loadProactive();
    if (tab === 'equipe') { void loadTeamPresets(); void loadRuns(); }
    if (tab === 'ops') { void loadSkills(); void loadIntegrity(); }
  }, [tab, apiCat, keylessOnly]);

  // Suivi en direct d'un run d'équipe : toutes les 2,5 s tant qu'il tourne.
  useEffect(() => {
    if (tab !== 'equipe' || !currentRun?.id || currentRun.status !== 'running') return;
    const t = setInterval(async () => {
      try {
        const st = await api.teamRunStatus(String(currentRun.id));
        setCurrentRun(st);
        if (st.status !== 'running') {
          onToast('Équipe d’agents', st.status === 'done' ? 'Run terminé' : 'Run annulé');
          void loadRuns();
        }
      } catch { /* on réessaiera au prochain tic */ }
    }, 2500);
    return () => clearInterval(t);
  }, [tab, currentRun?.id, currentRun?.status]);

  const filteredApis = useMemo(() => {
    const q = apiSearch.trim().toLowerCase();
    if (!q) return apis;
    return apis.filter((a) =>
      String(a.name).toLowerCase().includes(q) ||
      String(a.description).toLowerCase().includes(q) ||
      String(a.category).toLowerCase().includes(q)
    );
  }, [apis, apiSearch]);

  const tabs: { id: TabId; label: string; icon: typeof Moon; desc: string }[] = [
    { id: 'equipe', label: 'Équipe d’agents', icon: Users, desc: 'Orchestrateur, Chercheur, Développeur, Scientifique, Critique, Vérificateur, Rédacteur : des sous-agents en parallèle sur un tableau noir partagé, des budgets par rôle, et chaque run tracé.' },
    { id: 'ops', label: 'Ops Lab', icon: ShieldCheck, desc: 'Verifier Lab (preuve par exécution), comparateur multi-providers, Skills Academy, intégrité de la base et mesures de performance réelles.' },
    { id: 'night', label: 'Worker de Nuit', icon: Moon, desc: 'Le vrai moteur de nuit : tous les providers enregistrés, critique croisée entre modèles, tâches supprimables, rien n\'est fusionné sans votre validation.' },
    { id: 'apis', label: 'APIs Gratuites', icon: Globe, desc: '60+ APIs vérifiées (météo, géo, finance, science, IA sans clé, dev, média).' },
    { id: 'tm', label: 'Time-Machine', icon: History, desc: 'Snapshots transactionnels de tes fichiers avec retour arrière en 1 clic.' },
    { id: 'memory', label: 'Mémoire 5 Couches', icon: Brain, desc: 'Cortex SQLite local : working, fact, note, lesson, procedure.' },
    { id: 'mcp', label: 'MCP Hub', icon: Cpu, desc: 'Branche des serveurs externes Model Context Protocol (stdio / http).' },
    { id: 'proactive', label: 'Proactif', icon: Sparkles, desc: 'Alertes intelligentes selon la charge, l heure et l état des providers.' },
    { id: 'worktrees', label: 'Worktrees', icon: GitBranch, desc: 'Branches git isolées pour faire tourner plusieurs agents en parallèle.' },
  ];

  const activeTab = tabs.find((t) => t.id === tab)!;

  return (
    <div className="view cb-page">
      <div className="cb-pagehead">
        <div>
          <h1 className="cb-pagetitle">Power Lab</h1>
          <div className="cb-pagesub">{activeTab.desc}</div>
        </div>
        <div className="cb-pageactions" style={{ flexWrap: 'wrap' }}>
          {tabs.map((t) => {
            const Icon = t.icon;
            return (
              <button key={t.id} className={tab === t.id ? 'btn primary' : 'btn'} onClick={() => setTab(t.id)}>
                <Icon size={13} /> {t.label}
              </button>
            );
          })}
        </div>
      </div>

      {tab === 'equipe' && (
        <div style={{ display: 'grid', gap: 14 }}>
          <div className="panel">
            <div className="panel-head"><div className="panel-title"><Users size={14} /> Roster — les 7 rôles</div></div>
            <div className="panel-body" style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
              {((teamPresets?.roles as Json[] | undefined) ?? []).map((r) => (
                <span key={r.id} className="chip" style={{ fontSize: 12 }}>{r.label}</span>
              ))}
              {((teamPresets?.roles as Json[] | undefined) ?? []).length === 0 ? <span className="hint">Chargement du roster…</span> : null}
            </div>
          </div>
          <div className="panel">
            <div className="panel-head"><div className="panel-title">Lancer un run d'équipe</div></div>
            <div className="panel-body" style={{ display: 'grid', gap: 10 }}>
              <textarea className="input" rows={3} value={teamGoal} onChange={(e) => setTeamGoal(e.target.value)} placeholder="Objectif confié à l'équipe (ex : auditer la sécurité du moteur de nuit et proposer un patch testé)…" />
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
                <select className="input" value={teamPresetId} onChange={(e) => setTeamPresetId(e.target.value)}>
                  {((teamPresets?.presets as Json[] | undefined) ?? []).map((p) => (<option key={p.id} value={p.id}>{p.label}</option>))}
                </select>
                <label className="hint">Budget d'appels <input className="input" type="number" min={1} max={40} style={{ width: 72 }} value={teamMaxCalls} onChange={(e) => setTeamMaxCalls(Number(e.target.value) || 24)} /></label>
                <button className="btn primary" disabled={!teamGoal.trim()} onClick={() => void launchTeam()}><Users size={13} /> Lancer l'équipe</button>
                {currentRun?.status === 'running' ? (<button className="btn" onClick={async () => { try { await api.teamCancel(String(currentRun.id)); onToast('Équipe', 'Annulation demandée'); } catch (e2) { onToast('Équipe', errorText(e2), 'error'); } }}>Annuler le run</button>) : null}
              </div>
              <span className="hint">L'orchestrateur découpe, les sous-agents travaillent en parallèle, le critique relit, le vérificateur contrôle. Aucun run ne dépasse son budget d'appels.</span>
            </div>
          </div>
          {currentRun ? (
            <div className="panel">
              <div className="panel-head">
                <div className="panel-title">Run {String(currentRun.preset ?? '')} — {String(currentRun.status ?? '')}{currentRun.calls != null ? ` · ${currentRun.calls} appels` : ''}</div>
                <button className="btn" onClick={() => void openRun(String(currentRun.id))}><RefreshCw size={13} /> Rafraîchir</button>
              </div>
              <div className="panel-body" style={{ display: 'grid', gap: 8 }}>
                <div className="hint" style={{ whiteSpace: 'pre-wrap' }}>{String(currentRun.goal ?? '')}</div>
                {Array.isArray(currentRun.trace) && currentRun.trace.length > 0 ? (
                  <div style={{ display: 'grid', gap: 2 }}>
                    {(currentRun.trace as Json[]).map((tr, i) => (
                      <div key={i} className="hint">· [{tr.phase}] {tr.role} — {tr.ok ? 'ok' : 'échec'} · {tr.ms} ms · {tr.chars} car.</div>
                    ))}
                  </div>
                ) : null}
                {currentRun.result?.final ? (
                  <>
                    {currentRun.result?.criticDisagrees ? <div className="hint" style={{ color: '#f0b429' }}>⚠️ Le critique est en désaccord avec les contributions.</div> : null}
                    <div style={{ whiteSpace: 'pre-wrap', fontSize: 13 }}>{String(currentRun.result.final)}</div>
                  </>
                ) : currentRun.status === 'running' ? <span className="hint">L'équipe travaille… les traces s'ajoutent au fil de l'eau.</span> : null}
                {Array.isArray(currentRun.result?.subs) && currentRun.result.subs.length > 0 ? (
                  <div style={{ display: 'grid', gap: 6 }}>
                    {(currentRun.result.subs as Json[]).map((s, i) => (
                      <details key={i}>
                        <summary className="hint" style={{ cursor: 'pointer' }}>{s.role} — {String(s.task ?? '').slice(0, 90)}{s.error ? ' (échec)' : ''}</summary>
                        <pre className="hint" style={{ whiteSpace: 'pre-wrap', marginTop: 4 }}>{String(s.answer ?? s.error ?? '')}</pre>
                      </details>
                    ))}
                  </div>
                ) : null}
              </div>
            </div>
          ) : null}
          <div className="panel">
            <div className="panel-head"><div className="panel-title">Runs récents</div><button className="btn" onClick={() => void loadRuns()}>Rafraîchir</button></div>
            <div className="panel-body" style={{ display: 'grid', gap: 6 }}>
              {runsList.length === 0 ? <span className="hint">Aucun run pour le moment.</span> : null}
              {runsList.map((r) => (
                <button key={r.id} className="btn" style={{ justifyContent: 'flex-start', textAlign: 'left' }} onClick={() => void openRun(String(r.id))}>
                  <span className="truncate">{r.preset} · {r.status} · {r.calls} appels — {String(r.preview ?? r.goal ?? '').slice(0, 110)}</span>
                </button>
              ))}
            </div>
          </div>
        </div>
      )}

      {tab === 'ops' && (
        <div style={{ display: 'grid', gap: 14 }}>
          <div className="panel">
            <div className="panel-head"><div className="panel-title"><ShieldCheck size={14} /> Verifier Lab — preuve par exécution</div></div>
            <div className="panel-body" style={{ display: 'grid', gap: 10 }}>
              <textarea className="input" rows={5} value={verifierPatch} onChange={(e) => setVerifierPatch(e.target.value)} placeholder="Patch unifié (diff --git …) appliqué dans un worktree jetable, puis cargo check (+ suite complète si cochée)…" style={{ fontFamily: 'monospace', fontSize: 12 }} />
              <div style={{ display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap' }}>
                <label className="hint" style={{ display: 'flex', gap: 6, alignItems: 'center' }}><input type="checkbox" checked={verifierFull} onChange={(e) => setVerifierFull(e.target.checked)} /> Suite complète (cargo test --lib)</label>
                <button className="btn primary" disabled={!verifierPatch.trim()} onClick={async () => { try { setVerifierResult(await api.verifierRun(verifierPatch, verifierFull)); } catch (e) { onToast('Verifier Lab', errorText(e), 'error'); } }}>Vérifier dans un worktree</button>
                <span className="hint">L'arbre stable n'est jamais touché ; le log complet est archivé dans worktrees/verifier-…log</span>
              </div>
              {verifierResult ? (<div style={{ display: 'grid', gap: 4 }}>
                <div><b>{verifierResult.passed ? 'PASS' : 'FAIL'}</b> <span className="hint">· patch appliqué : {String(verifierResult.patchApplied)} · log : {String(verifierResult.logPath)}</span></div>
                {((verifierResult.steps as Json[] | undefined) ?? []).map((s, i) => (
                  <details key={i}><summary className="hint" style={{ cursor: 'pointer' }}>{s.name} — {s.ok ? 'ok' : 'ÉCHEC'} · {s.ms} ms</summary><pre className="hint" style={{ whiteSpace: 'pre-wrap' }}>{String(s.tail ?? '')}</pre></details>
                ))}
              </div>) : null}
            </div>
          </div>
          <div className="panel">
            <div className="panel-head"><div className="panel-title">Comparateur multi-providers (fan-out)</div></div>
            <div className="panel-body" style={{ display: 'grid', gap: 10 }}>
              <input className="input" value={fanoutPrompt} onChange={(e) => setFanoutPrompt(e.target.value)} placeholder="La même question posée à plusieurs providers en parallèle…" />
              <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
                <input className="input" style={{ width: 280 }} value={fanoutPresets} onChange={(e) => setFanoutPresets(e.target.value)} placeholder="presets séparés par virgules" />
                <button className="btn primary" disabled={!fanoutPrompt.trim()} onClick={async () => { setFanoutResult(null); try { const r = await api.fanoutCompare(fanoutPrompt.trim(), fanoutPresets.split(',').map((s) => s.trim()).filter(Boolean)); setFanoutResult(Array.isArray(r?.results) ? r.results : []); } catch (e) { onToast('Fan-out', errorText(e), 'error'); } }}>Comparer</button>
              </div>
              {fanoutResult ? (<div className="grid-2">{fanoutResult.map((c, i) => (
                <div key={i} className="panel"><div className="panel-head"><div className="panel-title">{c.preset} · {String(c.model ?? '—')}</div><span className="hint">{c.ms} ms</span></div>
                <div className="panel-body" style={{ whiteSpace: 'pre-wrap', fontSize: 12, maxHeight: 280, overflowY: 'auto', color: c.error ? '#f2937c' : undefined }}>{c.error ? String(c.error) : String(c.answer ?? '')}</div></div>
              ))}</div>) : null}
            </div>
          </div>
          <div className="grid-2">
            <div className="panel">
              <div className="panel-head"><div className="panel-title">Skills Academy</div><button className="btn" onClick={async () => { try { const r = await api.skillSeedStarters(); onToast('Skills Academy', `${r.added} skill(s) de départ installée(s)`); void loadSkills(); } catch (e) { onToast('Skills', errorText(e), 'error'); } }}>Installer les 5 skills de départ</button></div>
              <div className="panel-body" style={{ display: 'grid', gap: 6 }}>
                {skillsAll.length === 0 ? <span className="hint">Aucune skill installée. Le pack de départ ci-dessus se seed en un clic.</span> : null}
                {skillsAll.map((s) => (
                  <div key={s.name} style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                    <div className="grow" style={{ minWidth: 0 }}><div className="truncate" style={{ fontSize: 13 }}>{s.title}</div><div className="hint truncate">{s.name} · {s.when}</div></div>
                    <span className="hint">{skillVerdicts[s.name] ?? ''}</span>
                    <button className="btn small" onClick={async () => { try { const v = await api.skillTest(String(s.name)); setSkillVerdicts((p) => ({ ...p, [s.name]: v.ok ? '✓ saine' : '✗ ' + String(v.error ?? 'échec les checks') })); } catch (e) { onToast('Skill test', errorText(e), 'error'); } }}>Tester</button>
                  </div>
                ))}
              </div>
            </div>
            <div className="panel">
              <div className="panel-head"><div className="panel-title"><Activity size={14} /> Intégrité & performance mesurée</div></div>
              <div className="panel-body" style={{ display: 'grid', gap: 10 }}>
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                  <button className="btn" onClick={() => void loadIntegrity()}>Rapport d'intégrité</button>
                  <button className="btn" onClick={async () => { try { const r = await api.dbBackup(); onToast('Sauvegarde', `${r.path} (${r.bytes} o)`); } catch (e) { onToast('Sauvegarde', errorText(e), 'error'); } }}>Sauvegarder la base</button>
                  <button className="btn" onClick={async () => { try { const r = await api.dbRepair(); onToast('Réparation', `${r.deletedLinks} lien(s), ${r.deletedDecisions} décision(s) orpheline(s) supprimée(s)`); void loadIntegrity(); } catch (e) { onToast('Réparation', errorText(e), 'error'); } }}>Réparer les orphelins</button>
                  <button className="btn" onClick={async () => { try { setPerf(await api.perfReport()); } catch (e) { onToast('Perf', errorText(e), 'error'); } }}>Mesurer (perf)</button>
                </div>
                {integrity ? <pre className="hint" style={{ whiteSpace: 'pre-wrap', margin: 0 }}>{JSON.stringify(integrity, null, 1)}</pre> : <span className="hint">Intégrité des pages, violations FK, orphelins par table, version de schéma.</span>}
                {perf ? <pre className="hint" style={{ whiteSpace: 'pre-wrap', margin: 0 }}>{JSON.stringify(perf, null, 1)}</pre> : null}
                {memStats ? <div className="hint">Mémoire — par couche : {JSON.stringify(memStats.byLayer)} · archivés : {String(memStats.archived)}</div> : null}
              </div>
            </div>
          </div>
        </div>
      )}

      {tab === 'night' && (
        <NightEnginePanel onToast={onToast} />
      )}

      {tab === 'apis' && (
        <div style={{ display: 'grid', gap: 14 }}>
          <div className="panel">
            <div className="panel-body" style={{ display: 'flex', gap: 10, flexWrap: 'wrap', alignItems: 'center' }}>
              <input className="input" style={{ flex: 1, minWidth: 200 }} value={apiSearch} onChange={(e) => setApiSearch(e.target.value)} placeholder="Rechercher une API (météo, crypto, wikipedia, IA...)..." />
              <select className="input" value={apiCat} onChange={(e) => setApiCat(e.target.value)}>
                <option value="">Toutes catégories</option>
                <option value="ai">IA Gratuite</option>
                <option value="weather">Météo</option>
                <option value="geo">Géo / Adresses</option>
                <option value="finance">Finance / Crypto</option>
                <option value="knowledge">Savoir</option>
                <option value="science">Science & Espace</option>
                <option value="language">Langues</option>
                <option value="news">News</option>
                <option value="dev">Dev</option>
                <option value="utility">Utilitaires</option>
                <option value="media">Média & Fun</option>
              </select>
              <label style={{ display: 'flex', gap: 6, alignItems: 'center', fontSize: 13 }}>
                <input type="checkbox" checked={keylessOnly} onChange={(e) => setKeylessOnly(e.target.checked)} /> Sans clé uniquement
              </label>
              <span className="hint">{filteredApis.length} affichées</span>
            </div>
          </div>
          <div className="grid-2">
            {filteredApis.map((a) => (
              <div key={a.id} className="panel">
                <div className="panel-head">
                  <div className="panel-title">{a.name}</div>
                  <div style={{ display: 'flex', gap: 6 }}><button className="btn" onClick={() => void testApi(a)}>{apiLatency[a.id] ?? 'Tester'}</button><button className="btn" onClick={() => { void navigator.clipboard.writeText(a.base_url); onToast('URL copiée', a.name); }}><Copy size={12} /> Copier</button></div>
                </div>
                <div className="panel-body" style={{ display: 'grid', gap: 4 }}>
                  <div style={{ fontSize: 13 }}>{a.description}</div>
                  <div className="hint">{a.category} · {a.requires_key ? 'clé gratuite' : 'SANS CLÉ'} · {a.rate_limit}</div>
                  <div className="hint" style={{ wordBreak: 'break-all' }}>{a.base_url}</div>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {tab === 'tm' && (
        <div className="panel">
          <div className="panel-head"><div className="panel-title">Snapshots & Rollback</div></div>
          <div className="panel-body" style={{ display: 'grid', gap: 10 }}>
            <div style={{ display: 'flex', gap: 8 }}>
              <input className="input" value={snapLabel} onChange={(e) => setSnapLabel(e.target.value)} placeholder="Nom du snapshot (ex: avant refactor)..." />
              <button className="btn primary" onClick={async () => {
                if (!snapLabel.trim()) return;
                await api.tmCreate(snapLabel.trim(), 'manual');
                setSnapLabel('');
                onToast('Time-Machine', 'Snapshot créé');
                void loadTm();
              }}>Créer</button>
            </div>
            {snapshots.length === 0 ? <div className="hint">Aucun snapshot enregistré.</div> : null}
            {snapshots.map((s) => (
              <div key={s.id} style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: 10, borderRadius: 8, border: '1px solid var(--border, rgba(255,255,255,0.08))' }}>
                <div><strong>{s.label}</strong> <span className="hint">({s.file_count} fichier(s)){s.rolled_back ? ' · restauré' : ''}</span></div>
                <button className="btn" onClick={async () => { const n = await api.tmRollback(s.id); onToast('Time-Machine', n + ' fichier(s) restauré(s)'); void loadTm(); }}>Rollback</button>
              </div>
            ))}
          </div>
        </div>
      )}

      {tab === 'memory' && (
        <div className="panel">
          <div className="panel-head"><div className="panel-title">Mémoire locale SQLite (5 couches)</div></div>
          <div className="panel-body" style={{ display: 'grid', gap: 10 }}>
            <div style={{ display: 'flex', gap: 8 }}>
              <select className="input" value={memLayer} onChange={(e) => setMemLayer(e.target.value)}>
                <option value="working">working</option>
                <option value="fact">fact</option>
                <option value="note">note</option>
                <option value="lesson">lesson</option>
                <option value="procedure">procedure</option>
              </select>
              <input className="input" value={memTitle} onChange={(e) => setMemTitle(e.target.value)} placeholder="Titre" />
            </div>
            <input className="input" value={memContent} onChange={(e) => setMemContent(e.target.value)} placeholder="Contenu à mémoriser…" />
            <div style={{ display: 'flex', gap: 8 }}>
              <button className="btn primary" onClick={async () => {
                if (!memTitle.trim() || !memContent.trim()) return;
                await api.memoryRemember(memLayer, memTitle.trim(), memContent.trim(), [], 7);
                setMemTitle(''); setMemContent('');
                onToast('Mémoire', 'Enregistré');
                void loadMemory();
              }}>Mémoriser</button>
              <input className="input" value={memQuery} onChange={(e) => setMemQuery(e.target.value)} placeholder="Rechercher…" />
              <button className="btn" onClick={() => void loadMemory()}>Chercher</button>
              <button className="btn" onClick={async () => { try { const r = await api.memoryConsolidate(); onToast('Mémoire v2', `fusionnés ${r.merged} · archivés ${r.archived} · promus ${r.promoted}`); void loadMemStats(); void loadMemory(); } catch (e) { onToast('Mémoire', errorText(e), 'error'); } }}>Consolider (v2)</button>
            </div>
            {memStats ? <div className="hint">Par couche : {JSON.stringify(memStats.byLayer)} · archivés : {String(memStats.archived)} · plus consultés : {((memStats.topAccessed as Json[] | undefined) ?? []).map((x) => `${x.title} (${x.access})`).join(', ')}</div> : null}
            {memories.map((m) => (
              <div key={m.id} style={{ padding: 10, borderRadius: 8, border: '1px solid var(--border, rgba(255,255,255,0.08))' }}>
                <strong>[{m.layer}] {m.title}</strong>
                <div className="hint">{m.content}</div>
              </div>
            ))}
          </div>
        </div>
      )}

      {tab === 'mcp' && (
        <div className="panel">
          <div className="panel-head"><div className="panel-title">Serveurs MCP enregistrés</div></div>
          <div className="panel-body" style={{ display: 'grid', gap: 10 }}>
            <div style={{ display: 'flex', gap: 8 }}>
              <input className="input" value={mcpName} onChange={(e) => setMcpName(e.target.value)} placeholder="Nom" />
              <select className="input" value={mcpTransport} onChange={(e) => setMcpTransport(e.target.value)}>
                <option value="stdio">stdio</option>
                <option value="http">http</option>
              </select>
              <input className="input" value={mcpEndpoint} onChange={(e) => setMcpEndpoint(e.target.value)} placeholder="Commande ou URL" />
              <button className="btn primary" onClick={async () => {
                if (!mcpName.trim() || !mcpEndpoint.trim()) return;
                await api.mcpRegister(mcpName.trim(), mcpTransport, mcpEndpoint.trim());
                setMcpName(''); setMcpEndpoint('');
                onToast('MCP Hub', 'Serveur enregistré');
                void loadMcp();
              }}>Ajouter</button>
            </div>
            {mcpServers.map((s) => (
              <div key={s.id} style={{ padding: 10, borderRadius: 8, border: '1px solid var(--border, rgba(255,255,255,0.08))' }}>
                <strong>{s.name}</strong> <span className="hint">({s.transport}) — {s.endpoint_or_cmd}</span>
              </div>
            ))}
          </div>
        </div>
      )}

      {tab === 'proactive' && (
        <div className="panel">
          <div className="panel-head">
            <div className="panel-title">Suggestions proactives</div>
            <button className="btn" onClick={() => void loadProactive()}><RefreshCw size={13} /> Rafraîchir</button>
          </div>
          <div className="panel-body" style={{ display: 'grid', gap: 8 }}>
            {suggestions.length === 0 ? <div className="hint">Tout est calme pour le moment.</div> : null}
            {suggestions.map((s) => (
              <div key={s.id} style={{ padding: 10, borderRadius: 8, border: '1px solid var(--border, rgba(255,255,255,0.08))' }}>
                <strong>[{s.severity}] {s.title}</strong>
                <div className="hint">{s.detail} — Action : {s.suggested_action}</div>
              </div>
            ))}
          </div>
        </div>
      )}

      {tab === 'worktrees' && (
        <div className="panel">
          <div className="panel-head"><div className="panel-title">Git Worktrees isolés</div></div>
          <div className="panel-body" style={{ display: 'grid', gap: 10 }}>
            <div style={{ display: 'flex', gap: 8 }}>
              <input className="input" value={repoDir} onChange={(e) => setRepoDir(e.target.value)} />
              <button className="btn primary" onClick={async () => {
                try { setWorktrees(await api.worktreesList(repoDir)); }
                catch (e) { onToast('Worktrees', errorText(e), 'error'); }
              }}>Lister</button>
            </div>
            {worktrees.map((w) => (
              <div key={w.path} style={{ padding: 10, borderRadius: 8, border: '1px solid var(--border, rgba(255,255,255,0.08))' }}>
                <strong>{w.branch || '(detached)'}</strong>
                <div className="hint">{w.path} · {w.head}</div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
