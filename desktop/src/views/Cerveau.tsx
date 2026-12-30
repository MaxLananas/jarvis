import { useEffect, useState } from 'react';
import Activity from 'lucide-react/dist/esm/icons/activity.js';
import Brain from 'lucide-react/dist/esm/icons/brain.js';
import Moon from 'lucide-react/dist/esm/icons/moon.js';
import Network from 'lucide-react/dist/esm/icons/network.js';
import RefreshCw from 'lucide-react/dist/esm/icons/refresh-cw.js';
import Search from 'lucide-react/dist/esm/icons/search.js';
import Target from 'lucide-react/dist/esm/icons/target.js';
import Trash2 from 'lucide-react/dist/esm/icons/trash-2.js';
import User from 'lucide-react/dist/esm/icons/user.js';
import Zap from 'lucide-react/dist/esm/icons/zap.js';
import { api, errorText, type Json } from '../lib/api';
import NightEnginePanel from '../components/NightEnginePanel';

type Props = { onToast: (title: string, body?: string) => void };

const str = (v: unknown, fallback = ''): string =>
  typeof v === 'string' ? v : v == null ? fallback : String(v);
const num = (v: unknown, fallback = 0): number =>
  typeof v === 'number' ? v : Number(v) || fallback;

export default function Cerveau({ onToast }: Props) {
  const [counts, setCounts] = useState<Json | null>(null);
  const [memStats, setMemStats] = useState<Json | null>(null);
  const [briefings, setBriefings] = useState<Json[]>([]);
  const [entities, setEntities] = useState<Json[]>([]);
  const [routines, setRoutines] = useState<Json[]>([]);
  const [signals, setSignals] = useState<Json[]>([]);
  const [triggers, setTriggers] = useState<Json[]>([]);
  const [dreams, setDreams] = useState<Json[]>([]);
  const [cycles, setCycles] = useState<Json[]>([]);
  const [profileFacts, setProfileFacts] = useState<Json[]>([]);
  const [loading, setLoading] = useState(true);
  const [newRoutine, setNewRoutine] = useState('');
  const [newEntity, setNewEntity] = useState('');
  const [graphFocus, setGraphFocus] = useState('');
  const [graphView, setGraphView] = useState<Json | null>(null);
  const [graphErr, setGraphErr] = useState('');
  const [pathA, setPathA] = useState('');
  const [pathB, setPathB] = useState('');
  const [pathView, setPathView] = useState<Json | null>(null);
  const [perception, setPerception] = useState('');
  const [searchQ, setSearchQ] = useState('');
  const [searchHits, setSearchHits] = useState<Json | null>(null);
  const [searchBusy, setSearchBusy] = useState(false);
  const [memMetrics, setMemMetrics] = useState<Json | null>(null);

  const refresh = async () => {
    setLoading(true);
    try {
      const [c, b, e, r, s, t, d, cy, pf, ms, mm] = await Promise.all([
        api.cortexCounts().catch(() => null),
        api.cortexLatest('synthesis').catch(() => []),
        api.graphEntities().catch(() => []),
        api.routinesList(false).catch(() => []),
        api.senseLatest().catch(() => []),
        api.senseTriggers().catch(() => []),
        api.dreamJournal().catch(() => []),
        api.agentloopHistory().catch(() => []),
        api.profileList().catch(() => [] as Json[]),
        api.memoryStats().catch(() => null),
        api.memoryMetrics().catch(() => null),
      ]);
      setCounts(c);
      setBriefings(b);
      setEntities(e);
      setRoutines(r);
      setSignals(s);
      setTriggers(t);
      setDreams(d);
      setCycles(cy);
      setProfileFacts(pf);
      setMemStats(ms);
      setMemMetrics(mm);
    } finally {
      setLoading(false);
    }
  };

  const runSearch = async () => {
    const query = searchQ.trim();
    if (!query) return;
    setSearchBusy(true);
    try {
      setSearchHits(await api.globalSearch(query));
    } catch (e) {
      onToast('Recherche impossible', errorText(e));
    } finally {
      setSearchBusy(false);
    }
  };

  const downloadJson = (name: string, data: Json) => {
    const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = name;
    a.click();
    URL.revokeObjectURL(url);
  };

  useEffect(() => {
    void refresh();
  }, []);

  const makeBriefing = async (kind: string) => {
    try {
      const title = kind === 'morning' ? 'Briefing du matin' : kind === 'evening' ? 'Bilan du soir' : 'Synthèse du Cerveau';
      await api.cortexBriefing(kind, title);
      onToast('Synthèse générée', title);
      await refresh();
    } catch (e) {
      onToast('Erreur', errorText(e));
    }
  };

  const createRoutine = async () => {
    if (!newRoutine.trim()) return;
    try {
      await api.routinesCreate(newRoutine.trim(), '', []);
      setNewRoutine('');
      onToast('Routine créée', newRoutine);
      await refresh();
    } catch (e) {
      onToast('Erreur', errorText(e));
    }
  };

  const focusEntity = async (name: string) => {
    setGraphFocus(name);
    setGraphErr('');
    try {
      setGraphView(await api.graphExpand(name, 2));
    } catch (e) {
      setGraphErr(errorText(e));
      setGraphView(null);
    }
  };

  const findPath = async () => {
    if (!pathA.trim() || !pathB.trim()) return;
    setGraphErr('');
    try {
      setPathView(await api.graphPath(pathA.trim(), pathB.trim()));
    } catch (e) {
      setGraphErr(errorText(e));
      setPathView(null);
    }
  };

  const addEntity = async () => {
    if (!newEntity.trim()) return;
    try {
      await api.graphAddEntity(newEntity.trim(), 'concept', '');
      setNewEntity('');
      onToast('Entité ajoutée', newEntity);
      await refresh();
    } catch (e) {
      onToast('Erreur', errorText(e));
    }
  };

  const runDream = async () => {
    try {
      const day = new Date().toISOString().slice(0, 10);
      const d = await api.dreamRun(day);
      onToast('Rêve terminé', `${num(d.facts_extracted)} faits · ${num(d.graph_updates)} entités`);
      await refresh();
    } catch (e) {
      onToast('Erreur', errorText(e));
    }
  };

  const runCycle = async () => {
    if (!perception.trim()) return;
    try {
      const c = await api.agentloopRun(perception.trim());
      onToast(c.lesson_learned ? 'Cycle + leçon apprise' : 'Cycle terminé', str(c.reflection));
      setPerception('');
      await refresh();
    } catch (e) {
      onToast('Erreur', errorText(e));
    }
  };

  const evaluateTriggers = async () => {
    try {
      const fired = await api.senseEvaluate();
      onToast('Déclencheurs évalués', `${fired.length} déclenché(s)`);
      await refresh();
    } catch (e) {
      onToast('Erreur', errorText(e));
    }
  };

  const seedProfile = async () => {
    try {
      const r = await api.profileSeed();
      onToast('Profil importé dans la mémoire', `${num(r.inserted)} nouveau(x) fait(s) · ${num(r.total_profile_facts)} au total`);
      await refresh();
    } catch (e) {
      onToast('Erreur', errorText(e));
    }
  };

  const deleteFact = async (fact: Json) => {
    try {
      await api.profileDelete(str(fact.id));
      onToast('Fait supprimé de la mémoire', str(fact.text).slice(0, 80));
      await refresh();
    } catch (e) {
      onToast('Erreur', errorText(e));
    }
  };

  return (
    <div className="view cb-page">

      <div className="panel" style={{ marginBottom: 14 }}>
        <div className="panel-head">
          <div className="panel-title"><Search size={14} /> Recherche globale — mémoire, notes, dépôt</div>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <button className="btn" onClick={async () => { try { downloadJson('jarvis-memoire.json', await api.exportMemory()); onToast('Export mémoire', 'Fichier JSON téléchargé.'); } catch (e) { onToast('Export impossible', errorText(e)); } }}>Exporter la mémoire</button>
            <button className="btn" onClick={async () => { try { downloadJson('jarvis-graphe.json', await api.exportGraph()); onToast('Export graphe', 'Fichier JSON téléchargé.'); } catch (e) { onToast('Export impossible', errorText(e)); } }}>Exporter le graphe</button>
          </div>
        </div>
        <div className="panel-body">
          <div style={{ display: 'flex', gap: 8 }}>
            <input className="input" style={{ flex: 1 }} placeholder="Chercher partout : un souvenir, une note, une PR, un commit…" value={searchQ} onChange={(e) => setSearchQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') void runSearch(); }} />
            <button className="btn" onClick={() => void runSearch()} disabled={searchBusy}>{searchBusy ? 'Recherche…' : 'Chercher'}</button>
          </div>
          {searchHits && (
            <div style={{ marginTop: 10, display: 'grid', gap: 8 }}>
              {((searchHits.memory as Json[] | undefined) ?? []).length > 0 && (
                <div>
                  <div className="hint"><b>Mémoire</b> — score · origine de la trouvaille</div>
                  {((searchHits.memory as Json[]) ?? []).map((m, i) => (
                    <div key={i} style={{ fontSize: 13 }}><b>{str(m.title)}</b> <span className="hint">· {num(m.score).toFixed(2)} · via {str(m.via, '?')}</span></div>
                  ))}
                </div>
              )}
              {((searchHits.notes as Json[] | undefined) ?? []).length > 0 && (
                <div>
                  <div className="hint"><b>Notes</b></div>
                  {((searchHits.notes as Json[]) ?? []).map((n, i) => (
                    <div key={i} style={{ fontSize: 13 }}><b>{str(n.title)}</b>{str(n.excerpt) ? <span className="hint"> · {str(n.excerpt).slice(0, 90)}</span> : null}</div>
                  ))}
                </div>
              )}
              {((searchHits.issues as Json[] | undefined) ?? []).length > 0 && (
                <div>
                  <div className="hint"><b>Issues du dépôt</b></div>
                  {((searchHits.issues as Json[]) ?? []).map((n, i) => (
                    <div key={i} style={{ fontSize: 13 }}>#{num(n.number)} <b>{str(n.title)}</b> <span className="hint">· {str(n.state)}</span></div>
                  ))}
                </div>
              )}
              {((searchHits.prs as Json[] | undefined) ?? []).length > 0 && (
                <div>
                  <div className="hint"><b>Pull requests</b></div>
                  {((searchHits.prs as Json[]) ?? []).map((n, i) => (
                    <div key={i} style={{ fontSize: 13 }}>#{num(n.number)} <b>{str(n.title)}</b> <span className="hint">· {str(n.state)}</span></div>
                  ))}
                </div>
              )}
              {((searchHits.commits as Json[] | undefined) ?? []).length > 0 && (
                <div>
                  <div className="hint"><b>Commits</b></div>
                  {((searchHits.commits as Json[]) ?? []).map((n, i) => (
                    <div key={i} style={{ fontSize: 13 }}><span className="hint">{str(n.hash).slice(0, 8)}</span> {str(n.subject)}</div>
                  ))}
                </div>
              )}
              {(((searchHits.memory as Json[] | undefined) ?? []).length
                + ((searchHits.notes as Json[] | undefined) ?? []).length
                + ((searchHits.issues as Json[] | undefined) ?? []).length
                + ((searchHits.prs as Json[] | undefined) ?? []).length
                + ((searchHits.commits as Json[] | undefined) ?? []).length) === 0 && (
                <p className="hint">Aucun résultat pour cette recherche.</p>
              )}
            </div>
          )}
        </div>
      </div>
      <div className="panel" style={{ marginBottom: 14 }}>
        <div className="panel-head">
          <div className="panel-title"><Brain size={14} /> Mémoire v2 — consolidation vivante</div>
          <button className="btn" onClick={async () => { try { const r = await api.memoryConsolidate(); onToast('Mémoire consolidée', `fusionnés ${r.merged} · archivés ${r.archived} · promus ${r.promoted} · total ${r.total}`); await refresh(); } catch (e) { onToast('Mémoire', errorText(e)); } }}>Consolider maintenant</button>
        </div>
        <div className="panel-body">
          <span className="hint">
            {memStats ? <>Par couche : {JSON.stringify(memStats.byLayer)} · archivés : {String(memStats.archived)} · plus consultés : {((memStats.topAccessed as Json[] | undefined) ?? []).map((x) => `${x.title} (${x.access})`).join(', ')}</> : 'Chargement des métriques mémoire…'}
          </span>
          {memMetrics && (
            <span className="hint" style={{ display: 'block', marginTop: 4 }}>
              Rappel mémoire : {num(memMetrics.calls)} appels · {Math.round(num(memMetrics.zero_rate) * 100)} % sans résultat · {Math.round(num(memMetrics.avg_ms))} ms en moyenne
              {memMetrics.last_consolidation ? ` · dernière consolidation : ${str(JSON.stringify(memMetrics.last_consolidation)).slice(0, 160)}` : ''}
            </span>
          )}
        </div>
      </div>      <div className="cb-pagehead">
        <div>
          <h1 className="cb-pagetitle">Cerveau</h1>
          <p className="cb-pagesub">
            Tout ce que Jarvis sait, surveille et améliore seul — rangé en blocs, du plus utile au plus discret.
            Commencez par le <b>bloc 1</b> : c'est là que la nuit se joue.
          </p>
        </div>
        <div className="cb-pageactions">
          <button className="btn" onClick={() => void makeBriefing('morning')}><Zap size={14} /> Briefing matin</button>
          <button className="btn" onClick={() => void makeBriefing('evening')}><Moon size={14} /> Bilan soir</button>
          <button className="btn" onClick={() => void refresh()}><RefreshCw size={14} /> Actualiser</button>
        </div>
      </div>

      {counts ? (
        <div className="cb-kpis">
          {[['Tâches ouvertes', counts.tasks_open, 'partout dans Jarvis'], ['Mémoires', counts.memories, 'faits et souvenirs'], ['Notes', counts.notes, 'dans vos notes'], ['Briefings', briefings.length, 'synthèses générées']].map(([label, value, sub]) => (
            <div key={String(label)} className="cb-kpi">
              <div className="cb-kpi-label">{label}</div>
              <div className="cb-kpi-value">{num(value)}</div>
              <div className="cb-kpi-sub">{sub}</div>
            </div>
          ))}
        </div>
      ) : null}
      {loading && <p className="hint">Chargement du Cerveau…</p>}

      <div className="cb-cols"><div className="cb-colmain">
      {/* ── Bloc 1 : le worker de nuit ─────────────────────────────────────── */}
      <h2 className="cb-sect">1 · Worker de nuit</h2>
      <p className="hint" style={{ marginBottom: 10 }}>
        Pendant votre absence, Jarvis examine son propre code, cherche des bugs, confronte plusieurs modèles IA
        (chacun sur un provider différent), vérifie chaque proposition dans un espace isolé et ne fusionne
        <b> jamais rien sans votre validation</b>. Si Jarvis redémarre, le travail reprend là où il s'était arrêté.
      </p>
      <NightEnginePanel onToast={(t, b) => onToast(t, b)} />

      {/* ── Bloc 3 : routines + graphe ─────────────────────────────────────── */}
      <h2 className="cb-sect">3 · Objectifs et connaissances</h2>
      <div className="grid-2">
        <div className="panel">
          <div className="panel-head"><Target size={14} /> Routines long-terme</div>
          <div className="panel-body">
            <p className="hint" style={{ marginBottom: 8 }}>Vos objectifs qui durent des semaines : Jarvis les suit et y rattache les signaux importants, même sans que vous y pensiez.</p>
            <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
              <input className="input" placeholder="Nouvel objectif durable…" value={newRoutine} onChange={(e) => setNewRoutine(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && void createRoutine()} />
              <button className="btn" onClick={() => void createRoutine()}>Ajouter</button>
            </div>
            {routines.length === 0 && <p className="hint">Aucune routine active. Ex : « Déménager à Lisbon au printemps ».</p>}
            {routines.map((r) => (
              <div key={str(r.id)} style={{ marginBottom: 10, paddingBottom: 10, borderBottom: '1px solid rgba(255,255,255,0.06)' }}>
                <b>{str(r.title)}</b> <span className="hint">· {num(r.progress)}%</span>
                <div style={{ height: 6, background: 'rgba(255,255,255,0.08)', borderRadius: 3, marginTop: 6 }}>
                  <div style={{ width: `${num(r.progress)}%`, height: '100%', background: '#6fd3b0', borderRadius: 3 }} />
                </div>
                {(r.signals as Json[] | undefined)?.length ? (
                  <p className="hint" style={{ marginTop: 4 }}>{(r.signals as string[]).slice(-2).join(' · ')}</p>
                ) : null}
              </div>
            ))}
          </div>
        </div>

        <div className="panel">
          <div className="panel-head"><Network size={14} /> Graphe de connaissances</div>
          <div className="panel-body">
            <p className="hint" style={{ marginBottom: 8 }}>Les personnes, lieux et concepts reliés entre eux. Quand deux faits se contredisent, l'ancien est fermé (daté), jamais effacé.</p>
            <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
              <input className="input" placeholder="Nouvelle entité (personne, lieu, concept)…" value={newEntity} onChange={(e) => setNewEntity(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && void addEntity()} />
              <button className="btn" onClick={() => void addEntity()}>Ajouter</button>
            </div>
            {entities.length === 0 && <p className="hint">Aucune entité. Le graphe se remplit aussi automatiquement via l'extraction et le rêve nocturne.</p>}
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
              {entities.slice(0, 30).map((e) => (
                <button
                  key={str(e.id)}
                  className="btn"
                  title="Explorer le voisinage (2 sauts)"
                  style={{
                    borderRadius: 12,
                    padding: '2px 10px',
                    fontSize: 12,
                    ...(graphFocus === str(e.name) ? { borderColor: 'rgba(111,211,176,0.9)', color: '#d8fff0' } : {}),
                  }}
                  onClick={() => void focusEntity(str(e.name))}
                >
                  {str(e.name)} <small>({str(e.kind)})</small>
                </button>
              ))}
            </div>
            {graphErr && (
              <p className="hint" style={{ color: '#e5734d', marginTop: 8 }}>
                {graphErr}
              </p>
            )}
            {graphView && (
              <div style={{ marginTop: 10 }}>
                <div className="hint" style={{ marginBottom: 6 }}>
                  Voisinage de <b>{str(graphView.center)}</b> — {(((graphView.nodes as Json[]) ?? []).length)} nœud(s),{' '}
                  {(((graphView.edges as Json[]) ?? []).length)} relation(s) (profondeur {num(graphView.depth)})
                </div>
                {(((graphView.edges as Json[]) ?? [])).map((ed, i) => (
                  <div key={i} className="hint">
                    {str(ed.from)} <b>—{str(ed.relation)}→</b> {str(ed.to)}
                  </div>
                ))}
                {(((graphView.nodes as Json[]) ?? []).length) === 0 && <p className="hint">Aucun nœud à cette profondeur.</p>}
              </div>
            )}
            <div style={{ display: 'flex', gap: 8, marginTop: 12, flexWrap: 'wrap', alignItems: 'center' }}>
              <input className="input" placeholder="De (entité)" value={pathA} onChange={(e) => setPathA(e.target.value)} />
              <span className="hint">→</span>
              <input className="input" placeholder="Vers (entité)" value={pathB} onChange={(e) => setPathB(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && void findPath()} />
              <button className="btn" onClick={() => void findPath()}>
                Trouver le chemin
              </button>
            </div>
            {pathView && (
              <p className="hint" style={{ marginTop: 8 }}>
                {(pathView as { found?: boolean }).found === true ? (
                  <>
                    Chemin ({num(pathView.hops)} saut(s)) : <b>{(((pathView.path as string[]) ?? []).join(' → '))}</b>
                  </>
                ) : (
                  'Aucun chemin trouvé (limite 8 sauts, relations actives uniquement).'
                )}
              </p>
            )}
          </div>
        </div>
      </div>

      {/* ── Bloc 4 : sens + rêve ───────────────────────────────────────────── */}
      <h2 className="cb-sect">4 · Ce que Jarvis perçoit et consolide</h2>
      <div className="grid-2">
        <div className="panel">
          <div className="panel-head"><Activity size={14} /> Sens ambiant</div>
          <div className="panel-body">
            <p className="hint" style={{ marginBottom: 8 }}>Les signaux de la machine (charge, batterie…) évalués contre vos déclencheurs : quand une condition est remplie, Jarvis peut agir sans attendre.</p>
            {signals.length === 0 && <p className="hint">Aucun signal capturé pour le moment.</p>}
            {signals.map((s) => (
              <p key={str(s.id)} className="hint">{str(s.kind)} : <b>{num(s.value)}{str(s.unit)}</b></p>
            ))}
            <p className="hint" style={{ marginTop: 8 }}>Déclencheurs : {triggers.length} configuré(s)</p>
            <button className="btn" onClick={() => void evaluateTriggers()} style={{ marginTop: 6 }}><Zap size={14} /> Évaluer les déclencheurs</button>
          </div>
        </div>

        <div className="panel">
          <div className="panel-head"><Moon size={14} /> Rêve nocturne</div>
          <div className="panel-body">
            <p className="hint" style={{ marginBottom: 8 }}>Le passage qui transforme la journée en mémoire durable : faits extraits vers la mémoire, entités vers le graphe, leçons conservées.</p>
            <button className="btn" onClick={() => void runDream()}><Moon size={14} /> Lancer un cycle de rêve</button>
            {dreams.length === 0 && <p className="hint" style={{ marginTop: 8 }}>Aucun rêve journalisé.</p>}
            {dreams.slice(0, 3).map((d) => (
              <div key={str(d.id)} style={{ marginTop: 8 }}>
                <b>{str(d.day)}</b> <span className="hint">· {num(d.facts_extracted)} faits · {num(d.graph_updates)} entités</span>
                <p className="hint">{str(d.summary).slice(0, 200)}</p>
              </div>
            ))}
          </div>
        </div>
      </div>

      {/* ── Bloc 5 : boucle agent + profil ─────────────────────────────────── */}
      <h2 className="cb-sect">5 · Boucle agent et profil personnel</h2>
      <div className="grid-2">
        <div className="panel">
          <div className="panel-head"><RefreshCw size={14} /> Boucle agent (percevoir → réfléchir)</div>
          <div className="panel-body">
            <p className="hint" style={{ marginBottom: 8 }}>Le cycle de base de Jarvis : il perçoit une situation, planifie, agit, puis en tire une leçon rangée en mémoire.</p>
            <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
              <input className="input" placeholder="Perception du moment (ex : « erreur de compilation »)…" value={perception} onChange={(e) => setPerception(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && void runCycle()} />
              <button className="btn" onClick={() => void runCycle()}>Cycle</button>
            </div>
            {cycles.length === 0 && <p className="hint">Aucun cycle exécuté. Chaque cycle est journalisé et peut générer une leçon en mémoire.</p>}
            {cycles.slice(0, 3).map((c) => (
              <div key={str(c.id)} style={{ marginBottom: 8 }}>
                <span className="hint">{new Date(num(c.created_at)).toLocaleString('fr-FR')}</span>
                <p className="hint"><b>Plan :</b> {str(c.plan)}</p>
                <p className="hint"><b>Réflexion :</b> {str(c.reflection)}{c.lesson_learned ? ' 🎓' : ''}</p>
              </div>
            ))}
          </div>
        </div>

        <div className="panel">
          <div className="panel-head"><User size={14} /> Profil personnel dans la mémoire de Jarvis</div>
          <div className="panel-body">
            <p className="hint" style={{ marginBottom: 8 }}>
              Les faits durables qui vous concernent (préférences, projets, façon de travailler), datés et
              supprimables un par un. Jarvis les utilise pour adapter ses réponses et ses propositions —
              sans jamais les considérer comme une vérité figée.
            </p>
            <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
              <button className="btn primary" onClick={() => void seedProfile()}><User size={14} /> Importer / actualiser mon profil</button>
              <button className="btn" onClick={() => void refresh()}><RefreshCw size={14} /> Relire</button>
            </div>
            {profileFacts.length === 0 ? (
              <p className="hint">Aucun fait de profil en mémoire. Cliquez sur « Importer / actualiser mon profil ».</p>
            ) : (
              profileFacts.slice(0, 40).map((f) => (
                <div key={str(f.id)} style={{ display: 'flex', gap: 8, alignItems: 'flex-start', padding: '5px 0', borderBottom: '1px solid rgba(255,255,255,0.05)' }}>
                  <p className="hint grow" style={{ margin: 0 }}>{str(f.text)}</p>
                  <button className="btn small" onClick={() => void deleteFact(f)} aria-label="Supprimer ce fait"><Trash2 size={12} /></button>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
      </div><aside className="cb-colside">{/* ── Bloc 2 : vue d'ensemble ────────────────────────────────────────── */}
      <h2 className="cb-sect">2 · Vue d'ensemble</h2>
      {counts ? (
        <div className="cb-dashside">
          <div className="panel"><div className="panel-head">Ce que Jarvis a en mémoire</div><div className="panel-body">
            <p className="hint">
              Tâches ouvertes : <b>{num(counts.tasks_open)}</b> · Mémoires : <b>{num(counts.memories)}</b> · Notes : <b>{num(counts.notes)}</b> · Briefings : <b>{num(counts.briefings)}</b> · Activité (24h) : <b>{num(counts.activity_today)}</b>
            </p>
          </div></div>
          <div className="panel"><div className="panel-head">Dernière synthèse</div><div className="panel-body">
            {briefings.length > 0 ? (
              <div>
                <b>{str(briefings[0].title)}</b>
                <p className="hint" style={{ whiteSpace: 'pre-wrap', marginTop: 6 }}>{str(briefings[0].narrative).slice(0, 600)}</p>
              </div>
            ) : (
              <p className="hint">Aucune synthèse pour le moment. « Briefing matin » ou « Bilan soir » en produisent une à partir de vos tâches, notes et activité.</p>
            )}
          </div></div>
        </div>
      ) : null}

      </aside></div>
    </div>
  );
}
