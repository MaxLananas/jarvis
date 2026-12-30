import { Component, useCallback, useEffect, useMemo, useState, type ReactNode } from 'react';
import AlertTriangle from 'lucide-react/dist/esm/icons/alert-triangle.js';
import ArrowUp from 'lucide-react/dist/esm/icons/arrow-up.js';
import Ban from 'lucide-react/dist/esm/icons/ban.js';
import Check from 'lucide-react/dist/esm/icons/check.js';
import ChevronDown from 'lucide-react/dist/esm/icons/chevron-down.js';
import ChevronRight from 'lucide-react/dist/esm/icons/chevron-right.js';
import CircleDot from 'lucide-react/dist/esm/icons/circle-dot.js';
import Clock from 'lucide-react/dist/esm/icons/clock.js';
import Code2 from 'lucide-react/dist/esm/icons/code-2.js';
import Copy from 'lucide-react/dist/esm/icons/copy.js';
import File from 'lucide-react/dist/esm/icons/file.js';
import FileCode2 from 'lucide-react/dist/esm/icons/file-code-2.js';
import Folder from 'lucide-react/dist/esm/icons/folder.js';
import GitBranch from 'lucide-react/dist/esm/icons/git-branch.js';
import GitMerge from 'lucide-react/dist/esm/icons/git-merge.js';
import Moon from 'lucide-react/dist/esm/icons/moon.js';
import MessageSquare from 'lucide-react/dist/esm/icons/message-square.js';
import ListOrdered from 'lucide-react/dist/esm/icons/list-ordered.js';
import ScrollText from 'lucide-react/dist/esm/icons/scroll-text.js';
import Eye from 'lucide-react/dist/esm/icons/eye.js';
import Play from 'lucide-react/dist/esm/icons/play.js';
import Plus from 'lucide-react/dist/esm/icons/plus.js';
import RotateCcw from 'lucide-react/dist/esm/icons/rotate-ccw.js';
import Search from 'lucide-react/dist/esm/icons/search.js';
import Square from 'lucide-react/dist/esm/icons/square.js';
import Tag from 'lucide-react/dist/esm/icons/tag.js';
import Trash2 from 'lucide-react/dist/esm/icons/trash-2.js';
import Wrench from 'lucide-react/dist/esm/icons/wrench.js';
import X from 'lucide-react/dist/esm/icons/x.js';
import { GitPullRequestIcon as GitPullRequest, HistoryIcon as History } from 'lucide-animated';
import { api, errorText, type Json } from '../lib/api';

interface Props {
  onToast?: (title: string, message?: string) => void;
}

// ── Shape-safe accessors (backend shapes documented per command in forge.rs) ──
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
  const ms = ts > 1e11 ? ts : ts * 1000;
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

