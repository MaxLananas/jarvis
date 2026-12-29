import { Component, useCallback, useEffect, useMemo, useState, type ReactNode } from 'react';
import AlertTriangle from 'lucide-react/dist/esm/icons/alert-triangle.js';
import ArrowUp from 'lucide-react/dist/esm/icons/arrow-up.js';
import Check from 'lucide-react/dist/esm/icons/check.js';
import ChevronRight from 'lucide-react/dist/esm/icons/chevron-right.js';
import CircleDot from 'lucide-react/dist/esm/icons/circle-dot.js';
import Clock from 'lucide-react/dist/esm/icons/clock.js';
import Code2 from 'lucide-react/dist/esm/icons/code-2.js';
import File from 'lucide-react/dist/esm/icons/file.js';
import FileCode2 from 'lucide-react/dist/esm/icons/file-code-2.js';
import Folder from 'lucide-react/dist/esm/icons/folder.js';
import GitBranch from 'lucide-react/dist/esm/icons/git-branch.js';
import GitMerge from 'lucide-react/dist/esm/icons/git-merge.js';
import Moon from 'lucide-react/dist/esm/icons/moon.js';
import Play from 'lucide-react/dist/esm/icons/play.js';
import RotateCcw from 'lucide-react/dist/esm/icons/rotate-ccw.js';
import Square from 'lucide-react/dist/esm/icons/square.js';
import X from 'lucide-react/dist/esm/icons/x.js';
import { GitPullRequestIcon as GitPullRequest, HistoryIcon as History } from 'lucide-animated';
import { api, errorText, type Json } from '../lib/api';

interface Props {
  onToast?: (title: string, message?: string) => void;
}

// ── Shape-safe accessors. The backend shapes actually returned are:
//   forge_overview  -> { repo, repo_path, git, branch, uncommitted_changes, issues_open, prs_open, prs_merged }
//   forge_tree      -> { repo, path, entries: [{ name, path, dir, size|null }] }
//   forge_file      -> { path, text, language, size }
//   forge_commits   -> { repo, commits: [{ hash, short, author, at(ms), subject }], branches, uncommitted_changes, note? }
//   forge_issues    -> [{ id, number, title, body, state, labels, author, provider, job_id, created_at(ms), updated_at, criteria: [{text, done}] }]
//   forge_prs       -> [{ id, number, issue_id, job_id, title, body, branch, state, patch, primary_provider, critic_provider, verification, checks: {...}, created_at, merged_at, closed_at }]
// Everything goes through these guards so a shape surprise can never blank the screen again.
const pick = (o: unknown, k: string): any => (o as Json | null)?.[k];
const str = (o: unknown, k: string, fb = ''): string => {
  const v = pick(o, k);
  return typeof v === 'string' ? v : fb;
};
const num = (o: unknown, k: string): number => {
  const v = pick(o, k);
  return typeof v === 'number' ? v : 0;
};
function asList(x: unknown, key?: string): Json[] {
  const v = key ? pick(x, key) : x;
  return Array.isArray(v) ? (v as Json[]) : [];
}
const strArr = (o: unknown, k: string): string[] => {
  const v = pick(o, k);
  return Array.isArray(v) ? v.map(String) : [];
};

function ago(ts: number): string {
  if (!ts) return '';
  const ms = ts > 1e11 ? ts : ts * 1000; // backend timestamps are ms; tolerate seconds too
  const d = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (d < 60) return "à l'instant";
  const m = Math.floor(d / 60);
  if (m < 60) return `il y a ${m} min`;
  const h = Math.floor(m / 60);
  if (h < 24) return `il y a ${h} h`;
  const dd = Math.floor(h / 24);
  if (dd < 30) return `il y a ${dd} j`;
  return `il y a ${Math.floor(dd / 30)} mois`;
}

function fmtSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} o`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} Ko`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} Mo`;
}

const AVATAR_COLORS = ['#2f7a5e', '#ededeb', '#a9a9a5', '#bf8700', '#1f883d', '#cf222e'];
function avatarColor(name: string): string {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return AVATAR_COLORS[h % AVATAR_COLORS.length];
}
function initials(name: string): string {
  const parts = name.trim().split(/[\s_-]+/).filter(Boolean);
  if (parts.length === 0) return '?';
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return (parts[0][0] + parts[1][0]).toUpperCase();
}

/** Last-resort guard: a render error in one tab must never blank the whole app again. */
class DepotBoundary extends Component<{ children: ReactNode }, { err: string | null }> {
  state = { err: null as string | null };
  static getDerivedStateFromError(e: unknown) {
    return { err: errorText(e) };
  }
  render() {
    if (this.state.err) {
      return (
        <div className="notice notice-error">
          L'écran Dépôt a rencontré une erreur d'affichage : {this.state.err}{' '}
          <button className="btn btn-small" onClick={() => this.setState({ err: null })}>
            Réessayer
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}

const STYLE = `
.depot-tabs{display:flex;gap:4px;border-bottom:1px solid var(--border,#2a2f3a);margin-bottom:14px;overflow-x:auto}
.depot-tab{display:inline-flex;align-items:center;gap:7px;padding:8px 14px;border:0;background:none;color:var(--muted,#a9a9a5);cursor:pointer;font-size:13.5px;font-weight:600;border-bottom:2px solid transparent;white-space:nowrap}
.depot-tab.on{color:var(--text,#ededeb);border-bottom-color:#fd8c73}
.depot-tab .count{background:var(--chip,#262626);border:1px solid var(--border,#333333);border-radius:999px;padding:0 7px;font-size:11px;line-height:18px}
.depot-box{border:1px solid var(--border,#333333);border-radius:12px;overflow:hidden;background:var(--panel,#0b0b0b)}
.depot-scroll{overflow-y:auto;max-height:72vh}
.depot-row{display:flex;align-items:center;gap:10px;padding:10px 14px;border-bottom:1px solid var(--border,#262626);width:100%;text-align:left;background:none;border-left:0;border-right:0;border-top:0;color:inherit;cursor:pointer;font:inherit}
.depot-row:last-child{border-bottom:0}
.depot-row:hover{background:var(--hover,#161616)}
.depot-row.sel{background:var(--hover,#161616)}
.depot-grid{display:grid;grid-template-columns:minmax(260px,340px) 1fr;gap:14px;align-items:start}
@media(max-width:980px){.depot-grid{grid-template-columns:1fr}}
.depot-crumb{display:flex;flex-wrap:wrap;align-items:center;gap:2px;padding:8px 12px;border-bottom:1px solid var(--border,#262626);font-size:13px}
.depot-crumb button{background:none;border:0;color:#ededeb;cursor:pointer;font:inherit;padding:2px 4px}
.depot-crumb button:hover{text-decoration:underline}
.depot-code{overflow:auto;max-height:72vh;font-family:ui-monospace,SFMono-Regular,Consolas,monospace;font-size:12.5px;line-height:1.55}
.depot-code-line{display:flex;min-width:max-content}
.depot-code-line:hover{background:#161616}
.depot-lno{width:52px;flex:0 0 52px;text-align:right;padding-right:14px;color:#8e8e8a;user-select:none}
.depot-ltxt{white-space:pre}
.depot-patch{overflow:auto;max-height:420px;padding:12px;background:#0b0b0b;font-family:ui-monospace,Consolas,monospace;font-size:12px;line-height:1.5;white-space:pre}
.depot-avatar{width:26px;height:26px;border-radius:50%;display:inline-flex;align-items:center;justify-content:center;color:#fff;font-size:10px;font-weight:700;flex:0 0 26px}
.depot-chip{display:inline-flex;align-items:center;gap:4px;border:1px solid var(--border,#333333);border-radius:999px;padding:1px 9px;font-size:11.5px;background:var(--chip,#262626)}
.depot-label{border-radius:999px;padding:1px 9px;font-size:11px;font-weight:600;color:#0b0b0b}
.depot-mono{font-family:ui-monospace,Consolas,monospace;font-size:12px}
.depot-filehead{display:flex;align-items:center;gap:10px;padding:8px 14px;border-bottom:1px solid var(--border,#262626);background:var(--chip,#161616)}
.depot-bodybox{padding:14px;white-space:pre-wrap;word-break:break-word;font-size:13.5px;line-height:1.6}
.depot-actions{display:flex;gap:8px;flex-wrap:wrap;padding:12px 14px;border-top:1px solid var(--border,#262626);align-items:center}
`;

export default function Depot({ onToast }: Props) {
  const [tab, setTab] = useState<'code' | 'issues' | 'prs' | 'commits'>('code');
  const [overview, setOverview] = useState<Json | null>(null);
  const [commitRows, setCommitRows] = useState<Json[]>([]);
  const [branchNames, setBranchNames] = useState<string[]>([]);
  const [commitsNote, setCommitsNote] = useState('');
  const [issues, setIssues] = useState<Json[]>([]);
  const [prs, setPrs] = useState<Json[]>([]);
  const [path, setPath] = useState('');
  const [entries, setEntries] = useState<Json[]>([]);
  const [file, setFile] = useState<Json | null>(null);
  const [selIssue, setSelIssue] = useState('');
  const [selPr, setSelPr] = useState('');
  const [showNew, setShowNew] = useState(false);
  const [nTitle, setNTitle] = useState('');
  const [nBody, setNBody] = useState('');
  const [nLabels, setNLabels] = useState('');
  const [nCriteria, setNCriteria] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [mergeReport, setMergeReport] = useState<string | null>(null);

  const openIssues = issues.filter((i) => str(i, 'state') === 'open').length;
  const openPrs = prs.filter((p) => str(p, 'state') === 'open').length;
  const currentIssue = useMemo(() => issues.find((i) => str(i, 'id') === selIssue) ?? null, [issues, selIssue]);
  const currentPr = useMemo(() => prs.find((p) => str(p, 'id') === selPr) ?? null, [prs, selPr]);
  const latestCommit = commitRows[0] ?? null;
  const fileText = file ? str(file, 'text') : '';
  const fileLines = file ? fileText.split('\n') : [];

  const loadTree = useCallback(async (p: string) => {
    const tree = await api.forgeTree(p);
    setPath(str(tree, 'path', p));
    setEntries(asList(tree, 'entries'));
  }, []);

  const loadAll = useCallback(async () => {
    try {
      const [ov, its, pList, cs] = await Promise.all([
        api.forgeOverview(),
        api.forgeIssues(),
        api.forgePrs(),
        api.forgeCommits(),
      ]);
      setOverview(ov ?? null);
      setIssues(asList(its));
      setPrs(asList(pList));
      setCommitRows(asList(cs, 'commits'));
      setBranchNames(strArr(cs, 'branches'));
      setCommitsNote(str(cs, 'note'));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, []);

  useEffect(() => {
    void loadAll();
    void loadTree('').catch((e) => setError(errorText(e)));
  }, [loadAll, loadTree]);

  const openFile = async (p: string) => {
    try {
      setFile(await api.forgeFile(p));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const navigate = async (parts: string[]) => {
    setFile(null);
    await loadTree(parts.join('/')).catch((e) => setError(errorText(e)));
  };

  const act = async (key: string, fn: () => Promise<void>, okMsg?: string) => {
    setBusy(key);
    setError(null);
    try {
      await fn();
      if (okMsg) onToast?.('Dépôt', okMsg);
      await loadAll();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const createIssue = () =>
    act(
      'create',
      async () => {
        await api.forgeIssueCreate(
          nTitle.trim(),
          nBody.trim(),
          nLabels.split(',').map((s) => s.trim()).filter(Boolean),
          nCriteria.split('\n').map((s) => s.trim()).filter(Boolean),
        );
        setNTitle('');
        setNBody('');
        setNLabels('');
        setNCriteria('');
        setShowNew(false);
      },
      'Issue ouverte.',
    );

  const mergePr = (id: string) =>
    act(
      'merge',
      async () => {
        const res = await api.forgePrMerge(id);
        setMergeReport(str(res, 'apply_report') || 'Patch appliqué.');
      },
      'Pull request fusionnée (commit Jarvis-PR créé).',
    );

  const crumbs = path ? path.split('/').filter(Boolean) : [];
  const checksOf = (p: Json): Json => (pick(p, 'checks') as Json) ?? {};
  const criteriaOf = (i: Json): Json[] => asList(i, 'criteria');

  return (
    <div className="view cb-page" style={{ height: '100%', overflowY: 'auto', paddingBottom: 28 }}>
      <style>{STYLE}</style>
      <header className="cb-pagehead">
        <div>
          <h1 className="cb-pagetitle">Dépôt</h1>
          <div className="cb-pagesub">
            {str(overview ?? {}, 'repo') || '…'} — le code de Jarvis, ses issues et ses pull requests,
            comme sur GitHub. Les IA de nuit ouvrent des issues et des PR ; toi, tu relis et tu fusionnes.
          </div>
        </div>
        <div className="cb-pageactions">
          {str(overview ?? {}, 'branch') && (
            <span className="depot-chip"><GitBranch size={12} /> {str(overview ?? {}, 'branch')}</span>
          )}
          <span className="depot-chip">{num(overview ?? {}, 'uncommitted_changes')} fichier(s) non commité(s)</span>
          <button className="btn" onClick={() => void loadAll()}>Actualiser</button>
        </div>
      </header>

      {error && <div className="notice notice-error">{error}</div>}

      <div className="depot-tabs">
        <button className={`depot-tab${tab === 'code' ? ' on' : ''}`} onClick={() => setTab('code')}>
          <Code2 size={15} /> Code
        </button>
        <button className={`depot-tab${tab === 'issues' ? ' on' : ''}`} onClick={() => setTab('issues')}>
          <CircleDot size={15} /> Problèmes
          <span className="count">{openIssues}</span>
        </button>
        <button className={`depot-tab${tab === 'prs' ? ' on' : ''}`} onClick={() => setTab('prs')}>
          <GitPullRequest size={15} /> Pull requests
          <span className="count">{openPrs}</span>
        </button>
        <button className={`depot-tab${tab === 'commits' ? ' on' : ''}`} onClick={() => setTab('commits')}>
          <History size={15} /> Commits
        </button>
      </div>

      <DepotBoundary>
      {tab === 'code' && (
        <div>
          {latestCommit && (
            <div className="depot-box" style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '9px 14px', marginBottom: 14 }}>
              <span className="depot-avatar" style={{ background: avatarColor(str(latestCommit, 'author')) }}>
                {initials(str(latestCommit, 'author'))}
              </span>
              <strong style={{ fontSize: 13.5 }}>{str(latestCommit, 'author')}</strong>
              <span style={{ fontSize: 13.5, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {str(latestCommit, 'subject')}
              </span>
              <span className="muted" style={{ fontSize: 12 }}>{ago(num(latestCommit, 'at'))}</span>
              <span style={{ marginLeft: 'auto' }} className="depot-chip depot-mono">{str(latestCommit, 'short')}</span>
            </div>
          )}
          <div className="depot-grid">
            <div className="depot-box depot-scroll">
              <div className="depot-crumb">
                <button onClick={() => void navigate([])}>{str(overview ?? {}, 'repo', 'racine')}</button>
                {crumbs.map((c, i) => (
                  <span key={i} style={{ display: 'inline-flex', alignItems: 'center' }}>
                    <ChevronRight size={13} />
                    <button onClick={() => void navigate(crumbs.slice(0, i + 1))}>{c}</button>
                  </span>
                ))}
                {path && (
                  <button onClick={() => void navigate(crumbs.slice(0, -1))} title="Remonter" style={{ marginLeft: 'auto', color: 'inherit' }}>
                    <ArrowUp size={14} />
                  </button>
                )}
              </div>
              {entries.length === 0 && <p className="muted" style={{ padding: 14 }}>Dossier vide.</p>}
              {entries.map((e) => {
                const isDir = pick(e, 'dir') === true || pick(e, 'is_dir') === true;
                const name = str(e, 'name');
                if ((name.startsWith('.') && name !== '.github') || name.startsWith('%') || name.startsWith('target-') || name === 'node_modules') return null;
                return (
                  <button
                    key={name}
                    className="depot-row"
                    onClick={() => void (isDir ? navigate([...crumbs, name]) : openFile(str(e, 'path')))}
                  >
                    {isDir ? <Folder size={15} color="#ededeb" /> : <FileCode2 size={15} color="#a9a9a5" />}
                    <span style={{ fontSize: 13.5 }}>{name}</span>
                    <span className="muted" style={{ marginLeft: 'auto', fontSize: 12 }}>
                      {isDir ? '' : fmtSize(num(e, 'size'))}
                    </span>
                  </button>
                );
              })}
            </div>
            <div className="depot-box">
              {file ? (
                <>
                  <div className="depot-filehead">
                    <File size={14} />
                    <strong className="depot-mono">{str(file, 'path')}</strong>
                    {str(file, 'language') && <span className="depot-chip">{str(file, 'language')}</span>}
                    <span className="muted" style={{ fontSize: 12 }}>
                      {fileLines.length} lignes · {fmtSize(num(file, 'size'))}
                    </span>
                  </div>
                  {pick(file, 'text') === undefined ? (
                    <p className="muted" style={{ padding: 16 }}>Aperçu texte indisponible pour ce fichier.</p>
                  ) : (
                    <div className="depot-code">
                      {fileLines.map((line, i) => (
                        <div key={i} className="depot-code-line">
                          <span className="depot-lno">{i + 1}</span>
                          <span className="depot-ltxt">{line || ' '}</span>
                        </div>
                      ))}
                    </div>
                  )}
                </>
              ) : (
                <p className="muted" style={{ padding: 22 }}>
                  Choisis un fichier dans l'arborescence pour le lire ici. Le dossier du dépôt est
                  paramétrable via le paramètre « proxtrace.repo » ; Jarvis ne sort jamais de ce dossier.
                </p>
              )}
            </div>
          </div>
        </div>
      )}

      {tab === 'issues' && (
        <div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 12 }}>
            <span className="depot-chip"><CircleDot size={12} color="#2f7a5e" /> {openIssues} ouvertes</span>
            <span className="depot-chip">{issues.length - openIssues} fermées</span>
            <button className="btn btn-primary" style={{ marginLeft: 'auto' }} onClick={() => setShowNew((v) => !v)}>
              Nouvelle issue
            </button>
          </div>
          {showNew && (
            <div className="depot-box" style={{ padding: 14, marginBottom: 14 }}>
              <div className="stack">
                <input className="input" placeholder="Titre de l'issue" value={nTitle} onChange={(e) => setNTitle(e.target.value)} />
                <textarea className="textarea" rows={4} placeholder="Description : ce qui cloche, ce qu'il faudrait faire…" value={nBody} onChange={(e) => setNBody(e.target.value)} />
                <input className="input" placeholder="Étiquettes séparées par des virgules (ex : performance, kind:improve_code)" value={nLabels} onChange={(e) => setNLabels(e.target.value)} />
                <textarea className="textarea" rows={3} placeholder={'Critères d\'acceptation — un par ligne (ils partiront dans le brief du worker de nuit)'} value={nCriteria} onChange={(e) => setNCriteria(e.target.value)} />
                <div style={{ display: 'flex', gap: 8 }}>
                  <button className="btn btn-primary" disabled={busy === 'create' || !nTitle.trim()} onClick={() => void createIssue()}>
                    Ouvrir l'issue
                  </button>
                  <button className="btn" onClick={() => setShowNew(false)}>Annuler</button>
                </div>
              </div>
            </div>
          )}
          <div className="depot-grid">
            <div className="depot-box depot-scroll">
              {issues.length === 0 && <p className="muted" style={{ padding: 14 }}>Aucune issue pour l'instant. Les échecs du worker de nuit en ouvrent automatiquement.</p>}
              {issues.map((i) => {
                const id = str(i, 'id');
                const open = str(i, 'state') === 'open';
                return (
                  <button key={id} className={`depot-row${selIssue === id ? ' sel' : ''}`} onClick={() => setSelIssue(id)}>
                    <CircleDot size={16} color={open ? '#2f7a5e' : '#a9a9a5'} style={{ flex: '0 0 auto' }} />
                    <span style={{ minWidth: 0 }}>
                      <span style={{ fontWeight: 600, fontSize: 13.5 }}>{str(i, 'title')}</span>{' '}
                      <span className="muted" style={{ fontSize: 12 }}>
                        #{num(i, 'number')} · {str(i, 'author')} · {ago(num(i, 'created_at'))}
                      </span>
                      <span style={{ display: 'flex', gap: 5, marginTop: 3, flexWrap: 'wrap' }}>
                        {strArr(i, 'labels').map((l) => (
                          <span key={l} className="depot-label" style={{ background: '#ededeb' }}>{l}</span>
                        ))}
                        {criteriaOf(i).length > 0 && (
                          <span className="depot-chip" style={{ fontSize: 10.5 }}>
                            {criteriaOf(i).filter((c) => pick(c, 'done') === true).length}/{criteriaOf(i).length} critères
                          </span>
                        )}
                      </span>
                    </span>
                  </button>
                );
              })}
            </div>
            <div className="depot-box">
              {currentIssue ? (
                <>
                  <div style={{ padding: '14px 16px 4px' }}>
                    <h3 style={{ margin: '0 0 4px', fontSize: 17 }}>
                      {str(currentIssue, 'title')} <span className="muted">#{num(currentIssue, 'number')}</span>
                    </h3>
                    <p className="muted" style={{ fontSize: 12.5, margin: 0 }}>
                      {str(currentIssue, 'state') === 'open' ? 'Ouverte' : 'Fermée'} par {str(currentIssue, 'author')} · {ago(num(currentIssue, 'created_at'))}
                      {str(currentIssue, 'job_id') ? ` · travail de nuit lié : ${str(currentIssue, 'job_id')}` : ''}
                      {str(currentIssue, 'provider') ? ` · proposée par ${str(currentIssue, 'provider')}` : ''}
                    </p>
                  </div>
                  <div className="depot-bodybox">{str(currentIssue, 'body') || <span className="muted">Aucune description.</span>}</div>
                  {criteriaOf(currentIssue).length > 0 && (
                    <div style={{ padding: '0 16px 10px' }}>
                      <strong style={{ fontSize: 13 }}>Critères d'acceptation</strong>
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 5, marginTop: 7 }}>
                        {criteriaOf(currentIssue).map((c, idx) => {
                          const done = pick(c, 'done') === true;
                          return (
                            <button
                              key={idx}
                              className="depot-chip"
                              style={{ justifyContent: 'flex-start', cursor: 'pointer', width: 'fit-content' }}
                              title="Cocher/décocher ce critère"
                              onClick={() =>
                                void act('crit', async () => {
                                  await api.forgeIssueCriterion(str(currentIssue, 'id'), idx, !done);
                                })
                              }
                            >
                              {done ? <Check size={12} color="#2f7a5e" /> : <Square size={12} />}
                              <span style={{ textDecoration: done ? 'line-through' : 'none' }}>{str(c, 'text')}</span>
                            </button>
                          );
                        })}
                      </div>
                      <p className="muted" style={{ fontSize: 12, margin: '6px 0 0' }}>
                        Clique un critère pour le cocher/décocher. Ils partent dans le brief du worker de nuit et dans la PR.
                      </p>
                    </div>
                  )}
                  <div className="depot-actions">
                    {str(currentIssue, 'state') === 'open' && !str(currentIssue, 'job_id') && (
                      <button
                        className="btn btn-primary"
                        disabled={busy === 'tojob'}
                        onClick={() => void act('tojob', async () => { await api.forgeIssueToJob(str(currentIssue, 'id')); }, 'Envoyée au worker de nuit : elle devient un travail.')}
                      >
                        <Moon size={14} /> Envoyer au worker de nuit
                      </button>
                    )}
                    {str(currentIssue, 'state') === 'open' ? (
                      <button className="btn" disabled={busy === 'close'} onClick={() => void act('close', async () => { await api.forgeIssueClose(str(currentIssue, 'id')); }, 'Issue fermée.')}>
                        <Check size={14} /> Fermer l'issue
                      </button>
                    ) : (
                      <button className="btn" disabled={busy === 'reopen'} onClick={() => void act('reopen', async () => { await api.forgeIssueReopen(str(currentIssue, 'id')); }, 'Issue réouverte.')}>
                        <RotateCcw size={14} /> Rouvrir
                      </button>
                    )}
                  </div>
                </>
              ) : (
                <p className="muted" style={{ padding: 22 }}>Sélectionne une issue pour la lire et décider.</p>
              )}
            </div>
          </div>
        </div>
      )}

      {tab === 'prs' && (
        <div>
          {mergeReport && (
            <div className="notice" style={{ marginBottom: 12 }}>
              <strong>Fusion appliquée.</strong>
              <div className="depot-mono" style={{ whiteSpace: 'pre-wrap', marginTop: 6, fontSize: 12 }}>{mergeReport}</div>
            </div>
          )}
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 12 }}>
            <span className="depot-chip"><GitPullRequest size={12} color="#2f7a5e" /> {openPrs} ouvertes</span>
            <span className="depot-chip">{prs.length - openPrs} fermées/fusionnées</span>
            <span className="muted" style={{ fontSize: 12.5, marginLeft: 'auto' }}>
              Rien ne fusionne sans toi, et rien ne fusionne si la CI locale est rouge.
            </span>
          </div>
          <div className="depot-grid">
            <div className="depot-box depot-scroll">
              {prs.length === 0 && <p className="muted" style={{ padding: 14 }}>Aucune pull request. Quand le worker de nuit valide un travail, sa proposition arrive ici.</p>}
              {prs.map((p) => {
                const id = str(p, 'id');
                const st = str(p, 'state');
                const color = st === 'merged' ? '#a9a9a5' : st === 'closed' ? '#f2937c' : '#2f7a5e';
                const ci = pick(checksOf(p), 'ci') as Json | undefined;
                return (
                  <button key={id} className={`depot-row${selPr === id ? ' sel' : ''}`} onClick={() => { setSelPr(id); setMergeReport(null); }}>
                    <GitPullRequest size={16} color={color} style={{ flex: '0 0 auto' }} />
                    <span style={{ minWidth: 0 }}>
                      <span style={{ fontWeight: 600, fontSize: 13.5 }}>{str(p, 'title')}</span>{' '}
                      <span className="muted" style={{ fontSize: 12 }}>
                        #{num(p, 'number')} · {str(p, 'primary_provider')}{str(p, 'critic_provider') ? ` · relu par ${str(p, 'critic_provider')}` : ''} · {ago(num(p, 'created_at'))}
                      </span>
                      <span style={{ display: 'flex', gap: 5, marginTop: 3, flexWrap: 'wrap' }}>
                        {ci ? (
                          <span className="depot-chip" style={{ fontSize: 10.5 }}>
                            {pick(ci, 'passed') === true ? <Check size={11} color="#2f7a5e" /> : <X size={11} color="#f2937c" />}
                            CI {pick(ci, 'passed') === true ? 'verte' : 'rouge'}
                          </span>
                        ) : (
                          <span className="depot-chip" style={{ fontSize: 10.5 }}>CI non lancée</span>
                        )}
                        {str(checksOf(p), 'confidence') && (
                          <span className="depot-chip" style={{ fontSize: 10.5 }}>{str(checksOf(p), 'confidence').split(' —')[0]}</span>
                        )}
                      </span>
                    </span>
                  </button>
                );
              })}
            </div>
            <div className="depot-box">
              {currentPr ? (
                <>
                  <div style={{ padding: '14px 16px 4px' }}>
                    <h3 style={{ margin: '0 0 4px', fontSize: 17 }}>
                      {str(currentPr, 'title')} <span className="muted">#{num(currentPr, 'number')}</span>
                    </h3>
                    <p className="muted" style={{ fontSize: 12.5, margin: 0 }}>
                      {str(currentPr, 'state') === 'merged' ? 'Fusionnée' : str(currentPr, 'state') === 'closed' ? 'Fermée sans fusion' : 'Ouverte'}
                      {' · '}par {str(currentPr, 'primary_provider')}
                      {str(currentPr, 'critic_provider') ? ` · relue par ${str(currentPr, 'critic_provider')}` : ''}
                      {str(currentPr, 'issue_id') ? ` · issue liée ${str(currentPr, 'issue_id')}` : ''}
                    </p>
                  </div>
                  <div className="depot-bodybox">{str(currentPr, 'body') || <span className="muted">Aucune description.</span>}</div>
                  <div style={{ padding: '0 16px 10px' }}>
                    <strong style={{ fontSize: 13 }}>Vérifications</strong>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 5, marginTop: 7, fontSize: 13 }}>
                      <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                        <Check size={14} color="#2f7a5e" />
                        <span>Vérification du moteur de nuit</span>
                        <span className="muted" style={{ fontSize: 12 }}>{str(currentPr, 'verification') || str(checksOf(currentPr), 'verification') || '—'}</span>
                      </div>
                      <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                        {pick(checksOf(currentPr), 'disagreement') === true ? (
                          <>
                            <AlertTriangle size={14} color="#e8bd62" />
                            <span>Désaccord entre modèles lors de la relecture croisée — relecture humaine conseillée</span>
                          </>
                        ) : str(currentPr, 'critic_provider') ? (
                          <>
                            <Check size={14} color="#2f7a5e" />
                            <span>Relecture croisée par {str(currentPr, 'critic_provider')} : alignée</span>
                          </>
                        ) : (
                          <>
                            <AlertTriangle size={14} color="#e8bd62" />
                            <span>Pas de relecture croisée enregistrée</span>
                          </>
                        )}
                      </div>
                      {str(checksOf(currentPr), 'confidence') && (
                        <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                          <Clock size={14} />
                          <span>Confiance : {str(checksOf(currentPr), 'confidence')}</span>
                        </div>
                      )}
                      {num(checksOf(currentPr), 'criteria_total') > 0 && (
                        <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                          <Check size={14} color="#2f7a5e" />
                          <span>{num(checksOf(currentPr), 'criteria_total')} critère(s) d'acceptation dans l'issue liée (voir l'onglet Problèmes)</span>
                        </div>
                      )}
                      {(() => {
                        const ci = pick(checksOf(currentPr), 'ci') as Json | undefined;
                        if (!ci) {
                          return (
                            <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                              <AlertTriangle size={14} color="#e8bd62" />
                              <span>CI locale : pas encore lancée — elle sera exigée verte avant la fusion</span>
                            </div>
                          );
                        }
                        const ok = pick(ci, 'passed') === true;
                        return (
                          <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                            {ok ? <Check size={14} color="#2f7a5e" /> : <X size={14} color="#f2937c" />}
                            <span>CI locale : {ok ? `verte en ${num(ci, 'duration_s')}s` : 'rouge'} ({ago(num(ci, 'at'))})</span>
                            <span className="muted" style={{ fontSize: 12 }}>{str(ci, 'command')}</span>
                          </div>
                        );
                      })()}
                    </div>
                    {(() => {
                      const ci = pick(checksOf(currentPr), 'ci') as Json | undefined;
                      return ci && str(ci, 'tail') ? (
                        <details style={{ marginTop: 8 }}>
                          <summary style={{ cursor: 'pointer', fontSize: 12.5 }}>Sortie de la CI (fin)</summary>
                          <pre className="depot-patch" style={{ maxHeight: 240 }}>{str(ci, 'tail')}</pre>
                        </details>
                      ) : null;
                    })()}
                  </div>
                  <details style={{ padding: '0 16px 12px' }}>
                    <summary style={{ cursor: 'pointer', fontSize: 13, fontWeight: 600 }}>
                      Diff proposé ({str(currentPr, 'patch').split('\n').length} lignes)
                    </summary>
                    <pre className="depot-patch">{str(currentPr, 'patch') || '(diff vide)'}</pre>
                  </details>
                  {str(currentPr, 'state') === 'open' && (
                    <div className="depot-actions">
                      <button
                        className="btn"
                        disabled={busy === 'ci'}
                        onClick={() => void act('ci', async () => { await api.forgePrCi(str(currentPr, 'id')); }, 'CI locale terminée : résultat dans les vérifications.')}
                      >
                        <Play size={14} /> {busy === 'ci' ? 'CI en cours (plusieurs minutes possibles)…' : 'Lancer la CI locale'}
                      </button>
                      <button className="btn btn-primary" disabled={busy === 'merge' || busy === 'ci'} onClick={() => void mergePr(str(currentPr, 'id'))}>
                        <GitMerge size={14} /> {busy === 'merge' ? 'Fusion…' : 'Fusionner'}
                      </button>
                      <button
                        className="btn"
                        disabled={busy === 'closepr'}
                        onClick={() => void act('closepr', async () => { await api.forgePrClose(str(currentPr, 'id')); }, 'Pull request fermée sans fusion.')}
                      >
                        <X size={14} /> Fermer sans fusionner
                      </button>
                    </div>
                  )}
                  {str(currentPr, 'state') === 'merged' && str(checksOf(currentPr), 'apply_report') && (
                    <div className="depot-bodybox" style={{ borderTop: '1px solid var(--border,#262626)' }}>
                      <strong style={{ fontSize: 13 }}>Résultat de la fusion</strong>
                      <div className="depot-mono" style={{ whiteSpace: 'pre-wrap', marginTop: 6, fontSize: 12 }}>{str(checksOf(currentPr), 'apply_report')}</div>
                    </div>
                  )}
                </>
              ) : (
                <p className="muted" style={{ padding: 22 }}>Sélectionne une pull request pour lire son diff et décider.</p>
              )}
            </div>
          </div>
        </div>
      )}

      {tab === 'commits' && (
        <div>
          {branchNames.length > 0 && (
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', marginBottom: 12 }}>
              {branchNames.map((b) => (
                <span key={b} className="depot-chip"><GitBranch size={11} /> {b}</span>
              ))}
            </div>
          )}
          {commitsNote && <div className="notice" style={{ marginBottom: 12 }}>{commitsNote}</div>}
          <div className="depot-box depot-scroll">
            {commitRows.length === 0 && <p className="muted" style={{ padding: 14 }}>Aucun commit trouvé (le dépôt est-il initialisé avec git ?).</p>}
            {commitRows.map((c) => (
              <div key={str(c, 'hash')} className="depot-row" style={{ cursor: 'default' }}>
                <span className="depot-avatar" style={{ background: avatarColor(str(c, 'author')) }}>
                  {initials(str(c, 'author'))}
                </span>
                <span style={{ minWidth: 0 }}>
                  <span style={{ fontWeight: 600, fontSize: 13.5 }}>{str(c, 'subject')}</span>
                  <span className="muted" style={{ display: 'block', fontSize: 12 }}>
                    {str(c, 'author')} · {ago(num(c, 'at'))}
                  </span>
                </span>
                <span style={{ marginLeft: 'auto' }} className="depot-chip depot-mono" title={str(c, 'hash')}>{str(c, 'short')}</span>
              </div>
            ))}
            {commitRows.length > 0 && (
              <p className="muted" style={{ padding: '10px 14px', fontSize: 12, borderTop: '1px solid var(--border,#262626)', margin: 0 }}>
                <Clock size={12} style={{ verticalAlign: -2 }} /> Historique lu directement dans git (`git log`), rien n'est copié ailleurs.
                Les fusions portent un trailer `Jarvis-PR:` — `git blame` répond qui a écrit chaque ligne.
              </p>
            )}
          </div>
        </div>
      )}
      </DepotBoundary>
    </div>
  );
}
