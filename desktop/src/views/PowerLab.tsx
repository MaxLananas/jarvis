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
import { api, errorText, type Json } from '../lib/api';
import NightEnginePanel from '../components/NightEnginePanel';

type TabId = 'night' | 'apis' | 'tm' | 'memory' | 'mcp' | 'proactive' | 'worktrees';

export default function PowerLab({ onToast }: { onToast: (title: string, body?: string, kind?: 'info' | 'error') => void }) {
  const [tab, setTab] = useState<TabId>('night');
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

  useEffect(() => {
    if (tab === 'apis') void loadApis();
    if (tab === 'tm') void loadTm();
    if (tab === 'memory') void loadMemory();
    if (tab === 'mcp') void loadMcp();
    if (tab === 'proactive') void loadProactive();
  }, [tab, apiCat, keylessOnly]);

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
            </div>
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