function fmtDate(ts: number): string {
  if (!ts) return '—';
  const ms = ts > 1e11 ? ts : ts * 1000;
  return new Date(ms).toLocaleString('fr-FR', { day: '2-digit', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' });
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

function StateBadge({ state }: { state: string }) {
  const map: Record<string, { label: string; color: string }> = {
    open: { label: 'Ouverte', color: '#2f7a5e' },
    merged: { label: 'Fusionnée', color: '#8b7ff0' },
    closed: { label: 'Fermée', color: '#8e8e8a' },
    rejected: { label: 'Rejetée', color: '#f2937c' },
  };
  const m = map[state] ?? { label: state || '—', color: '#8e8e8a' };
  return (
    <span className="depot-chip" style={{ color: m.color, borderColor: m.color, fontWeight: 700, background: 'transparent' }}>
      {m.label}
    </span>
  );
}

function RefChips({ refs }: { refs: Json[] }) {
  if (refs.length === 0) return null;
  return (
    <span style={{ display: 'inline-flex', gap: 4, flexWrap: 'wrap' }}>
      {refs.map((r, i) => {
        const kind = str(r, 'kind', 'remote');
        const cls = kind === 'tag' ? 'ref-tag' : kind === 'branch' ? 'ref-branch' : kind === 'head' ? 'ref-head' : 'ref-remote';
        return (
          <span key={i} className={`depot-ref ${cls}`}>
            {kind === 'tag' ? <Tag size={10} /> : kind === 'head' ? <Code2 size={10} /> : <GitBranch size={10} />}
            {str(r, 'name')}
          </span>
        );
      })}
    </span>
  );
}

/** Structured unified-diff viewer: files -> hunks -> numbered +/- lines. */
function DiffFiles({ files }: { files: Json[] }) {
  const [open, setOpen] = useState<Record<number, boolean>>({});
  if (files.length === 0) {
    return <p className="muted" style={{ padding: 14 }}>Aucun diff structuré (patch absent ou vide).</p>;
  }
  return (
    <div>
      {files.map((f, fi) => {
        const hunks = asList(f, 'hunks');
        const isOpen = open[fi] ?? fi === 0;
        const oldPath = str(f, 'old_path');
        return (
          <div key={fi} className="depot-diff-file">
            <button className="depot-diff-head" onClick={() => setOpen({ ...open, [fi]: !isOpen })}>
              {isOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
              <FileCode2 size={14} />
              <span className="depot-mono" style={{ fontWeight: 600, fontSize: 12.5 }}>{str(f, 'path') || '(fichier)'}</span>
              {oldPath && oldPath !== str(f, 'path') && (
                <span className="muted" style={{ fontSize: 11.5 }}>depuis {oldPath}</span>
              )}
              {pick(f, 'binary') === true && <span className="depot-chip" style={{ fontSize: 10.5 }}>binaire</span>}
              <span style={{ marginLeft: 'auto', fontSize: 12 }}>
                <span className="depot-stat-add">+{num(f, 'additions')}</span>{' '}
                <span className="depot-stat-del">−{num(f, 'deletions')}</span>
              </span>
            </button>
            {isOpen && (
              <div className="depot-diff-body">
                {hunks.length === 0 && (
                  <p className="muted" style={{ padding: '6px 14px', fontSize: 12.5 }}>Pas de hunks texte.</p>
                )}
                {hunks.map((h, hi) => (
                  <div key={hi}>
                    <div className="depot-dl depot-hunk depot-mono">{str(h, 'header')}</div>
                    {asList(h, 'lines').map((l, li) => {
                      const kind = str(l, 'kind', ' ');
                      const cls = kind === '+' ? 'depot-dl-add' : kind === '-' ? 'depot-dl-del' : '';
                      return (
                        <div key={li} className={`depot-dl ${cls}`}>
                          <span className="depot-dg">{kind === '+' ? '' : num(l, 'old_no') || ''}</span>
                          <span className="depot-dg">{kind === '-' ? '' : num(l, 'new_no') || ''}</span>
                          <span className="depot-ds">{kind === ' ' ? '' : kind}</span>
                          <span className="depot-dt">{str(l, 'text') || ' '}</span>
                        </div>
                      );
                    })}
                  </div>
                ))}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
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
.depot-stats{display:flex;gap:6px;flex-wrap:wrap;margin-bottom:12px}
.depot-fchip{display:inline-flex;align-items:center;gap:6px;border:1px solid var(--border,#333333);background:var(--chip,#262626);color:var(--muted,#a9a9a5);border-radius:999px;padding:4px 12px;font-size:12.5px;font-weight:600;cursor:pointer}
.depot-fchip.on{color:var(--text,#ededeb);border-color:#fd8c73;background:#1c1713}
.depot-ref{display:inline-flex;align-items:center;gap:4px;border-radius:999px;padding:0 8px;font-size:11px;font-weight:600;line-height:18px;border:1px solid}
.ref-tag{color:#e8bd62;border-color:#6b5518;background:rgba(232,189,98,.12)}
.ref-branch{color:#7db3f8;border-color:#2c4a73;background:rgba(125,179,248,.10)}
.ref-head{color:#6fd3b0;border-color:#1f5c44;background:rgba(111,211,176,.12)}
.ref-remote{color:#a9a9a5;border-color:#333333;background:#161616}
.depot-diff-file{border-bottom:1px solid var(--border,#262626)}
.depot-diff-file:last-child{border-bottom:0}
.depot-diff-head{display:flex;align-items:center;gap:10px;padding:8px 14px;background:var(--chip,#161616);width:100%;text-align:left;border:0;color:inherit;cursor:pointer;font:inherit}
.depot-diff-body{overflow-x:auto}
.depot-dl{display:flex;min-width:max-content;font-family:ui-monospace,Consolas,monospace;font-size:12px;line-height:1.5}
.depot-dl-add{background:rgba(46,160,67,.16)}
.depot-dl-del{background:rgba(248,81,73,.13)}
.depot-dl:hover{filter:brightness(1.25)}
.depot-dg{flex:0 0 44px;width:44px;text-align:right;padding-right:10px;color:#8e8e8a;user-select:none}
.depot-ds{flex:0 0 18px;text-align:center;user-select:none;color:#8e8e8a}
.depot-dt{white-space:pre}
.depot-hunk{padding:3px 14px;color:#8e8e8a;background:rgba(255,255,255,.03)}
.depot-stat-add{color:#6fd3b0;font-weight:600}
.depot-stat-del{color:#f2937c;font-weight:600}
.depot-blame-row{display:flex;gap:10px;padding:3px 12px;border-bottom:1px solid rgba(255,255,255,.04);font-family:ui-monospace,Consolas,monospace;font-size:12px;line-height:1.55;align-items:baseline;min-width:max-content}
.depot-search{display:flex;gap:8px;flex-wrap:wrap;margin-bottom:12px;align-items:center}
.depot-wt{display:inline-flex;align-items:center;justify-content:center;width:20px;height:20px;border-radius:5px;font-size:11px;font-weight:800;flex:0 0 20px;color:#0b0b0b}
`;

type TabId = 'code' | 'issues' | 'prs' | 'commits' | 'tags' | 'branches' | 'worktree';

export default function Depot({ onToast }: Props) {
  const [tab, setTab] = useState<TabId>('code');
  const [overview, setOverview] = useState<Json | null>(null);
  const [commitRows, setCommitRows] = useState<Json[]>([]);
  const [branchNames, setBranchNames] = useState<string[]>([]);
  const [commitsNote, setCommitsNote] = useState('');
  const [issues, setIssues] = useState<Json[]>([]);
  const [prs, setPrs] = useState<Json[]>([]);
  const [tags, setTags] = useState<Json[]>([]);
  const [branches, setBranches] = useState<Json[]>([]);
  const [worktree, setWorktree] = useState<Json | null>(null);
  const [path, setPath] = useState('');
  const [entries, setEntries] = useState<Json[]>([]);
  const [file, setFile] = useState<Json | null>(null);
  const [blame, setBlame] = useState<Json[] | null>(null);
  const [blameFor, setBlameFor] = useState('');
  const [selIssue, setSelIssue] = useState('');
  const [selPr, setSelPr] = useState('');
  const [selCommit, setSelCommit] = useState('');
  const [commitDetails, setCommitDetails] = useState<Record<string, Json>>({});
  const [prDiffs, setPrDiffs] = useState<Record<string, Json>>({});
  const [wtDiffs, setWtDiffs] = useState<Record<string, Json>>({});
  const [expandedWt, setExpandedWt] = useState('');
  const [issueFilter, setIssueFilter] = useState('open');
  const [prFilter, setPrFilter] = useState('all');
  const [prQ, setPrQ] = useState('');
  const [prRevertsOnly, setPrRevertsOnly] = useState(false);
  const [prNextCursor, setPrNextCursor] = useState<Json | null>(null);
  const [prHasMore, setPrHasMore] = useState(false);
  const [prLoadingMore, setPrLoadingMore] = useState(false);
  const [q, setQ] = useState('');
  const [authorF, setAuthorF] = useState('');
  const [branchF, setBranchF] = useState('');
  const [newTag, setNewTag] = useState('');
  const [newTagTarget, setNewTagTarget] = useState('');
  const [showNew, setShowNew] = useState(false);
  const [nTitle, setNTitle] = useState('');
  const [nBody, setNBody] = useState('');
  const [nLabels, setNLabels] = useState('');
  const [nCriteria, setNCriteria] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [mergeReport, setMergeReport] = useState<string | null>(null);
  const [queue, setQueue] = useState<Json[]>([]);
  const [queueReport, setQueueReport] = useState<string | null>(null);
  const [commentsMap, setCommentsMap] = useState<Record<string, Json[]>>({});
  const [reviewsMap, setReviewsMap] = useState<Record<string, Json[]>>({});
  const [commentDraft, setCommentDraft] = useState('');
  const [reviewDraft, setReviewDraft] = useState('');
  const [clFrom, setClFrom] = useState('');
  const [clTo, setClTo] = useState('');
  const [changelog, setChangelog] = useState<Json | null>(null);
  const [bisGood, setBisGood] = useState('');
  const [bisBad, setBisBad] = useState('HEAD');
  const [bisCmd, setBisCmd] = useState('');
  const [bisResult, setBisResult] = useState<Json | null>(null);
  const [repoGraph, setRepoGraph] = useState<Json | null>(null);

  const ov: Json = overview ?? {};
  const currentIssue = useMemo(() => issues.find((i) => str(i, 'id') === selIssue) ?? null, [issues, selIssue]);
  const currentPr = useMemo(() => prs.find((p) => str(p, 'id') === selPr) ?? null, [prs, selPr]);
  const latestCommit = commitRows[0] ?? null;
  const fileText = file ? str(file, 'text') : '';
  const fileLines = file ? fileText.split('\n') : [];
  const crumbs = path ? path.split('/').filter(Boolean) : [];
  const checksOf = (p: Json): Json => (pick(p, 'checks') as Json) ?? {};
  const criteriaOf = (i: Json): Json[] => asList(i, 'criteria');
  const curPrDiff = currentPr ? prDiffs[str(currentPr, 'id')] : undefined;
  const curComments = (kind: string, id: string) => commentsMap[`${kind}:${id}`] ?? [];
  const curReviews = selPr ? reviewsMap[selPr] ?? [] : [];
  const inQueue = (id: string) => queue.some((x) => str(x, 'pr_id') === id);
  const selDetail = selCommit ? commitDetails[selCommit] : undefined;
  const prsFiltered = prs.filter((p) => {
    if (prFilter !== 'all' && str(p, 'state') !== prFilter) return false;
    if (prRevertsOnly && !str(p, 'title').startsWith('Revert PR #')) return false;
    const needle = prQ.trim().toLowerCase();
    if (needle && !`${str(p, 'title')} ${str(p, 'branch')}`.toLowerCase().includes(needle)) return false;
    return true;
  });
  const wtFiles = asList(worktree, 'files');
  const wtCounts = (pick(worktree, 'counts') as Json) ?? {};
  // Lane assignment for the visual commit graph: each lane expects one specific
  // commit next; a commit inherits the lane that expected it, its first parent
  // keeps the lane, extra parents (merges) open or reuse lanes.
  const graphRows = useMemo(() => {
    const commits = asList(repoGraph, 'commits');
    type PRow = { short: string; lane: number };
    type Row = { hash: string; short: string; subject: string; lane: number; parents: PRow[]; at: number; tips: string[] };
    const expected: string[] = [];
    const freeLane = () => {
      const i = expected.indexOf('');
      if (i >= 0) return i;
      expected.push('');
      return expected.length - 1;
    };
    const tipsByShort = new Map<string, string[]>();
    for (const tip of asList(repoGraph, 'tips')) {
      const sh = str(tip, 'short');
      const nm = str(tip, 'name');
      if (sh && nm) tipsByShort.set(sh, [...(tipsByShort.get(sh) ?? []), nm]);
    }
    const rows: Row[] = [];
    for (const c of commits) {
      const short = str(c, 'short');
      if (!short) continue;
      let lane = expected.indexOf(short);
      if (lane < 0) lane = freeLane();
      const parents = strArr(c, 'parents');
      const prow: PRow[] = [];
      if (parents.length > 0) {
        expected[lane] = parents[0];
        prow.push({ short: parents[0], lane });
      } else {
        expected[lane] = '';
      }
      for (const p of parents.slice(1)) {
        let pl = expected.indexOf(p);
        if (pl < 0) {
          pl = freeLane();
          expected[pl] = p;
        }
        prow.push({ short: p, lane: pl });
      }
      rows.push({ hash: str(c, 'hash'), short, subject: str(c, 'subject'), lane, parents: prow, at: num(c, 'at'), tips: tipsByShort.get(short) ?? [] });
    }
    return { rows, width: Math.max(1, expected.length) };
  }, [repoGraph]);
  const laneColors = ['#2f7a5e', '#8b7ff0', '#c9862b', '#3a7bd5', '#b5527a', '#5e8c2f', '#8e6cc8', '#2b8c8c'];


  const loadTree = useCallback(async (p: string) => {
    const tree = await api.forgeTree(p);
    setPath(str(tree, 'path', p));
    setEntries(asList(tree, 'entries'));
  }, []);

  const loadCommits = useCallback(
    async (opts?: { q?: string; author?: string; branch?: string }) => {
      try {
        const cs = await api.forgeCommits({
          q: opts?.q ?? q,
          author: opts?.author ?? authorF,
          branch: opts?.branch ?? branchF,
          limit: 50,
        });
        setCommitRows(asList(cs, 'commits'));
        setBranchNames(strArr(cs, 'branches'));
        setCommitsNote(str(cs, 'note'));
      } catch (e) {
        setError(errorText(e));
      }
    },
    [q, authorF, branchF],
  );

  const reload = useCallback(async () => {
    try {
      const [o, its, pList, tg, br, wt, fq, rg] = await Promise.all([
        api.forgeOverview(),
        api.forgeIssues(issueFilter || undefined),
        api.forgePrsPage(null, null, 50).catch(() => null),
        api.forgeTags().catch(() => [] as Json[]),
        api.forgeBranches().catch(() => [] as Json[]),
        api.forgeWorktree().catch(() => null),
        api.forgeQueue().catch(() => [] as Json[]),
        api.forgeRepoGraph(150).catch(() => null),
      ]);
      setRepoGraph(rg ?? null);
      setOverview(o ?? null);
      setIssues(asList(its));
      const pageObj = (pList ?? {}) as Json;
      setPrs(asList(pageObj, 'prs').length > 0 ? asList(pageObj, 'prs') : asList(pList));
      setPrNextCursor(pList ? ((pick(pList, 'next_cursor') as Json) ?? null) : null);
      setPrHasMore(pList ? pick(pList, 'has_more') === true : false);
      setTags(asList(tg));
      setBranches(asList(br));
      setWorktree(wt);
      setQueue(Array.isArray(fq) ? (fq as Json[]) : asList(fq));
      await loadCommits();
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, [issueFilter, loadCommits]);

  const loadMorePrs = useCallback(async () => {
    if (!prHasMore || !prNextCursor || prLoadingMore) return;
    setPrLoadingMore(true);
    try {
      const page = await api.forgePrsPage(num(prNextCursor, 'number') || null, str(prNextCursor, 'id') || null, 50);
      const more = asList(page, 'prs');
      setPrs((prev) => {
        const seen = new Set(prev.map((x) => str(x, 'id')));
        return [...prev, ...more.filter((x) => !seen.has(str(x, 'id')))];
      });
      setPrNextCursor((pick(page, 'next_cursor') as Json) ?? null);
      setPrHasMore(pick(page, 'has_more') === true);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setPrLoadingMore(false);
    }
  }, [prHasMore, prNextCursor, prLoadingMore]);

  useEffect(() => {
    void reload();
    void loadTree('').catch((e) => setError(errorText(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (selPr && !prDiffs[selPr]) {
      api
        .forgePrDiff(selPr)
        .then((d) => setPrDiffs((m) => ({ ...m, [selPr]: d })))
        .catch(() => {});
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selPr]);

  useEffect(() => {
    if (!selPr) return;
    api
      .forgePrReviews(selPr)
      .then((r) => setReviewsMap((m) => ({ ...m, [selPr]: asList(r) })))
      .catch(() => {});
    api
      .forgeComments('pr', selPr)
      .then((r) => setCommentsMap((m) => ({ ...m, [`pr:${selPr}`]: asList(r) })))
      .catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selPr]);

  useEffect(() => {
    if (!selIssue) return;
    api
      .forgeComments('issue', selIssue)
      .then((r) => setCommentsMap((m) => ({ ...m, [`issue:${selIssue}`]: asList(r) })))
      .catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selIssue]);

  const openFile = async (p: string) => {
    try {
      setFile(await api.forgeFile(p));
      setBlame(null);
      setBlameFor('');
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const navigate = async (parts: string[]) => {
    setFile(null);
    setBlame(null);
    setBlameFor('');
    await loadTree(parts.join('/')).catch((e) => setError(errorText(e)));
  };

  const toggleBlame = async () => {
    if (!file) return;
    const p = str(file, 'path');
    if (blameFor === p && blame) {
      setBlame(null);
      setBlameFor('');
      return;
    }
    setBusy('blame');
    try {
      const b = await api.forgeFileBlame(p);
      setBlame(asList(b, 'lines'));
      setBlameFor(p);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const act = async (key: string, fn: () => Promise<void>, okMsg?: string) => {
    setBusy(key);
    setError(null);
    try {
      await fn();
      if (okMsg) onToast?.('Dépôt', okMsg);
      await reload();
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
      'Pull request fusionnée (CI verte exigée, commit Jarvis-PR créé).',
    );

  const postComment = (kind: 'pr' | 'issue', id: string) =>
    act(
      'comment',
      async () => {
        await api.forgeCommentAdd(kind, id, commentDraft.trim());
        setCommentDraft('');
        const list = await api.forgeComments(kind, id);
        setCommentsMap((m) => ({ ...m, [`${kind}:${id}`]: asList(list) }));
      },
      'Commentaire publié.',
    );

  const postReview = (id: string, st: string) =>
    act(
      'review',
      async () => {
        await api.forgeReviewAdd(id, st, reviewDraft.trim());
        setReviewDraft('');
        const list = await api.forgePrReviews(id);
        setReviewsMap((m) => ({ ...m, [id]: asList(list) }));
      },
      st === 'approved' ? 'Revue approuvée.' : st === 'changes_requested' ? 'Revue déposée : changements demandés.' : 'Revue déposée.',
    );

  const toggleQueue = (id: string) => {
    const queued = inQueue(id);
    return act(
      queued ? 'qremove' : 'qadd',
      async () => {
        if (queued) {
          await api.forgeQueueRemove(id);
        } else {
          await api.forgeQueueEnqueue(id);
        }
      },
      queued ? 'Retirée de la file de fusion.' : "Enfilée : elle fusionnera dans l'ordre, CI verte à chaque étape.",
    );
  };

  const processQueue = () =>
    act(
      'qprocess',
      async () => {
        const res = await api.forgeQueueProcess();
        const merged = asList(res, 'merged');
        const failed = pick(res, 'failed');
        const failedTxt = failed ? ` · arrêt : ${typeof failed === 'string' ? failed : JSON.stringify(failed)}` : '';
        setQueueReport(`Fusionnées : ${merged.length} · restantes : ${num(res, 'remaining')}${failedTxt}`);
      },
      'File de fusion traitée.',
    );

  const genChangelog = async () => {
    setBusy('cl');
    try {
      setChangelog(await api.forgeChangelog(clFrom.trim() || undefined, clTo.trim() || undefined));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const runBisect = async () => {
    if (!bisGood.trim() || !bisCmd.trim()) {
      setError('Bisect : indique un commit « bon » (tag ou hash) et la commande de test.');
      return;
    }
    setBusy('bisect');
    setBisResult(null);
    try {
      setBisResult(await api.forgeBisect(bisGood.trim(), bisBad.trim() || 'HEAD', bisCmd.trim()));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const doRevert = async (id: string) => {
    if (!window.confirm('Créer une PR de revert (inverse mécanique du commit de fusion) ? Elle sera à relire, puis à fusionner pour annuler.')) return;
    setBusy('revert');
    try {
      const res = await api.forgePrRevert(id);
      onToast?.('Dépôt', `PR de revert #${num(res, 'number')} créée — relis-la puis fusionne pour annuler.`);
      setPrDiffs({});
      await reload();
      setPrFilter('all');
      setSelPr(str(res, 'id'));
      setTab('prs');
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const selectCommit = async (hash: string) => {
    setSelCommit(hash);
    if (!commitDetails[hash]) {
      try {
        const d = await api.forgeCommitDetail(hash);
        setCommitDetails((m) => ({ ...m, [hash]: d }));
      } catch (e) {
        setError(errorText(e));
      }
    }
  };

  const jumpCommit = (hash: string) => {
    setTab('commits');
    void selectCommit(hash);
  };

  const jumpBranch = (name: string) => {
    setBranchF(name);
    setTab('commits');
    void loadCommits({ branch: name });
  };

  const avatarBubble = (name: string) => (
    <span
      style={{
        width: 24,
        height: 24,
        borderRadius: '50%',
        background: avatarColor(name),
        color: '#fff',
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        fontSize: 10,
        fontWeight: 700,
        flexShrink: 0,
      }}
    >
      {initials(name)}
    </span>
  );

  const renderComments = (kind: 'pr' | 'issue', id: string) => {
    const list = curComments(kind, id);
    return (
      <div className="depot-bodybox" style={{ borderTop: '1px solid var(--border,#262626)' }}>
        <strong style={{ fontSize: 13 }}>
          <MessageSquare size={13} /> Commentaires ({list.length})
        </strong>
        {list.length === 0 ? (
          <p className="muted" style={{ margin: '8px 0 0', fontSize: 12.5 }}>
            Aucun commentaire pour l'instant.
          </p>
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 10, marginTop: 10 }}>
            {list.map((c) => (
              <div key={str(c, 'id')} style={{ display: 'flex', gap: 8, alignItems: 'flex-start' }}>
                {avatarBubble(str(c, 'author', '?'))}
                <div style={{ minWidth: 0 }}>
                  <div style={{ fontSize: 12 }}>
                    <strong>{str(c, 'author')}</strong> <span className="muted">· {fmtDate(num(c, 'created_at'))} ({ago(num(c, 'created_at'))})</span>
                  </div>
                  <div style={{ fontSize: 12.5, whiteSpace: 'pre-wrap', marginTop: 2 }}>{str(c, 'body')}</div>
                </div>
              </div>
            ))}
          </div>
        )}
        <div style={{ display: 'flex', gap: 8, marginTop: 12, alignItems: 'flex-start' }}>
          <textarea
            className="input"
            style={{ flex: 1, minHeight: 54 }}
            placeholder="Écrire un commentaire — vérifié, horodaté, conservé dans l'audit…"
            value={commentDraft}
            onChange={(e) => setCommentDraft(e.target.value)}
          />
          <button className="btn" disabled={busy === 'comment' || !commentDraft.trim()} onClick={() => void postComment(kind, id)}>
            <MessageSquare size={14} /> {busy === 'comment' ? 'Envoi…' : 'Commenter'}
          </button>
        </div>
      </div>
    );
  };

  const renderReviews = (id: string, canReview: boolean) => {
    const list = curReviews;
    const colorOf = (st: string) => (st === 'approved' ? '#2f7a5e' : st === 'changes_requested' ? '#f2937c' : '#8e8e8a');
    const labelOf = (st: string) => (st === 'approved' ? 'Approuvée' : st === 'changes_requested' ? 'Changements demandés' : 'Commentaire');
    return (
      <div className="depot-bodybox" style={{ borderTop: '1px solid var(--border,#262626)' }}>
        <strong style={{ fontSize: 13 }}>
          <Eye size={13} /> Revues de code ({list.length})
        </strong>
        {list.length === 0 ? (
          <p className="muted" style={{ margin: '8px 0 0', fontSize: 12.5 }}>
            Aucune revue pour l'instant.
          </p>
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8, marginTop: 10 }}>
            {list.map((r) => (
              <div key={str(r, 'id')} style={{ fontSize: 12.5 }}>
                <span className="depot-chip" style={{ fontSize: 11, color: colorOf(str(r, 'state')), borderColor: colorOf(str(r, 'state')) }}>
                  {labelOf(str(r, 'state'))}
                </span>{' '}
                <strong>{str(r, 'reviewer')}</strong> <span className="muted">· {fmtDate(num(r, 'created_at'))}</span>
                {str(r, 'body') && <div style={{ whiteSpace: 'pre-wrap', marginTop: 3 }}>{str(r, 'body')}</div>}
              </div>
            ))}
          </div>
        )}
        {canReview && (
          <>
            <div style={{ display: 'flex', gap: 8, marginTop: 12, alignItems: 'flex-start' }}>
              <textarea
                className="input"
                style={{ flex: 1, minHeight: 54 }}
                placeholder="Motif de la revue (recommandé)…"
                value={reviewDraft}
                onChange={(e) => setReviewDraft(e.target.value)}
              />
              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                <button className="btn" disabled={busy === 'review'} onClick={() => void postReview(id, 'approved')}>
                  <Check size={14} /> Approuver
                </button>
                <button className="btn" disabled={busy === 'review'} onClick={() => void postReview(id, 'changes_requested')}>
                  <Ban size={14} /> Changements demandés
                </button>
                <button className="btn" disabled={busy === 'review'} onClick={() => void postReview(id, 'commented')}>
                  <MessageSquare size={14} /> Commenter
                </button>
              </div>
            </div>
            <p className="muted" style={{ fontSize: 12, marginTop: 8 }}>
              Si le réglage « revue requise » est actif (forge.require_review=1), la fusion exige au moins une approbation sans
              demande de changements plus récente.
            </p>
          </>
        )}
      </div>
    );
  };


  const toggleWt = async (p: string) => {
    const next = expandedWt === p ? '' : p;
    setExpandedWt(next);
    if (next && !wtDiffs[p]) {
      try {
        const d = await api.forgeWorktreeFileDiff(p);
        setWtDiffs((m) => ({ ...m, [p]: d }));
      } catch (e) {
        setError(errorText(e));
      }
    }
  };

  const copyHash = async (h: string) => {
    try {
      await navigator.clipboard.writeText(h);
      onToast?.('Dépôt', 'Hash copié dans le presse-papiers.');
    } catch {
      /* clipboard indisponible dans ce contexte */
    }
  };

  const uncommitted = num(ov, 'uncommitted_changes');

  return (
    <div className="view cb-page" style={{ height: '100%', overflowY: 'auto', paddingBottom: 28 }}>
      <style>{STYLE}</style>
      <header className="cb-pagehead">
        <div>
          <h1 className="cb-pagetitle">Dépôt</h1>
          <div className="cb-pagesub">
            {str(ov, 'repo') || '…'} — le code de Jarvis comme sur GitHub : fichiers, issues, pull
            requests, commits précis, tags, branches et diffs structurés. Rien ne fusionne sans toi.
          </div>
        </div>
        <div className="cb-pageactions">
          {str(ov, 'branch') && (
            <span className="depot-chip"><GitBranch size={12} /> {str(ov, 'branch')}</span>
          )}
          <button className="depot-chip" style={{ cursor: 'pointer' }} onClick={() => setTab('worktree')}>
            <Wrench size={12} /> {uncommitted} fichier(s) non commité(s)
          </button>
          <button className="btn" onClick={() => void reload()}>Actualiser</button>
        </div>
      </header>

      {error && <div className="notice notice-error">{error}</div>}

      <div className="depot-stats">
        <button className="depot-chip" style={{ cursor: 'pointer' }} onClick={() => setTab('issues')}>
          <CircleDot size={12} color="#2f7a5e" /> Issues : {num(ov, 'issues_open')} ouvertes · {num(ov, 'issues_closed')} fermées · {num(ov, 'issues_rejected')} rejetées
        </button>
        <button className="depot-chip" style={{ cursor: 'pointer' }} onClick={() => setTab('prs')}>
          <GitPullRequest size={12} /> PR : {num(ov, 'prs_open')} ouvertes · {num(ov, 'prs_merged')} mergées · {num(ov, 'prs_rejected')} rejetées
        </button>
        <button className="depot-chip" style={{ cursor: 'pointer' }} onClick={() => setTab('tags')}>
          <Tag size={12} color="#e8bd62" /> {num(ov, 'tags_count')} tags
        </button>
        <button className="depot-chip" style={{ cursor: 'pointer' }} onClick={() => setTab('branches')}>
          <GitBranch size={12} color="#7db3f8" /> {num(ov, 'branches_count')} branches
        </button>
      </div>

      <div className="depot-tabs">
        <button className={`depot-tab${tab === 'code' ? ' on' : ''}`} onClick={() => setTab('code')}>
          <Code2 size={15} /> Code
        </button>
        <button className={`depot-tab${tab === 'issues' ? ' on' : ''}`} onClick={() => setTab('issues')}>
          <CircleDot size={15} /> Problèmes
          <span className="count">{num(ov, 'issues_open')}</span>
        </button>
        <button className={`depot-tab${tab === 'prs' ? ' on' : ''}`} onClick={() => setTab('prs')}>
          <GitPullRequest size={15} /> Pull requests
          <span className="count">{num(ov, 'prs_open')}</span>
        </button>
        <button className={`depot-tab${tab === 'commits' ? ' on' : ''}`} onClick={() => setTab('commits')}>
          <History size={15} /> Commits
        </button>
        <button className={`depot-tab${tab === 'tags' ? ' on' : ''}`} onClick={() => setTab('tags')}>
          <Tag size={15} /> Tags
          <span className="count">{num(ov, 'tags_count')}</span>
        </button>
        <button className={`depot-tab${tab === 'branches' ? ' on' : ''}`} onClick={() => setTab('branches')}>
          <GitBranch size={15} /> Branches
          <span className="count">{num(ov, 'branches_count')}</span>
        </button>
        <button className={`depot-tab${tab === 'worktree' ? ' on' : ''}`} onClick={() => setTab('worktree')}>
          <Wrench size={15} /> Modifications
          {uncommitted > 0 && <span className="count">{uncommitted}</span>}
        </button>
      </div>

      <DepotBoundary>
      {tab === 'code' && (
        <div>
          {latestCommit && (
            <div
              className="depot-box"
              style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '9px 14px', marginBottom: 14, cursor: 'pointer' }}
              title="Voir le commit en détail"
              onClick={() => jumpCommit(str(latestCommit, 'hash'))}
            >
              <span className="depot-avatar" style={{ background: avatarColor(str(latestCommit, 'author')) }}>
                {initials(str(latestCommit, 'author'))}
              </span>
              <strong style={{ fontSize: 13.5 }}>{str(latestCommit, 'author')}</strong>
              <span style={{ fontSize: 13.5, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {str(latestCommit, 'subject')}
              </span>
              <RefChips refs={asList(latestCommit, 'refs')} />
              <span className="muted" style={{ fontSize: 12 }}>{ago(num(latestCommit, 'at'))}</span>
              <span style={{ marginLeft: 'auto', fontSize: 12, flex: '0 0 auto' }}>
                <span className="depot-stat-add">+{num(latestCommit, 'additions')}</span>{' '}
                <span className="depot-stat-del">−{num(latestCommit, 'deletions')}</span>
              </span>
              <span className="depot-chip depot-mono">{str(latestCommit, 'short')}</span>
            </div>
          )}
          <div className="depot-grid">
            <div className="depot-box depot-scroll">
              <div className="depot-crumb">
                <button onClick={() => void navigate([])}>{str(ov, 'repo', 'racine')}</button>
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
                    <span style={{ marginLeft: 'auto' }}>
                      <button className="btn" disabled={busy === 'blame'} onClick={() => void toggleBlame()}>
                        <History size={13} /> {blame && blameFor === str(file, 'path') ? 'Masquer le blame' : 'Blame'}
                      </button>
                    </span>
                  </div>
                  {blame && blameFor === str(file, 'path') ? (
                    <div className="depot-code">
                      {blame.length === 0 && <p className="muted" style={{ padding: 16 }}>Aucun blame (fichier non suivi par git ?).</p>}
                      {blame.map((l) => (
                        <div key={num(l, 'line')} className="depot-blame-row" title={`${str(l, 'summary')} — ${fmtDate(num(l, 'at'))}`}>
                          <span className="depot-lno" style={{ paddingRight: 0 }}>{num(l, 'line')}</span>
                          <span className="depot-mono" style={{ color: '#7db3f8', flex: '0 0 auto' }}>{str(l, 'short')}</span>
                          <span style={{ flex: '0 0 auto', color: '#ededeb' }}>{str(l, 'author')}</span>
                          <span className="muted" style={{ flex: '0 0 auto' }}>{ago(num(l, 'at'))}</span>
                          <span className="depot-ltxt">{str(l, 'text') || ' '}</span>
                        </div>
                      ))}
                    </div>
                  ) : pick(file, 'text') === undefined ? (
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
                  Choisis un fichier dans l'arborescence pour le lire ici (blame inclus). Le dossier du dépôt est
                  paramétrable via le paramètre « my-jarvis.repo » ; Jarvis ne sort jamais de ce dossier.
                </p>
              )}
            </div>
          </div>
        </div>
      )}

      {tab === 'issues' && (
        <div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 12, flexWrap: 'wrap' }}>
            {([
              ['open', `Ouvertes · ${num(ov, 'issues_open')}`],
              ['closed', `Fermées · ${num(ov, 'issues_closed')}`],
              ['rejected', `Rejetées · ${num(ov, 'issues_rejected')}`],
              ['', 'Toutes'],
            ] as [string, string][]).map(([v, label]) => (
              <button key={v || 'all'} className={`depot-fchip${issueFilter === v ? ' on' : ''}`} onClick={() => setIssueFilter(v)}>
                {label}
              </button>
            ))}
            <button className="btn btn-primary" style={{ marginLeft: 'auto' }} onClick={() => setShowNew((v) => !v)}>
              <Plus size={14} /> Nouvelle issue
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
              {issues.length === 0 && <p className="muted" style={{ padding: 14 }}>Aucune issue dans ce filtre. Les échecs du worker de nuit en ouvrent automatiquement.</p>}
              {issues.map((i) => {
                const id = str(i, 'id');
                const st = str(i, 'state');
                const color = st === 'open' ? '#2f7a5e' : st === 'rejected' ? '#f2937c' : '#a9a9a5';
                return (
                  <button key={id} className={`depot-row${selIssue === id ? ' sel' : ''}`} onClick={() => setSelIssue(id)}>
                    <CircleDot size={16} color={color} style={{ flex: '0 0 auto' }} />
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
                        <StateBadge state={st} />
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
                      {str(currentIssue, 'title')} <span className="muted">#{num(currentIssue, 'number')}</span>{' '}
                      <StateBadge state={str(currentIssue, 'state')} />
                    </h3>
                    <p className="muted" style={{ fontSize: 12.5, margin: 0 }}>
                      par {str(currentIssue, 'author')} · créée {fmtDate(num(currentIssue, 'created_at'))} ({ago(num(currentIssue, 'created_at'))})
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
                  {prs.filter((p) => str(p, 'issue_id') === str(currentIssue, 'id')).length > 0 && (
                    <div style={{ padding: '0 16px 10px' }}>
                      <strong style={{ fontSize: 13 }}>Pull requests liées</strong>
                      <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', marginTop: 7 }}>
                        {prs
                          .filter((p) => str(p, 'issue_id') === str(currentIssue, 'id'))
                          .map((p) => (
                            <button
                              key={str(p, 'id')}
                              className="depot-chip"
                              style={{ cursor: 'pointer' }}
                              onClick={() => {
                                setTab('prs');
                                setPrFilter('all');
                                setSelPr(str(p, 'id'));
                              }}
                            >
                              <GitPullRequest size={11} /> #{num(p, 'number')} {str(p, 'title')} · {str(p, 'state')}
                            </button>
                          ))}
                      </div>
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
                  {renderComments('issue', str(currentIssue, 'id'))}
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
          <div className="depot-box" style={{ padding: '12px 14px', marginBottom: 12 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
              <strong style={{ fontSize: 13 }}>
                <ListOrdered size={14} /> File de fusion ({queue.length})
              </strong>
              <span className="muted" style={{ fontSize: 12 }}>
                Ordre strict d'enfilement · CI re-vérifiée à chaque fusion · arrêt au premier échec
              </span>
              <button className="btn btn-primary" style={{ marginLeft: 'auto' }} disabled={busy === 'qprocess' || queue.length === 0} onClick={() => void processQueue()}>
                <Play size={14} /> {busy === 'qprocess' ? 'Traitement en cours…' : 'Fusionner la file'}
              </button>
            </div>
            {queueReport && (
              <div className="depot-mono" style={{ marginTop: 8, fontSize: 12 }}>
                {queueReport}
              </div>
            )}
            {queue.length > 0 ? (
              <ol style={{ margin: '10px 0 0', paddingLeft: 24, fontSize: 12.5, display: 'flex', flexDirection: 'column', gap: 5 }}>
                {queue.map((x) => (
                  <li key={str(x, 'pr_id')}>
                    <button
                      style={{ cursor: 'pointer', textDecoration: 'underline', background: 'none', border: 'none', color: 'inherit', font: 'inherit', padding: 0 }}
                      onClick={() => setSelPr(str(x, 'pr_id'))}
                    >
                      #{num(x, 'number')} {str(x, 'title')}
                    </button>{' '}
                    <span className="muted">({str(x, 'state')})</span>{' '}
                    <button className="btn" style={{ padding: '1px 8px', fontSize: 11 }} disabled={busy === 'qremove'} onClick={() => void toggleQueue(str(x, 'pr_id'))}>
                      <X size={11} /> Retirer
                    </button>
                  </li>
                ))}
              </ol>
            ) : (
              <p className="muted" style={{ margin: '8px 0 0', fontSize: 12.5 }}>
                File vide — enfiler une PR depuis son détail pour fusionner dans l'ordre, CI verte à chaque étape.
              </p>
            )}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 12, flexWrap: 'wrap' }}>
            {([
              ['all', 'Toutes'],
              ['open', `Ouvertes · ${num(ov, 'prs_open')}`],
              ['merged', `Mergées · ${num(ov, 'prs_merged')}`],
              ['closed', `Fermées · ${num(ov, 'prs_closed')}`],
              ['rejected', `Rejetées · ${num(ov, 'prs_rejected')}`],
            ] as [string, string][]).map(([v, label]) => (
              <button key={v} className={`depot-fchip${prFilter === v ? ' on' : ''}`} onClick={() => setPrFilter(v)}>
                {label}
              </button>
            ))}
            <span className="muted" style={{ fontSize: 12.5, marginLeft: 'auto' }}>
              Rien ne fusionne sans toi, et rien ne fusionne si la CI locale est rouge.
            </span>
          </div>
          <div className="depot-search">
            <input className="input" style={{ flex: '1 1 220px', minWidth: 180 }} placeholder="Filtrer les PR (titre, branche)…" value={prQ} onChange={(e) => setPrQ(e.target.value)} />
            <button className={`depot-fchip${prRevertsOnly ? ' on' : ''}`} onClick={() => setPrRevertsOnly((v) => !v)}>Reverts uniquement</button>
            <span className="muted" style={{ fontSize: 12.5 }}>{prsFiltered.length} / {prs.length} PR affichées</span>
          </div>
          {prHasMore && (
            <div style={{ margin: '0 0 10px' }}>
              <button className="depot-fchip" onClick={() => void loadMorePrs()} disabled={prLoadingMore}>
                {prLoadingMore ? 'Chargement…' : 'Charger plus de PR'}
              </button>
            </div>
          )}
          <div className="depot-grid">
            <div className="depot-box depot-scroll">
              {prsFiltered.length === 0 && <p className="muted" style={{ padding: 14 }}>Aucune pull request dans ce filtre. Quand le worker de nuit valide un travail, sa proposition arrive ici.</p>}
              {prsFiltered.map((p) => {
                const id = str(p, 'id');
                const st = str(p, 'state');
                const color = st === 'merged' ? '#8b7ff0' : st === 'rejected' ? '#f2937c' : st === 'closed' ? '#8e8e8a' : '#2f7a5e';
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
                        <StateBadge state={st} />
                        {asList(p, 'reverted_by').length > 0 && (
                          <span className="depot-chip" style={{ fontSize: 10.5 }}>annulée par {asList(p, 'reverted_by').map((x) => `#${String(x)}`).join(', ')}</span>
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
                      {str(currentPr, 'title')} <span className="muted">#{num(currentPr, 'number')}</span>{' '}
                      <StateBadge state={str(currentPr, 'state')} />
                    </h3>
                    <p className="muted" style={{ fontSize: 12.5, margin: 0 }}>
                      par {str(currentPr, 'primary_provider')}
                      {str(currentPr, 'critic_provider') ? ` · relue par ${str(currentPr, 'critic_provider')}` : ''}
                      {str(currentPr, 'branch') ? ` · branche ${str(currentPr, 'branch')}` : ''}
                      {str(currentPr, 'created_at') ? ` · ouverte ${fmtDate(num(currentPr, 'created_at'))}` : ''}
                      {str(currentPr, 'issue_id') ? ` · issue liée ${str(currentPr, 'issue_id')}` : ''}
                      {num(currentPr, 'reverts_number') > 0 ? ` · annule la PR #${num(currentPr, 'reverts_number')}` : ''}
                      {asList(currentPr, 'reverted_by').length > 0 ? ` · annulée par ${asList(currentPr, 'reverted_by').map((x) => `#${String(x)}`).join(', ')}` : ''}
                      {str(currentPr, 'cycle_id') ? ` · cycle de nuit ${str(currentPr, 'cycle_id').slice(0, 8)}` : ''}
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
                      {pick(checksOf(currentPr), 'patch_is_diff') !== undefined && (
                        <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                          {pick(checksOf(currentPr), 'patch_is_diff') === true ? (
                            <Check size={14} color="#2f7a5e" />
                          ) : (
                            <AlertTriangle size={14} color="#e8bd62" />
                          )}
                          <span>
                            {pick(checksOf(currentPr), 'patch_is_diff') === true
                              ? 'Patch : vrai diff unifié'
                              : 'Patch : texte libre (aucun diff à appliquer)'}
                            {str(currentPr, 'state') === 'merged' &&
                              (pick(checksOf(currentPr), 'patch_applied') === true
                                ? ' — appliqué et commité à la fusion'
                                : ' — fusionnée sans application de patch')}
                          </span>
                        </div>
                      )}
                      {num(checksOf(currentPr), 'revert_of') > 0 && (
                        <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                          <RotateCcw size={14} color="#7db3f8" />
                          <span>Revert automatique de la PR #{num(checksOf(currentPr), 'revert_of')} (commit {str(checksOf(currentPr), 'revert_commit').slice(0, 7)})</span>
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
                  <div style={{ padding: '0 16px 10px' }}>
                    <strong style={{ fontSize: 13 }}>
                      Diff structuré
                      {curPrDiff
                        ? ` — ${asList(curPrDiff, 'files').length} fichier(s) · +${num(curPrDiff, 'additions')} −${num(curPrDiff, 'deletions')}${pick(curPrDiff, 'truncated') === true ? ' · tronqué' : ''}`
                        : ' (chargement…)'}
                    </strong>
                    <div className="depot-box" style={{ marginTop: 8 }}>
                      {curPrDiff ? (
                        <DiffFiles files={asList(curPrDiff, 'files')} />
                      ) : (
                        <p className="muted" style={{ padding: 14 }}>Analyse du diff en cours…</p>
                      )}
                    </div>
                  </div>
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
                      <button
                        className="btn"
                        disabled={busy === 'rejectpr'}
                        onClick={() => {
                          const reason = window.prompt('Motif du refus (conservé dans l’audit) :', '');
                          if (reason === null) return;
                          void act('rejectpr', async () => { await api.forgePrReject(str(currentPr, 'id'), reason); }, 'Pull request refusée : PR, issue et job marqués rejetés.');
                        }}
                      >
                        <Ban size={14} /> {busy === 'rejectpr' ? 'Refus…' : 'Refuser'}
                      </button>
                      <button
                        className="btn"
                        disabled={busy === 'qadd' || busy === 'qremove'}
                        onClick={() => void toggleQueue(str(currentPr, 'id'))}
                      >
                        <ListOrdered size={14} /> {inQueue(str(currentPr, 'id')) ? 'Retirer de la file de fusion' : 'Enfiler (fusion séquentielle)'}
                      </button>
                    </div>
                  )}
                  {str(currentPr, 'state') === 'merged' && (
                    <div className="depot-actions">
                      <button className="btn" disabled={busy === 'revert'} onClick={() => void doRevert(str(currentPr, 'id'))}>
                        <RotateCcw size={14} /> {busy === 'revert' ? 'Revert en cours…' : `Revert (PR inverse #${num(currentPr, 'number')})`}
                      </button>
                      <span className="muted" style={{ fontSize: 12.5 }}>
                        Le revert est une nouvelle PR relue avant fusion — l'arbre vivant n'est jamais touché directement.
                      </span>
                    </div>
                  )}
                  {str(currentPr, 'state') === 'rejected' && (
                    <div className="depot-bodybox" style={{ borderTop: '1px solid var(--border,#262626)' }}>
                      <strong style={{ fontSize: 13 }}>Refusée par le propriétaire</strong>
                      <div className="depot-mono" style={{ whiteSpace: 'pre-wrap', marginTop: 6, fontSize: 12 }}>{str(checksOf(currentPr), 'rejected_reason') || '(sans motif)'}</div>
                    </div>
                  )}
                  {str(currentPr, 'state') === 'merged' && str(checksOf(currentPr), 'apply_report') && (
                    <div className="depot-bodybox" style={{ borderTop: '1px solid var(--border,#262626)' }}>
                      <strong style={{ fontSize: 13 }}>Résultat de la fusion</strong>
                      <div className="depot-mono" style={{ whiteSpace: 'pre-wrap', marginTop: 6, fontSize: 12 }}>{str(checksOf(currentPr), 'apply_report')}</div>
                    </div>
                  )}
                  {renderReviews(str(currentPr, 'id'), str(currentPr, 'state') === 'open')}
                  {renderComments('pr', str(currentPr, 'id'))}
                </>
              ) : (
                <p className="muted" style={{ padding: 22 }}>Sélectionne une pull request pour lire son diff structuré et décider.</p>
              )}
            </div>
          </div>
        </div>
      )}

      {tab === 'commits' && (
        <div>
          <div className="depot-search">
            <input className="input" style={{ width: 230 }} placeholder="Rechercher dans les messages…" value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') void loadCommits(); }} />
            <input className="input" style={{ width: 190 }} placeholder="Auteur…" value={authorF} onChange={(e) => setAuthorF(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') void loadCommits(); }} />
            <select className="input" style={{ width: 210 }} value={branchF} onChange={(e) => setBranchF(e.target.value)}>
              <option value="">Toutes les branches</option>
              {branchNames.map((b) => (
                <option key={b} value={b}>{b}</option>
              ))}
            </select>
            <button className="btn btn-primary" onClick={() => void loadCommits()}>
              <Search size={14} /> Rechercher
            </button>
            {(q || authorF || branchF) && (
              <button className="btn" onClick={() => { setQ(''); setAuthorF(''); setBranchF(''); void loadCommits({ q: '', author: '', branch: '' }); }}>
                Réinitialiser
              </button>
            )}
          </div>
          {commitsNote && <div className="notice" style={{ marginBottom: 12 }}>{commitsNote}</div>}
          <div className="depot-box" style={{ padding: '12px 14px', marginBottom: 12 }}>
            <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
              <strong style={{ fontSize: 13 }}>
                <ScrollText size={14} /> Changelog entre refs
              </strong>
              <input className="input" style={{ width: 170 }} placeholder="Depuis (ex. v1.0) — vide = 50 derniers" value={clFrom} onChange={(e) => setClFrom(e.target.value)} />
              <input className="input" style={{ width: 170 }} placeholder="Jusqu'à (défaut HEAD)" value={clTo} onChange={(e) => setClTo(e.target.value)} />
              <button className="btn" disabled={busy === 'cl'} onClick={() => void genChangelog()}>
                <Play size={14} /> {busy === 'cl' ? 'Génération…' : 'Générer'}
              </button>
              <span className="muted" style={{ fontSize: 12 }}>
                Chaque commit est enrichi de sa PR Jarvis-PR et du fournisseur qui l'a produite.
              </span>
            </div>
            {changelog && (
              <pre className="depot-mono" style={{ margin: '10px 0 0', fontSize: 12, whiteSpace: 'pre-wrap', maxHeight: 300, overflowY: 'auto' }}>
                {str(changelog, 'text')}
              </pre>
            )}
          </div>
          <div className="depot-box" style={{ padding: '12px 14px', marginBottom: 12 }}>
            <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
              <strong style={{ fontSize: 13 }}>Bisection automatique</strong>
              <input className="input depot-mono" style={{ width: 190 }} placeholder="Bon (tag ou hash)" value={bisGood} onChange={(e) => setBisGood(e.target.value)} />
              <input className="input depot-mono" style={{ width: 150 }} placeholder="Mauvais (défaut HEAD)" value={bisBad} onChange={(e) => setBisBad(e.target.value)} />
              <input
                className="input"
                style={{ flex: '1 1 260px' }}
                placeholder="Commande de test : code 0 = bon, 125 = ignoré, autre = mauvais"
                value={bisCmd}
                onChange={(e) => setBisCmd(e.target.value)}
              />
              <button className="btn btn-primary" disabled={busy === 'bisect'} onClick={() => void runBisect()}>
                <Play size={14} /> {busy === 'bisect' ? 'Bisect en cours…' : 'Lancer la bisect'}
              </button>
            </div>
            <p className="muted" style={{ fontSize: 12, margin: '8px 0 0' }}>
              Chaque palier est testé dans un worktree temporaire détaché — ton arbre vivant, ton index et ta branche ne sont jamais déplacés.
            </p>
            {bisResult && (
              <div style={{ marginTop: 8, fontSize: 12.5 }}>
                <strong>Premier mauvais commit :</strong>{' '}
                <button
                  className="depot-chip depot-mono"
                  style={{ cursor: 'pointer' }}
                  title="Voir le commit coupable"
                  onClick={() => void jumpCommit(str(bisResult, 'culprit'))}
                >
                  {str(bisResult, 'short')}
                </button>{' '}
                — {str(bisResult, 'subject')}{' '}
                <span className="muted">
                  ({str(bisResult, 'author')}, {num(bisResult, 'probes')} palier(s) testé(s)
                  {asList(bisResult, 'skipped').length > 0 ? `, ${asList(bisResult, 'skipped').length} ignoré(s)` : ''})
                </span>
              </div>
            )}
          </div>


          {graphRows.rows.length > 0 && (
            <div className="depot-box" style={{ padding: '12px 14px', marginBottom: 12 }}>
              <strong style={{ fontSize: 13 }}>Graphe des commits — branches & fusions</strong>
              <span className="muted" style={{ fontSize: 12, marginLeft: 8 }}>
                {graphRows.rows.length} commits · chaque point est un commit (clique pour le détail) · les gros points sont des fusions · étiquettes de branches/tags et dates relatives à droite
              </span>
              <div style={{ overflowX: 'auto', marginTop: 8 }}>
                <svg width={graphRows.width * 16 + 8 + 480} height={graphRows.rows.length * 20 + 20} style={{ display: 'block' }}>
                  {graphRows.rows.map((r, i) => {
                    const y = i * 20 + 10;
                    const x = r.lane * 16 + 8;
                    const color = laneColors[r.lane % laneColors.length];
                    return (
                      <g key={r.hash}>
                        {r.parents.map((p) => (
                          <line
                            key={p.short}
                            x1={x}
                            y1={y}
                            x2={p.lane * 16 + 8}
                            y2={y + 20}
                            stroke={laneColors[p.lane % laneColors.length]}
                            strokeWidth={1.6}
                            opacity={0.75}
                          />
                        ))}
                        <circle
                          cx={x}
                          cy={y}
                          r={r.parents.length > 1 ? 5 : 3.5}
                          fill={color}
                          stroke={selCommit === r.hash ? '#fff' : color}
                          strokeWidth={selCommit === r.hash ? 2 : 1}
                          style={{ cursor: 'pointer' }}
                          onClick={() => void selectCommit(r.hash)}
                        >
                          <title>{`${r.short} — ${r.subject}`}</title>
                        </circle>
                        <text x={graphRows.width * 16 + 16} y={y + 3.5} fontSize={10.5} fill="#8b93a7">
                          {r.tips.length > 0 && <tspan fill={color} fontWeight={700}>{r.tips.join(' ') + '  '}</tspan>}
                          <tspan opacity={0.75}>{r.short}</tspan>
                          <tspan>{`  ${r.subject.length > 52 ? r.subject.slice(0, 52) + '…' : r.subject}`}</tspan>
                          <tspan opacity={0.65}>{`  ·  ${ago(r.at)}`}</tspan>
                        </text>
                      </g>
                    );
                  })}
                </svg>
              </div>
            </div>
          )}
          {selCommit && (
            <div className="depot-box" style={{ marginBottom: 14 }}>
              {selDetail ? (
                <>
                  <div style={{ padding: '14px 16px 4px', display: 'flex', gap: 10, alignItems: 'flex-start' }}>
                    <span style={{ minWidth: 0, flex: 1 }}>
                      <h3 style={{ margin: '0 0 4px', fontSize: 16 }}>{str(selDetail, 'subject')}</h3>
                      <p className="muted" style={{ fontSize: 12.5, margin: 0 }}>
                        {str(selDetail, 'author')} &lt;{str(selDetail, 'email')}&gt; · {fmtDate(num(selDetail, 'at'))} ({ago(num(selDetail, 'at'))})
                      </p>
                    </span>
                    <button className="btn" onClick={() => setSelCommit('')} title="Fermer le détail">
                      <X size={14} />
                    </button>
                  </div>
                  <div style={{ padding: '6px 16px', display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
                    <span className="depot-chip depot-mono" title={str(selDetail, 'hash')}>
                      {str(selDetail, 'hash')}
                      <button className="btn" style={{ padding: '0 2px' }} title="Copier le hash complet" onClick={() => void copyHash(str(selDetail, 'hash'))}>
                        <Copy size={11} />
                      </button>
                    </span>
                    <span className="depot-chip" style={{ fontSize: 12 }}>
                      <span className="depot-stat-add">+{num(selDetail, 'additions')}</span>
                      <span className="depot-stat-del">−{num(selDetail, 'deletions')}</span> · {asList(selDetail, 'files').length} fichier(s)
                      {pick(selDetail, 'truncated') === true ? ' · diff tronqué' : ''}
                    </span>
                    {strArr(selDetail, 'tags').map((t) => (
                      <span key={t} className="depot-ref ref-tag"><Tag size={10} />{t}</span>
                    ))}
                    {strArr(selDetail, 'branches').map((b) => (
                      <span key={b} className="depot-ref ref-branch"><GitBranch size={10} />{b}</span>
                    ))}
                  </div>
                  {strArr(selDetail, 'parents').length > 0 && (
                    <div style={{ padding: '2px 16px', display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
                      <span className="muted" style={{ fontSize: 12 }}>Parent(s) :</span>
                      {strArr(selDetail, 'parents').map((p) => (
                        <button key={p} className="depot-chip depot-mono" style={{ cursor: 'pointer' }} title={`Voir le commit ${p}`} onClick={() => void selectCommit(p)}>
                          {p.slice(0, 7)}
                        </button>
                      ))}
                    </div>
                  )}
                  {str(selDetail, 'body') && (
                    <div className="depot-bodybox" style={{ paddingTop: 8 }}>{str(selDetail, 'body')}</div>
                  )}
                  {asList(selDetail, 'files').length > 0 && (
                    <div style={{ padding: '0 16px 10px' }}>
                      <strong style={{ fontSize: 13 }}>Fichiers touchés</strong>
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 3, marginTop: 6 }}>
                        {asList(selDetail, 'files').map((f, fi) => (
                          <div key={fi} style={{ display: 'flex', gap: 10, alignItems: 'center', fontSize: 12.5 }}>
                            <span className="depot-mono" style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                              {str(f, 'old_path') ? `${str(f, 'old_path')} → ${str(f, 'path')}` : str(f, 'path')}
                            </span>
                            {pick(f, 'binary') === true ? (
                              <span className="depot-chip" style={{ fontSize: 10.5 }}>binaire</span>
                            ) : (
                              <span style={{ fontSize: 12 }}>
                                <span className="depot-stat-add">+{num(f, 'additions')}</span>{' '}
                                <span className="depot-stat-del">−{num(f, 'deletions')}</span>
                              </span>
                            )}
                          </div>
                        ))}
                      </div>
                    </div>
                  )}
                  <div style={{ padding: '0 16px 12px' }}>
                    <strong style={{ fontSize: 13 }}>Diff du commit</strong>
                    <div className="depot-box" style={{ marginTop: 8 }}>
                      <DiffFiles files={asList(selDetail, 'diff')} />
                    </div>
                  </div>
                </>
              ) : (
                <p className="muted" style={{ padding: 18 }}>Chargement du détail du commit {selCommit.slice(0, 12)}…</p>
              )}
            </div>
          )}

          <div className="depot-box depot-scroll">
            {commitRows.length === 0 && <p className="muted" style={{ padding: 14 }}>Aucun commit trouvé (le dépôt est-il initialisé avec git ?).</p>}
            {commitRows.map((c) => (
              <button key={str(c, 'hash')} className={`depot-row${selCommit === str(c, 'hash') ? ' sel' : ''}`} onClick={() => void selectCommit(str(c, 'hash'))}>
                <span className="depot-avatar" style={{ background: avatarColor(str(c, 'author')) }}>
                  {initials(str(c, 'author'))}
                </span>
                <span style={{ minWidth: 0, flex: 1 }}>
                  <span style={{ fontWeight: 600, fontSize: 13.5 }}>{str(c, 'subject')}</span>{' '}
                  <span className="muted" style={{ fontSize: 12 }}>
                    {str(c, 'author')} · {ago(num(c, 'at'))}
                  </span>
                  <span style={{ display: 'flex', gap: 6, marginTop: 3, flexWrap: 'wrap', alignItems: 'center' }}>
                    <RefChips refs={asList(c, 'refs')} />
                    <span className="muted" style={{ fontSize: 11.5 }}>
                      <span className="depot-stat-add">+{num(c, 'additions')}</span>{' '}
                      <span className="depot-stat-del">−{num(c, 'deletions')}</span> · {num(c, 'files_changed')} fichier(s)
                    </span>
                  </span>
                </span>
                <span className="depot-chip depot-mono" style={{ flex: '0 0 auto' }}>{str(c, 'short')}</span>
              </button>
            ))}
          </div>
        </div>
      )}

      {tab === 'tags' && (
        <div>
          <div className="depot-box" style={{ padding: 14, marginBottom: 14 }}>
            <strong style={{ fontSize: 13.5 }}>Créer un tag</strong>
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginTop: 10 }}>
              <input className="input" style={{ width: 220 }} placeholder="Nom du tag (ex : v1.2.0)" value={newTag} onChange={(e) => setNewTag(e.target.value)} />
              <input className="input" style={{ width: 280 }} placeholder="Cible : hash ou branche (vide = HEAD)" value={newTagTarget} onChange={(e) => setNewTagTarget(e.target.value)} />
              <button
                className="btn btn-primary"
                disabled={busy === 'tagcreate' || !newTag.trim()}
                onClick={() =>
                  void act('tagcreate', async () => {
                    await api.forgeTagCreate(newTag.trim(), newTagTarget.trim() || undefined);
                    setNewTag('');
                    setNewTagTarget('');
                  }, 'Tag créé.')
                }
              >
                <Plus size={14} /> Créer le tag
              </button>
            </div>
            <p className="muted" style={{ fontSize: 12, margin: '8px 0 0' }}>
              Un tag marque un commit précis (version, jalon). Cliquer le hash d'un tag ouvre le détail du commit.
            </p>
          </div>
          <div className="depot-box depot-scroll">
            {tags.length === 0 && <p className="muted" style={{ padding: 14 }}>Aucun tag pour l'instant.</p>}
            {tags.map((t) => (
              <div key={str(t, 'name')} className="depot-row" style={{ cursor: 'default' }}>
                <Tag size={16} color="#e8bd62" style={{ flex: '0 0 auto' }} />
                <span style={{ minWidth: 0, flex: 1 }}>
                  <span className="depot-mono" style={{ fontWeight: 700, fontSize: 13.5 }}>{str(t, 'name')}</span>{' '}
                  <span className="depot-chip" style={{ fontSize: 10.5 }}>{pick(t, 'annotated') === true ? 'annoté' : 'léger'}</span>{' '}
                  <span className="muted" style={{ fontSize: 12 }}>{str(t, 'subject')} · {ago(num(t, 'at'))}</span>
                </span>
                <button className="depot-chip depot-mono" style={{ cursor: 'pointer', flex: '0 0 auto' }} title="Voir le commit pointé" onClick={() => jumpCommit(str(t, 'commit'))}>
                  {str(t, 'short')}
                </button>
                <button
                  className="btn"
                  disabled={busy === 'tagdel'}
                  title="Supprimer le tag"
                  onClick={() => {
                    if (!window.confirm(`Supprimer le tag ${str(t, 'name')} ?`)) return;
                    void act('tagdel', async () => { await api.forgeTagDelete(str(t, 'name')); }, 'Tag supprimé.');
                  }}
                >
                  <Trash2 size={13} />
                </button>
              </div>
            ))}
          </div>
        </div>
      )}

      {tab === 'branches' && (
        <div>
          <div className="depot-box depot-scroll">
            {branches.length === 0 && <p className="muted" style={{ padding: 14 }}>Aucune branche (dépôt git introuvable ?).</p>}
            {branches.map((b) => (
              <div key={str(b, 'name')} className="depot-row" style={{ cursor: 'default' }}>
                <GitBranch size={16} color={pick(b, 'current') === true ? '#6fd3b0' : '#7db3f8'} style={{ flex: '0 0 auto' }} />
                <span style={{ minWidth: 0, flex: 1 }}>
                  <span className="depot-mono" style={{ fontWeight: 700, fontSize: 13.5 }}>{str(b, 'name')}</span>{' '}
                  {pick(b, 'current') === true && <span className="depot-chip" style={{ fontSize: 10.5, color: '#6fd3b0', borderColor: '#1f5c44' }}>courante</span>}
                  {str(b, 'upstream') && <span className="muted" style={{ fontSize: 11.5 }}> suit {str(b, 'upstream')}</span>}
                  {(num(b, 'ahead') > 0 || num(b, 'behind') > 0) && (
                    <span style={{ fontSize: 11.5, marginLeft: 6 }}>
                      {num(b, 'ahead') > 0 && <span className="depot-stat-add">↑{num(b, 'ahead')}</span>}{' '}
                      {num(b, 'behind') > 0 && <span className="depot-stat-del">↓{num(b, 'behind')}</span>}
                    </span>
                  )}
                  <span className="muted" style={{ display: 'block', fontSize: 12, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {str(b, 'subject')} · {ago(num(b, 'at'))}
                  </span>
                </span>
                <span className="depot-chip depot-mono" style={{ flex: '0 0 auto' }}>{str(b, 'short')}</span>
                <button className="btn" style={{ flex: '0 0 auto' }} onClick={() => jumpBranch(str(b, 'name'))}>
                  <History size={13} /> Commits
                </button>
              </div>
            ))}
          </div>
        </div>
      )}

      {tab === 'worktree' && (
        <div>
          {str(worktree, 'note') && <div className="notice" style={{ marginBottom: 12 }}>{str(worktree, 'note')}</div>}
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 12, flexWrap: 'wrap' }}>
            <span className="depot-chip"><Wrench size={12} /> {num(worktree, 'total')} fichier(s) non commité(s)</span>
            <span className="depot-chip">
              <span className="depot-stat-add">+{num(worktree, 'additions')}</span>
              <span className="depot-stat-del">−{num(worktree, 'deletions')}</span> vs HEAD
            </span>
            {num(wtCounts, 'modified') > 0 && <span className="depot-chip">Modifiés · {num(wtCounts, 'modified')}</span>}
            {num(wtCounts, 'added') > 0 && <span className="depot-chip">Ajoutés · {num(wtCounts, 'added')}</span>}
            {num(wtCounts, 'deleted') > 0 && <span className="depot-chip">Supprimés · {num(wtCounts, 'deleted')}</span>}
            {num(wtCounts, 'renamed') > 0 && <span className="depot-chip">Renommés · {num(wtCounts, 'renamed')}</span>}
            {num(wtCounts, 'untracked') > 0 && <span className="depot-chip">Non suivis · {num(wtCounts, 'untracked')}</span>}
            <span className="muted" style={{ fontSize: 12.5, marginLeft: 'auto' }}>
              C'est exactement ce que le prochain merge touchera. Déplie un fichier pour son diff précis.
            </span>
          </div>
          <div className="depot-box depot-scroll">
            {wtFiles.length === 0 && !str(worktree, 'note') && <p className="muted" style={{ padding: 14 }}>Arbre de travail propre : aucun changement non commité.</p>}
            {wtFiles.map((f) => {
              const p = str(f, 'path');
              const st = str(f, 'status');
              const meta: Record<string, { letter: string; color: string }> = {
                modified: { letter: 'M', color: '#e8bd62' },
                added: { letter: 'A', color: '#6fd3b0' },
                deleted: { letter: 'D', color: '#f2937c' },
                renamed: { letter: 'R', color: '#7db3f8' },
                untracked: { letter: '?', color: '#a9a9a5' },
              };
              const mm = meta[st] ?? { letter: '?', color: '#a9a9a5' };
              const d = wtDiffs[p];
              const isOpen = expandedWt === p;
              return (
                <div key={p + '|' + str(f, 'code')} style={{ borderBottom: '1px solid var(--border,#262626)' }}>
                  <button className="depot-row" style={{ borderBottom: 0 }} onClick={() => void toggleWt(p)}>
                    <span className="depot-wt" style={{ background: mm.color }}>{mm.letter}</span>
                    <span style={{ minWidth: 0, flex: 1 }}>
                      <span className="depot-mono" style={{ fontSize: 12.5 }}>
                        {str(f, 'old_path') ? `${str(f, 'old_path')} → ${p}` : p}
                      </span>
                      <span className="muted" style={{ fontSize: 11.5 }}>
                        {' '}· {str(f, 'code')}
                        {pick(f, 'staged') === true ? ' · indexé' : ''}
                        {pick(f, 'unstaged') === true ? ' · non indexé' : ''}
                      </span>
                    </span>
                    {pick(f, 'additions') !== null && pick(f, 'additions') !== undefined ? (
                      <span style={{ fontSize: 12, flex: '0 0 auto' }}>
                        <span className="depot-stat-add">+{num(f, 'additions')}</span>{' '}
                        <span className="depot-stat-del">−{num(f, 'deletions')}</span>
                      </span>
                    ) : (
                      <span className="muted" style={{ fontSize: 11.5, flex: '0 0 auto' }}>nouveau / binaire</span>
                    )}
                    {isOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                  </button>
                  {isOpen && (
                    <div style={{ borderTop: '1px solid var(--border,#262626)' }}>
                      {!d ? (
                        <p className="muted" style={{ padding: 14 }}>Chargement du diff…</p>
                      ) : pick(d, 'untracked') === true ? (
                        <>
                          <p className="muted" style={{ padding: '8px 14px 0', fontSize: 12 }}>Fichier non suivi — aperçu du contenu{pick(d, 'text_truncated') === true ? ' (tronqué)' : ''} :</p>
                          <pre className="depot-patch">{str(d, 'text') || '(vide ou binaire)'}</pre>
                        </>
                      ) : pick(d, 'empty') === true ? (
                        <p className="muted" style={{ padding: 14 }}>Aucun diff récupérable pour ce fichier.</p>
                      ) : (
                        <DiffFiles files={asList(d, 'files')} />
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      )}
      </DepotBoundary>
    </div>
  );
}
