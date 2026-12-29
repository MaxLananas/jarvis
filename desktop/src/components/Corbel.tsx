/* Corbel shell, Jarvis data.
   Visual design transcribed from the Corbel Sales Analytics Dashboard
   (Code and Chill, 21st.dev), forced to its mono + dark token set:
   everything black. Data wired to the real Jarvis API — tasks, stats,
   activity, projects, settings. Other Jarvis views stay one click away
   in the dock. */
import { AnimatePresence, motion, useReducedMotion } from 'motion/react';
import { useEffect, useMemo, useState } from 'react';
import type { FormEvent, ReactNode } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import ArrowDownRight from 'lucide-react/dist/esm/icons/arrow-down-right.js';
import ArrowUpRight from 'lucide-react/dist/esm/icons/arrow-up-right.js';
import Bell from 'lucide-react/dist/esm/icons/bell.js';
import Bot from 'lucide-react/dist/esm/icons/bot.js';
import Brain from 'lucide-react/dist/esm/icons/brain.js';
import Check from 'lucide-react/dist/esm/icons/check.js';
import ChevronRight from 'lucide-react/dist/esm/icons/chevron-right.js';
import ClipboardList from 'lucide-react/dist/esm/icons/clipboard-list.js';
import Clock from 'lucide-react/dist/esm/icons/clock.js';
import Command from 'lucide-react/dist/esm/icons/command.js';
import FlaskConical from 'lucide-react/dist/esm/icons/flask-conical.js';
import FolderGit2 from 'lucide-react/dist/esm/icons/folder-git-2.js';
import GitPullRequest from 'lucide-react/dist/esm/icons/git-pull-request.js';
import HomeIcon from 'lucide-react/dist/esm/icons/home.js';
import LayoutDashboard from 'lucide-react/dist/esm/icons/layout-dashboard.js';
import Lock from 'lucide-react/dist/esm/icons/lock.js';
import Minus from 'lucide-react/dist/esm/icons/minus.js';
import MonitorSmartphone from 'lucide-react/dist/esm/icons/monitor-smartphone.js';
import Moon from 'lucide-react/dist/esm/icons/moon.js';
import NotebookPen from 'lucide-react/dist/esm/icons/notebook-pen.js';
import Palette from 'lucide-react/dist/esm/icons/palette.js';
import Plus from 'lucide-react/dist/esm/icons/plus.js';
import Search from 'lucide-react/dist/esm/icons/search.js';
import SettingsIcon from 'lucide-react/dist/esm/icons/settings.js';
import Sparkles from 'lucide-react/dist/esm/icons/sparkles.js';
import Square from 'lucide-react/dist/esm/icons/square.js';
import StickyNote from 'lucide-react/dist/esm/icons/sticky-note.js';
import TrendingUp from 'lucide-react/dist/esm/icons/trending-up.js';
import Type from 'lucide-react/dist/esm/icons/type.js';
import Workflow from 'lucide-react/dist/esm/icons/workflow.js';
import X from 'lucide-react/dist/esm/icons/x.js';
import { api as jarvis } from '../lib/api';
import { dueLabel, formatDateTime, priorityLabel, relativeTime } from '../lib/format';

type Page = 'dashboard' | 'tasks' | 'today' | 'settings';

const DOCK_JARVIS: { view: string; label: string; icon: any }[] = [
  { view: 'chat', label: 'Ask Jarvis', icon: Sparkles },
  { view: 'cerveau', label: 'Cerveau', icon: Brain },
  { view: 'powerlab', label: 'PowerLab', icon: FlaskConical },
  { view: 'depot', label: 'Dépôt', icon: GitPullRequest },
  { view: 'agents', label: 'Agents', icon: Bot },
  { view: 'automations', label: 'Automations', icon: Workflow },
  { view: 'notes', label: 'Notes', icon: StickyNote },
  { view: 'workspace', label: 'Workspace', icon: FolderGit2 },
  { view: 'computer', label: 'Computer', icon: MonitorSmartphone },
];

function hueOf(text: string): number {
  let h = 0;
  for (let i = 0; i < text.length; i++) h = (h * 31 + text.charCodeAt(i)) % 360;
  return h;
}
function initialsOf(text: string): string {
  const parts = text.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return '?';
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return (parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
}

interface Props {
  dashboard: any;
  system: any;
  settings: any;
  reduced: boolean;
  onReducedChange: (value: boolean) => void;
  onNavigate: (view: any) => void;
  onToast: (title: string, body?: string, kind?: 'info' | 'error') => void;
  onOpenPalette: () => void;
  onRefresh: () => void;
}

export default function Corbel(props: Props) {
  const { dashboard, system, onNavigate, onToast, onOpenPalette, onRefresh } = props;
  const reducedMotion = useReducedMotion();
  const [page, setPage] = useState<Page>('dashboard');
  const [tasks, setTasks] = useState<any[]>([]);
  const [stats30, setStats30] = useState<any>(null);
  const [activity, setActivity] = useState<any[]>([]);
  const [sheetTask, setSheetTask] = useState<any>(null);
  const [captureOpen, setCaptureOpen] = useState(false);
  const [captureText, setCaptureText] = useState('');
  const [newTaskOpen, setNewTaskOpen] = useState(false);
  const [newTaskText, setNewTaskText] = useState('');
  const [taskQuery, setTaskQuery] = useState('');
  const [taskFilter, setTaskFilter] = useState<'all' | 'today' | 'overdue' | 'priority'>('all');
  const [busy, setBusy] = useState(false);

  const counts = dashboard?.counts ?? {};
  const stats = dashboard?.stats ?? { days: [] };
  const approvals = dashboard?.approvals ?? [];
  const projects: any[] = dashboard?.projects ?? [];
  const plan: any[] = dashboard?.plan ?? [];
  const upcoming: any[] = dashboard?.upcoming ?? [];
  const recentNotes: any[] = dashboard?.recentNotes ?? [];
  const days: any[] = stats30?.days ?? stats.days ?? [];

  const load = async () => {
    const [t, s, a] = await Promise.all([
      jarvis.listTasks(false).catch(() => []),
      jarvis.taskStats(30).catch(() => null),
      jarvis.listActivity(undefined, 12).catch(() => []),
    ]);
    setTasks(Array.isArray(t) ? t : []);
    setStats30(s);
    setActivity(Array.isArray(a) ? a : []);
  };
  useEffect(() => { void load(); }, []);

  const projectName = (id?: string) => projects.find((p) => p.id === id)?.name ?? 'Inbox';

  const complete = async (id: string) => {
    try {
      await jarvis.completeTask(id);
      onToast('Task completed', 'Nice — one more down.');
      setSheetTask(null);
      void load();
      onRefresh();
    } catch (e) {
      onToast('Could not complete', String((e as any)?.message ?? e), 'error');
    }
  };

  const submitCapture = async (ev?: FormEvent) => {
    ev?.preventDefault();
    const text = captureText.trim();
    if (!text || busy) return;
    setBusy(true);
    try {
      const lower = text.toLowerCase();
      if (lower.startsWith('todo ') || lower.startsWith('task ')) {
        const created = await jarvis.quickAddTask(text.slice(5).trim());
        onToast('Task added', created.title);
      } else {
        const result = await jarvis.quickCapture(text);
        onToast(result.kind === 'task' ? 'Task added' : 'Note saved', result.title);
      }
      setCaptureText('');
      setCaptureOpen(false);
      void load();
      onRefresh();
    } catch (e) {
      onToast('Could not capture', String((e as any)?.message ?? e), 'error');
    } finally { setBusy(false); }
  };

  const submitNewTask = async (ev?: FormEvent) => {
    ev?.preventDefault();
    const text = newTaskText.trim();
    if (!text || busy) return;
    setBusy(true);
    try {
      const created = await jarvis.quickAddTask(text);
      onToast('Task added', created.title);
      setNewTaskText('');
      setNewTaskOpen(false);
      void load();
      onRefresh();
    } catch (e) {
      onToast('Could not add', String((e as any)?.message ?? e), 'error');
    } finally { setBusy(false); }
  };

  const filteredTasks = useMemo(() => {
    const now = Date.now();
    const startToday = new Date(); startToday.setHours(0, 0, 0, 0);
    return tasks.filter((t) => {
      if (taskQuery && !`${t.title} ${projectName(t.projectId)}`.toLowerCase().includes(taskQuery.toLowerCase())) return false;
      if (taskFilter === 'today') return t.dueAt && t.dueAt >= startToday.getTime() && t.dueAt < startToday.getTime() + 86_400_000;
      if (taskFilter === 'overdue') return t.dueAt && t.dueAt < now;
      if (taskFilter === 'priority') return (t.priority ?? 0) >= 2;
      return true;
    });
  }, [tasks, taskQuery, taskFilter, projects]);

  const chartMax = Math.max(1, ...days.map((d: any) => d.completed ?? 0));
  const chartTotal = days.reduce((sum: number, d: any) => sum + (d.completed ?? 0), 0);
  const chartDelta = useMemo(() => {
    if (days.length < 2) return 0;
    const half = Math.floor(days.length / 2);
    const a = days.slice(0, half).reduce((s: number, d: any) => s + (d.completed ?? 0), 0);
    const b = days.slice(half).reduce((s: number, d: any) => s + (d.completed ?? 0), 0);
    if (a === 0) return b > 0 ? 100 : 0;
    return Math.round(((b - a) / a) * 100);
  }, [days]);

  const projectBars = useMemo(() => {
    const per = new Map<string, number>();
    for (const t of tasks) per.set(t.projectId ?? 'inbox', (per.get(t.projectId ?? 'inbox') ?? 0) + 1);
    const rows = [...per.entries()].map(([id, n]) => ({ name: id === 'inbox' ? 'Inbox' : projectName(id), n }));
    rows.sort((a, b) => b.n - a.n);
    return rows.slice(0, 5);
  }, [tasks, projects]);
  const projectMax = Math.max(1, ...projectBars.map((r) => r.n));

  const todayStr = dashboard?.localDate
    ? new Date(dashboard.localTime ?? Date.now()).toLocaleDateString('en-US', { weekday: 'long', month: 'long', day: 'numeric' })
    : new Date().toLocaleDateString('en-US', { weekday: 'long', month: 'long', day: 'numeric' });

  const tickerItems = [
    `${counts.open ?? 0} open tasks`,
    `${counts.dueToday ?? 0} due today`,
    `${counts.overdue ?? 0} overdue`,
    `${approvals.length} approval${approvals.length === 1 ? '' : 's'} waiting`,
    `${stats.weekCompleted ?? 0} done this week`,
    system?.hostname ? `${system.hostname} · local data only` : 'Local data only',
  ];

  const win = getCurrentWindow();

  const pageTransition = reducedMotion
    ? {}
    : { initial: { opacity: 0, y: 10 }, animate: { opacity: 1, y: 0 }, exit: { opacity: 0, y: -6 }, transition: { duration: 0.28, ease: [0.22, 0.9, 0.36, 1] as const } };

  return (
    <div className="cb cb-root" data-theme="dark" data-palette="mono">
      <div className="cb-meshbg cb-mesh" aria-hidden="true"><i /><i /><i /></div>

      {/* ── Top bar ─────────────────────────────────────────────── */}
      <header className="cb-topbar">
        <button className="cb-brand" data-tauri-drag-region onClick={() => setPage('dashboard')}>
          <span className="cb-brand-mark"><Sparkles size={19} /></span>
          <span>
            <span className="cb-brand-name">Corbel</span>
            <span className="cb-brand-sub" style={{ display: 'block' }}>Jarvis · {system?.hostname || 'this PC'}</span>
          </span>
        </button>

        <nav className="cb-tabs" aria-label="Sections">
          {([
            ['dashboard', 'Dashboard', LayoutDashboard],
            ['tasks', 'Tasks', ClipboardList],
            ['today', 'Today', HomeIcon],
          ] as const).map(([id, label, Icon]) => (
            <button key={id} className={`cb-tab ${page === id ? 'on' : ''}`} onClick={() => setPage(id)} aria-current={page === id ? 'page' : undefined}>
              <Icon size={15} /> {label}
              {id === 'tasks' && (counts.open ?? 0) > 0 ? <span className="cnt">{counts.open}</span> : null}
            </button>
          ))}
          <button className="cb-tab" onClick={() => onNavigate('chat')} title="Ask Jarvis">
            <Sparkles size={15} /> Ask Jarvis
          </button>
        </nav>

        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <button className="cb-btn cb-btn-sm" onClick={onOpenPalette} title="Search everything (Ctrl K)">
            <Search size={14} /> Search <span className="cb-kbd">Ctrl K</span>
          </button>
          <button className="cb-avatar-chip" onClick={() => setPage('settings')} title="Settings" aria-label="Settings">
            <span className="cb-av" style={{ width: 36, height: 36, fontSize: 12.5, ['--h' as any]: 42 }}>MX</span>
          </button>
          <div className="cb-winbtns">
            <button className="cb-winbtn" onClick={() => win.minimize()} aria-label="Minimize"><Minus size={15} /></button>
            <button className="cb-winbtn" onClick={() => win.toggleMaximize()} aria-label="Maximize"><Square size={11} /></button>
            <button className="cb-winbtn close" onClick={() => win.close()} aria-label="Close"><X size={15} /></button>
          </div>
        </div>
      </header>

      <div className="cb-rowwrap">
        {/* ── Dock ──────────────────────────────────────────────── */}
        <nav className="cb-docknav" aria-label="Dock">
          {([
            ['dashboard', 'Dashboard', LayoutDashboard],
            ['tasks', 'Tasks', ClipboardList],
            ['today', 'Today', HomeIcon],
          ] as const).map(([id, label, Icon]) => (
            <button key={id} className="cb-dock-btn" data-on={page === id} onClick={() => setPage(id)} aria-label={label} aria-current={page === id ? 'page' : undefined}>
              <Icon size={21} /><span className="cb-tipr">{label}</span>
            </button>
          ))}
          <div className="cb-dock-sep" aria-hidden="true" />
          {DOCK_JARVIS.map(({ view, label, icon: Icon }) => (
            <button key={view} className="cb-dock-btn" onClick={() => onNavigate(view)} aria-label={label}>
              <Icon size={21} /><span className="cb-tipr">{label}</span>
            </button>
          ))}
          <div className="cb-dock-sep" aria-hidden="true" />
          <button className="cb-dock-btn" data-on={page === 'settings'} onClick={() => setPage('settings')} aria-label="Settings" aria-current={page === 'settings' ? 'page' : undefined}>
            <SettingsIcon size={21} /><span className="cb-tipr">Settings</span>
          </button>
        </nav>

        {/* ── Main ──────────────────────────────────────────────── */}
        <main className="cb-main cb-scroll">
          <AnimatePresence mode="wait" initial={false}>
            <motion.div key={page} {...pageTransition}>
              {page === 'dashboard' && (
                <DashboardPage
                  dashboard={dashboard} counts={counts} stats={stats} days={days}
                  chartMax={chartMax} chartTotal={chartTotal} chartDelta={chartDelta}
                  projectBars={projectBars} projectMax={projectMax}
                  plan={plan} activity={activity} approvals={approvals}
                  todayStr={todayStr}
                  onComplete={(id: string) => void complete(id)}
                  onOpenTask={(t: any) => setSheetTask(t)}
                  onNewTask={() => setNewTaskOpen(true)}
                  onCapture={() => setCaptureOpen(true)}
                  onNavigate={onNavigate}
                  onGoTasks={() => setPage('tasks')}
                  onGoToday={() => setPage('today')}
                />
              )}
              {page === 'today' && (
                <TodayPage
                  dashboard={dashboard} counts={counts} stats={stats} plan={plan} upcoming={upcoming}
                  recentNotes={recentNotes} days={days} chartMax={chartMax}
                  todayStr={todayStr}
                  captureText={captureText} setCaptureText={setCaptureText} busy={busy}
                  onSubmitCapture={(e: any) => void submitCapture(e)}
                  onComplete={(id: string) => void complete(id)}
                  onNavigate={onNavigate}
                />
              )}
              {page === 'tasks' && (
                <TasksPage
                  tasks={filteredTasks} total={tasks.length}
                  query={taskQuery} setQuery={setTaskQuery}
                  filter={taskFilter} setFilter={setTaskFilter}
                  projectName={projectName}
                  onOpen={(t: any) => setSheetTask(t)}
                  onNew={() => setNewTaskOpen(true)}
                />
              )}
              {page === 'settings' && (
                <SettingsPage {...props} />
              )}
            </motion.div>
          </AnimatePresence>
        </main>
      </div>

      {/* ── Ticker ──────────────────────────────────────────────── */}
      <div className="cb-ticker" aria-hidden="true">
        <div className="cb-ticker-track">
          {[...tickerItems, ...tickerItems].map((s, i) => (
            <span key={i} className="cb-ticker-item">{s}<span className="cb-ticker-dot">•</span></span>
          ))}
        </div>
      </div>

      {/* ── Task sheet ──────────────────────────────────────────── */}
      <AnimatePresence>
        {sheetTask && (
          <motion.div key="sheet" className="cb-sheet-overlay" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} onClick={() => setSheetTask(null)}>
            <motion.aside className="cb-sheet cb-float" initial={reducedMotion ? false : { x: 60, opacity: 0 }} animate={{ x: 0, opacity: 1 }} exit={reducedMotion ? undefined : { x: 60, opacity: 0 }} transition={{ duration: 0.3, ease: [0.22, 0.9, 0.36, 1] }} onClick={(e) => e.stopPropagation()} aria-label="Task details">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 12 }}>
                <div>
                  <div className="cb-label">Task</div>
                  <h2 style={{ fontSize: 20, fontWeight: 700, letterSpacing: '-0.02em', marginTop: 4 }}>{sheetTask.title}</h2>
                </div>
                <button className="cb-winbtn" onClick={() => setSheetTask(null)} aria-label="Close"><X size={16} /></button>
              </div>
              <div className="cb-stepper" style={{ marginTop: 22 }}>
                {['Open', 'Done'].map((label, i) => {
                  const done = sheetTask.status === 'done';
                  const active = (i === 1 && done) || (i === 0 && !done);
                  return (
                    <div key={label} className="cb-stepcell">
                      <span className={`cb-stepdot ${active ? 'on' : ''}`}>{done && i === 1 ? <Check size={12} /> : null}</span>
                      <span className="cb-steplabel">{label}</span>
                      {i === 0 ? <span className={`cb-stepline ${done ? 'on' : ''}`} /> : null}
                    </div>
                  );
                })}
              </div>
              <div className="cb-meta-rows">
                <MetaRow label="Project" value={projectName(sheetTask.projectId)} />
                <MetaRow label="Due" value={sheetTask.dueAt ? `${formatDateTime(sheetTask.dueAt)} · ${dueLabel(sheetTask.dueAt)}` : 'No deadline'} />
                <MetaRow label="Priority" value={sheetTask.priority ? priorityLabel(sheetTask.priority) : 'Normal'} />
                <MetaRow label="Estimate" value={sheetTask.estimateMinutes ? `${sheetTask.estimateMinutes}m` : '—'} />
                <MetaRow label="Status" value={sheetTask.status === 'done' ? 'Done' : 'Open'} />
              </div>
              <div style={{ display: 'flex', gap: 10, marginTop: 26 }}>
                {sheetTask.status !== 'done' ? (
                  <button className="cb-btn cb-btn-ink" style={{ flex: 1 }} onClick={() => void complete(sheetTask.id)} disabled={busy}><Check size={15} /> Mark done</button>
                ) : (
                  <span className="cb-chip cb-chip-up" style={{ height: 40, padding: '0 14px' }}><Check size={14} /> Completed</span>
                )}
                <button className="cb-btn" onClick={() => setSheetTask(null)}>Close</button>
              </div>
            </motion.aside>
          </motion.div>
        )}
      </AnimatePresence>

      {/* ── Capture / new task modals ───────────────────────────── */}
      <AnimatePresence>
        {captureOpen && (
          <ModalShell reduced={reducedMotion} onClose={() => setCaptureOpen(false)} title="Quick capture">
            <form onSubmit={(e) => void submitCapture(e)}>
              <p className="cb-muted" style={{ fontSize: 13 }}>Note, or “todo …” to create a task.</p>
              <textarea className="cb-textarea" rows={4} autoFocus value={captureText} onChange={(e) => setCaptureText(e.target.value)} placeholder="e.g. todo Fix the crash tomorrow !high #mod" style={{ marginTop: 12 }} />
              <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 10, marginTop: 14 }}>
                <button type="button" className="cb-btn cb-btn-ghost" onClick={() => setCaptureOpen(false)}>Cancel</button>
                <button type="submit" className="cb-btn cb-btn-ink" disabled={busy || !captureText.trim()}>Save</button>
              </div>
            </form>
          </ModalShell>
        )}
        {newTaskOpen && (
          <ModalShell reduced={reducedMotion} onClose={() => setNewTaskOpen(false)} title="New task">
            <form onSubmit={(e) => void submitNewTask(e)}>
              <p className="cb-muted" style={{ fontSize: 13 }}>Plain language works: “todo Call Bob tomorrow 9h !high #perso”.</p>
              <input className="cb-input" autoFocus value={newTaskText} onChange={(e) => setNewTaskText(e.target.value)} placeholder="Task title…" style={{ marginTop: 12 }} />
              <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 10, marginTop: 14 }}>
                <button type="button" className="cb-btn cb-btn-ghost" onClick={() => setNewTaskOpen(false)}>Cancel</button>
                <button type="submit" className="cb-btn cb-btn-ink" disabled={busy || !newTaskText.trim()}>Add task</button>
              </div>
            </form>
          </ModalShell>
        )}
      </AnimatePresence>
    </div>
  );
}

function MetaRow({ label, value }: { label: string; value: string }) {
  return (
    <div style={{ display: 'flex', justifyContent: 'space-between', gap: 16, padding: '10px 0', borderBottom: '1px solid var(--cb-line)' }}>
      <span className="cb-faint" style={{ fontSize: 12.5 }}>{label}</span>
      <span style={{ fontSize: 13, fontWeight: 600, textAlign: 'right' }}>{value}</span>
    </div>
  );
}

function ModalShell({ children, title, onClose, reduced }: { children: ReactNode; title: string; onClose: () => void; reduced: boolean | null }) {
  return (
    <motion.div className="cb-sheet-overlay cb-center" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} onClick={onClose}>
      <motion.div className="cb-modal cb-float" initial={reduced ? false : { y: 16, opacity: 0, scale: 0.98 }} animate={{ y: 0, opacity: 1, scale: 1 }} exit={reduced ? undefined : { y: 10, opacity: 0 }} transition={{ duration: 0.24, ease: [0.22, 0.9, 0.36, 1] }} onClick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" aria-label={title}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 6 }}>
          <h2 style={{ fontSize: 17, fontWeight: 700, letterSpacing: '-0.01em' }}>{title}</h2>
          <button className="cb-winbtn" onClick={onClose} aria-label="Close"><X size={16} /></button>
        </div>
        {children}
      </motion.div>
    </motion.div>
  );
}

function Delta({ value, suffix }: { value: number; suffix?: string }) {
  const up = value >= 0;
  return (
    <span className={`cb-delta ${up ? '' : 'is-down'}`}>
      {up ? <ArrowUpRight size={12} /> : <ArrowDownRight size={12} />}
      {Math.abs(value)}%{suffix ?? ''}
    </span>
  );
}

function Kpi({ label, value, sub, delta }: { label: string; value: string; sub?: string; delta?: number }) {
  return (
    <div className="cb-pane" style={{ padding: '18px 20px' }}>
      <div className="cb-label">{label}</div>
      <div style={{ display: 'flex', alignItems: 'baseline', gap: 10, marginTop: 8 }}>
        <span style={{ fontSize: 30, fontWeight: 700, letterSpacing: '-0.03em', lineHeight: 1 }}>{value}</span>
        {delta !== undefined ? <Delta value={delta} /> : null}
      </div>
      {sub ? <div className="cb-muted" style={{ fontSize: 12.5, marginTop: 8 }}>{sub}</div> : null}
    </div>
  );
}

/* ── Dashboard ─────────────────────────────────────────────────── */
function DashboardPage(p: any) {
  const maxDay = Math.max(1, ...p.days.map((d: any) => d.completed ?? 0));
  return (
    <div>
      <div className="cb-pagehead">
        <div>
          <h1 style={{ fontSize: 34, fontWeight: 700, letterSpacing: '-0.03em', lineHeight: 1.1 }}>{p.dashboard?.greeting ?? 'Welcome back'}</h1>
          <p className="cb-muted" style={{ marginTop: 6, fontSize: 15 }}>Here’s what’s happening. Today is {p.todayStr}.</p>
        </div>
        <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
          <button className="cb-btn" onClick={p.onCapture}><Plus size={15} /> Capture</button>
          <button className="cb-btn cb-btn-ink" onClick={p.onNewTask}><Plus size={15} /> New task</button>
        </div>
      </div>

      <div className="cb-kpis">
        <Kpi label="Open tasks" value={String(p.counts.open ?? 0)} sub="Nothing completed yet counts here" />
        <Kpi label="Due today" value={String(p.counts.dueToday ?? 0)} sub={p.counts.dueToday ? 'On today’s plan' : 'Clear runway'} />
        <Kpi label="Overdue" value={String(p.counts.overdue ?? 0)} sub={p.counts.overdue ? 'Needs a nudge' : 'Nothing slipping'} />
        <Kpi label="Done this week" value={String(p.stats.weekCompleted ?? 0)} sub={`${Math.round(((p.stats.weekMinutes ?? 0) / 60) * 10) / 10}h tracked`} delta={p.chartDelta} />
      </div>

      {p.approvals.length > 0 ? (
        <div className="cb-pane" style={{ padding: '16px 20px', marginBottom: 18, display: 'flex', alignItems: 'center', gap: 14, border: '1px solid var(--cb-line-2)' }}>
          <span className="cb-delta is-down" style={{ background: 'var(--cb-warn-soft)', color: 'var(--cb-warn)' }}><Clock size={12} /> {p.approvals.length}</span>
          <div style={{ flex: 1, minWidth: 0 }}>
            <strong style={{ fontSize: 14 }}>{p.approvals.length} action{p.approvals.length === 1 ? '' : 's'} waiting for your approval</strong>
            <div className="cb-muted" style={{ fontSize: 12.5, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{p.approvals[0].explain || p.approvals[0].tool}</div>
          </div>
          <button className="cb-btn cb-btn-sm" onClick={() => p.onNavigate('agents')}>Review <ChevronRight size={14} /></button>
        </div>
      ) : null}

      <div className="cb-dashgrid">
        <div className="cb-dashmain">
          <div className="cb-pane" style={{ padding: '20px 22px' }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 12, flexWrap: 'wrap' }}>
              <div>
                <h2 style={{ fontSize: 16.5, fontWeight: 700, letterSpacing: '-0.01em' }}>Completed</h2>
                <div className="cb-faint" style={{ fontSize: 12.5, marginTop: 2 }}>Tasks finished per day · last {p.days.length || 30} days</div>
              </div>
              <div style={{ display: 'flex', alignItems: 'baseline', gap: 10 }}>
                <span style={{ fontSize: 24, fontWeight: 700, letterSpacing: '-0.02em' }}>{p.chartTotal}</span>
                <Delta value={p.chartDelta} suffix=" vs first half" />
              </div>
            </div>
            <div className="cb-bars">
              {p.days.map((d: any) => (
                <div key={d.date} className="cb-barwrap" title={`${d.date}: ${d.completed ?? 0} completed`}>
                  <motion.div className="cb-bar" initial={{ height: 4 }} animate={{ height: `${Math.max(3, ((d.completed ?? 0) / maxDay) * 100)}%` }} transition={{ duration: 0.5, ease: [0.22, 0.9, 0.36, 1] }} />
                </div>
              ))}
            </div>
            <div style={{ display: 'flex', justifyContent: 'space-between', marginTop: 8 }} className="cb-faint">
              <span style={{ fontSize: 11.5 }}>{p.days[0]?.date?.slice(5) ?? ''}</span>
              <span style={{ fontSize: 11.5 }}>{p.days[p.days.length - 1]?.date?.slice(5) ?? ''}</span>
            </div>
          </div>

          <div className="cb-pane" style={{ padding: '8px 10px' }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '12px 12px 8px' }}>
              <h2 style={{ fontSize: 16.5, fontWeight: 700 }}>Recent activity</h2>
              <button className="cb-btn cb-btn-ghost cb-btn-sm" onClick={p.onGoToday}>Today <ChevronRight size={14} /></button>
            </div>
            {(p.activity ?? []).slice(0, 6).map((item: any) => (
              <div key={item.id} className="cb-row cb-listrow">
                <span className="cb-av" style={{ width: 36, height: 36, fontSize: 12, ['--h' as any]: hueOf(item.actor || item.title || '?') }}>{initialsOf(item.title || '?')}</span>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ fontWeight: 600, fontSize: 13.5, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{item.title}</div>
                  <div className="cb-faint" style={{ fontSize: 12 }}>{item.actor} · {item.kind}</div>
                </div>
                <span className="cb-muted" style={{ fontSize: 12.5 }}>{relativeTime(item.createdAt)}</span>
              </div>
            ))}
            {(p.activity ?? []).length === 0 ? <div className="cb-empty">No activity yet — capture something to get started.</div> : null}
          </div>
        </div>

        <div className="cb-dashside">
          <div className="cb-pane cb-ocean" style={{ padding: '20px 22px' }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <h2 style={{ fontSize: 16.5, fontWeight: 700 }}>Top projects</h2>
              <button className="cb-btn cb-btn-sm" style={{ background: 'rgba(255,255,255,.12)', color: 'inherit', boxShadow: 'inset 0 0 0 1px rgba(255,255,255,.2)' }} onClick={() => p.onNavigate('workspace')}>Workspace</button>
            </div>
            <div style={{ marginTop: 16, display: 'grid', gap: 12 }}>
              {p.projectBars.map((r: any) => (
                <div key={r.name}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 13 }}>
                    <span style={{ fontWeight: 600 }}>{r.name}</span><span className="cb-faint">{r.n} open</span>
                  </div>
                  <div className="cb-bar-track" style={{ marginTop: 6 }}><div className="cb-bar-fill" style={{ width: `${Math.max(4, (r.n / p.projectMax) * 100)}%` }} /></div>
                </div>
              ))}
              {p.projectBars.length === 0 ? <div style={{ fontSize: 13 }} className="cb-faint">No open tasks.</div> : null}
            </div>
          </div>

          <div className="cb-pane" style={{ padding: '8px 10px' }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '12px 12px 8px' }}>
              <h2 style={{ fontSize: 16.5, fontWeight: 700 }}>Today’s priorities</h2>
              <button className="cb-btn cb-btn-ghost cb-btn-sm" onClick={p.onGoToday}>All <ChevronRight size={14} /></button>
            </div>
            {p.plan.slice(0, 5).map((t: any) => (
              <div key={t.id} className="cb-row cb-listrow">
                <button className="cb-check" onClick={() => p.onComplete(t.id)} aria-label={`Complete ${t.title}`}><Check size={12} /></button>
                <button style={{ flex: 1, minWidth: 0, textAlign: 'left', background: 'none', border: 0, color: 'inherit', padding: 0 }} onClick={() => p.onOpenTask(t)}>
                  <span style={{ display: 'block', fontWeight: 600, fontSize: 13.5, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{t.title}</span>
                  <span className="cb-faint" style={{ fontSize: 12 }}>{t.dueAt ? dueLabel(t.dueAt) : 'No deadline'}{t.priority ? ` · ${priorityLabel(t.priority)}` : ''}</span>
                </button>
              </div>
            ))}
            {p.plan.length === 0 ? <div className="cb-empty">Nothing planned — capture a task above.</div> : null}
          </div>

          <div className="cb-pane" style={{ padding: '20px 22px', display: 'flex', gap: 14, alignItems: 'center' }}>
            <span className="cb-avatar-chip" style={{ width: 48, height: 48 }}><Sparkles size={20} /></span>
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{ fontWeight: 700, fontSize: 15 }}>Ask Jarvis</div>
              <div className="cb-muted" style={{ fontSize: 12.5 }}>Plan the day, draft, research — in chat.</div>
            </div>
            <button className="cb-btn cb-btn-ink cb-btn-sm" onClick={() => p.onNavigate('chat')}>Open</button>
          </div>
        </div>
      </div>
    </div>
  );
}

/* ── Today ─────────────────────────────────────────────────────── */
function TodayPage(p: any) {
  const maxDay = Math.max(1, ...p.days.map((d: any) => d.completed ?? 0));
  return (
    <div>
      <div className="cb-pagehead">
        <div>
          <h1 style={{ fontSize: 34, fontWeight: 700, letterSpacing: '-0.03em', lineHeight: 1.1 }}>Today</h1>
          <p className="cb-muted" style={{ marginTop: 6, fontSize: 15 }}>{p.todayStr} · {p.counts.open ?? 0} open · {p.counts.overdue ?? 0} overdue</p>
        </div>
      </div>

      <div className="cb-dashgrid">
        <div className="cb-dashmain">
          <div className="cb-pane" style={{ padding: '8px 10px' }}>
            <div style={{ padding: '12px 12px 8px' }}>
              <h2 style={{ fontSize: 16.5, fontWeight: 700 }}>Today’s priorities</h2>
            </div>
            {p.plan.map((t: any) => (
              <div key={t.id} className="cb-row cb-listrow">
                <button className="cb-check" onClick={() => p.onComplete(t.id)} aria-label={`Complete ${t.title}`}><Check size={12} /></button>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ fontWeight: 600, fontSize: 13.5 }}>{t.title}</div>
                  <div className="cb-faint" style={{ fontSize: 12 }}>
                    {t.dueAt ? dueLabel(t.dueAt) : 'No deadline'}
                    {t.priority ? ` · ${priorityLabel(t.priority)}` : ''}
                    {t.estimateMinutes ? ` · ${t.estimateMinutes}m` : ''}
                  </div>
                </div>
                {t.priority >= 3 ? <span className="cb-chip cb-chip-warn">{priorityLabel(t.priority)}</span> : null}
              </div>
            ))}
            {p.plan.length === 0 ? <div className="cb-empty">Nothing planned yet. Add a task with the capture box, or ask Jarvis to plan your day.</div> : null}
          </div>

          <form className="cb-pane" style={{ padding: '20px 22px' }} onSubmit={p.onSubmitCapture}>
            <h2 style={{ fontSize: 16.5, fontWeight: 700 }}>Quick capture</h2>
            <p className="cb-muted" style={{ fontSize: 12.5, marginTop: 4 }}>“todo …” creates a task, anything else becomes a note.</p>
            <textarea className="cb-textarea" rows={3} value={p.captureText} onChange={(e) => p.setCaptureText(e.target.value)} placeholder="Capture anything…" style={{ marginTop: 12 }} />
            <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: 12 }}>
              <button type="submit" className="cb-btn cb-btn-ink" disabled={p.busy || !p.captureText.trim()}>Save</button>
            </div>
          </form>
        </div>

        <div className="cb-dashside">
          <div className="cb-pane" style={{ padding: '20px 22px' }}>
            <h2 style={{ fontSize: 16.5, fontWeight: 700 }}>Completed · last {p.days.length || 14} days</h2>
            <div className="cb-bars" style={{ height: 120 }}>
              {p.days.map((d: any) => (
                <div key={d.date} className="cb-barwrap" title={`${d.date}: ${d.completed ?? 0} completed`}>
                  <div className="cb-bar" style={{ height: `${Math.max(3, ((d.completed ?? 0) / maxDay) * 100)}%` }} />
                </div>
              ))}
            </div>
            <div className="cb-muted" style={{ fontSize: 12.5, marginTop: 10 }}>{p.stats.totalCompleted ?? 0} total · {p.stats.weekCompleted ?? 0} this week</div>
          </div>

          <div className="cb-pane" style={{ padding: '8px 10px' }}>
            <div style={{ padding: '12px 12px 8px' }}><h2 style={{ fontSize: 16.5, fontWeight: 700 }}>Upcoming deadlines</h2></div>
            {p.upcoming.slice(0, 6).map((t: any) => (
              <div key={t.id} className="cb-listrow" style={{ padding: '10px 12px' }}>
                <span className={`cb-dot ${t.dueAt && t.dueAt < Date.now() ? 'is-late' : ''}`} />
                <span style={{ flex: 1, minWidth: 0, fontWeight: 600, fontSize: 13.5, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{t.title}</span>
                <span className="cb-muted" style={{ fontSize: 12 }}>{t.dueAt ? formatDateTime(t.dueAt) : ''}</span>
              </div>
            ))}
            {p.upcoming.length === 0 ? <div className="cb-empty">No deadlines in the next seven days.</div> : null}
          </div>

          <div className="cb-pane" style={{ padding: '8px 10px' }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '12px 12px 8px' }}>
              <h2 style={{ fontSize: 16.5, fontWeight: 700 }}>Recent notes</h2>
              <button className="cb-btn cb-btn-ghost cb-btn-sm" onClick={() => p.onNavigate('notes')}>All <ChevronRight size={14} /></button>
            </div>
            {p.recentNotes.slice(0, 5).map((n: any) => (
              <div key={n.id} className="cb-listrow" style={{ padding: '10px 12px' }}>
                <NotebookPen size={15} className="cb-faint" />
                <span style={{ flex: 1, minWidth: 0, fontWeight: 600, fontSize: 13.5, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{n.title || 'Untitled'}</span>
                <span className="cb-muted" style={{ fontSize: 12 }}>{relativeTime(n.updatedAt ?? n.createdAt)}</span>
              </div>
            ))}
            {p.recentNotes.length === 0 ? <div className="cb-empty">No notes yet.</div> : null}
          </div>
        </div>
      </div>
    </div>
  );
}

/* ── Tasks ─────────────────────────────────────────────────────── */
function TasksPage(p: any) {
  const filters: [string, string][] = [['all', 'All'], ['today', 'Due today'], ['overdue', 'Overdue'], ['priority', 'Priority']];
  return (
    <div>
      <div className="cb-pagehead">
        <div>
          <h1 style={{ fontSize: 34, fontWeight: 700, letterSpacing: '-0.03em', lineHeight: 1.1 }}>Tasks</h1>
          <p className="cb-muted" style={{ marginTop: 6, fontSize: 15 }}>{p.total} open · click a row for details</p>
        </div>
        <div style={{ display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap' }}>
          <div style={{ position: 'relative' }}>
            <Search size={15} className="cb-faint" style={{ position: 'absolute', left: 12, top: '50%', translate: '0 -50%', pointerEvents: 'none' }} />
            <input className="cb-input" style={{ paddingLeft: 36, width: 240 }} placeholder="Search tasks…" value={p.query} onChange={(e) => p.setQuery(e.target.value)} aria-label="Search tasks" />
          </div>
          <button className="cb-btn cb-btn-ink" onClick={p.onNew}><Plus size={15} /> New task</button>
        </div>
      </div>

      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 16 }}>
        {filters.map(([id, label]) => (
          <button key={id} className={`cb-seg ${p.filter === id ? 'on' : ''}`} onClick={() => p.setFilter(id)}>{label}</button>
        ))}
      </div>

      <div className="cb-pane" style={{ padding: '8px 10px' }}>
        <div className="cb-taskhead">
          <span style={{ flex: 2 }}>Task</span><span style={{ flex: 1 }}>Project</span><span style={{ width: 130 }}>Due</span><span style={{ width: 110, textAlign: 'right' }}>Priority</span>
        </div>
        {p.tasks.map((t: any) => (
          <button key={t.id} className="cb-row cb-taskrow" onClick={() => p.onOpen(t)} style={{ width: '100%', textAlign: 'left', background: 'none', border: 0, color: 'inherit' }}>
            <span style={{ flex: 2, display: 'flex', alignItems: 'center', gap: 12, minWidth: 0 }}>
              <span className="cb-av" style={{ width: 38, height: 38, fontSize: 12, ['--h' as any]: hueOf(t.title) }}>{initialsOf(t.title)}</span>
              <span style={{ minWidth: 0 }}>
                <span style={{ display: 'block', fontWeight: 600, fontSize: 14, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{t.title}</span>
                <span className="cb-faint" style={{ fontSize: 12 }}>{t.status === 'done' ? 'Done' : 'Open'}{t.estimateMinutes ? ` · ${t.estimateMinutes}m` : ''}</span>
              </span>
            </span>
            <span className="cb-muted" style={{ flex: 1, fontSize: 13, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{p.projectName(t.projectId)}</span>
            <span style={{ width: 130, fontSize: 13 }} className={t.dueAt && t.dueAt < Date.now() ? '' : 'cb-muted'}>
              {t.dueAt ? <span style={t.dueAt < Date.now() ? { color: 'var(--cb-down)', fontWeight: 700 } : undefined}>{dueLabel(t.dueAt)}</span> : <span className="cb-faint">—</span>}
            </span>
            <span style={{ width: 110, textAlign: 'right' }}>
              {t.priority > 0
                ? <span className={`cb-chip ${t.priority >= 3 ? 'cb-chip-warn' : ''}`}>{priorityLabel(t.priority)}</span>
                : <span className="cb-faint" style={{ fontSize: 12.5 }}>Normal</span>}
            </span>
          </button>
        ))}
        {p.tasks.length === 0 ? <div className="cb-empty">No tasks match. Capture one to get started.</div> : null}
      </div>
    </div>
  );
}

/* ── Settings ──────────────────────────────────────────────────── */
function SettingsPage(props: Props) {
  const { system, dashboard, settings, reduced, onReducedChange, onToast } = props;
  const [draftReduced, setDraftReduced] = useState(reduced);
  const [notify, setNotify] = useState(true);
  const [weekly, setWeekly] = useState(false);
  const dirty = draftReduced !== reduced;
  const userName = settings?.userName || settings?.name || 'Maxence';
  const providerOk = Boolean(dashboard?.provider?.keySet);

  const save = async () => {
    try {
      onReducedChange(draftReduced);
      await jarvis.setSetting('reduceMotion', draftReduced ? 'on' : 'off');
      onToast('Preferences saved', 'Display settings updated.');
    } catch (e) {
      onToast('Could not save', String((e as any)?.message ?? e), 'error');
    }
  };

  return (
    <div style={{ maxWidth: 920 }}>
      <div className="cb-pagehead">
        <div>
          <h1 style={{ fontSize: 34, fontWeight: 700, letterSpacing: '-0.03em', lineHeight: 1.1 }}>Settings</h1>
          <p className="cb-muted" style={{ marginTop: 6, fontSize: 15 }}>Profile, appearance and this PC.</p>
        </div>
      </div>

      <div className="cb-pane" style={{ padding: '8px 22px', marginBottom: 18 }}>
        <div className="cb-setrow">
          <span className="cb-av" style={{ width: 52, height: 52, fontSize: 16, ['--h' as any]: 42 }}>{initialsOf(userName)}</span>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontWeight: 700, fontSize: 16 }}>{userName}</div>
            <div className="cb-muted" style={{ fontSize: 13 }}>{system?.hostname || 'This PC'}{system?.timezone ? ` · ${system.timezone}` : ''}</div>
          </div>
          <span className={`cb-chip ${providerOk ? 'cb-chip-up' : 'cb-chip-warn'}`}>{providerOk ? 'Model connected' : 'Model not configured'}</span>
        </div>
      </div>

      <div className="cb-pane" style={{ padding: '8px 22px', marginBottom: 18 }}>
        <div className="cb-setrow">
          <span className="cb-seticon"><Moon size={17} /></span>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontWeight: 600 }}>Appearance — Noir Corbel</div>
            <div className="cb-muted" style={{ fontSize: 12.5 }}>Mono palette, dark theme. Locked black, by request.</div>
          </div>
          <span className="cb-chip"><Lock size={12} /> Locked</span>
        </div>
        <div className="cb-setrow">
          <span className="cb-seticon"><Palette size={17} /></span>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontWeight: 600 }}>Palette</div>
            <div className="cb-muted" style={{ fontSize: 12.5 }}>Soft greys on near-black. No colour leaks.</div>
          </div>
          <span className="cb-chip">mono</span>
        </div>
        <div className="cb-setrow">
          <span className="cb-seticon"><Type size={17} /></span>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontWeight: 600 }}>Typography</div>
            <div className="cb-muted" style={{ fontSize: 12.5 }}>Urbanist, the Corbel face.</div>
          </div>
          <span className="cb-chip">Urbanist</span>
        </div>
      </div>

      <div className="cb-pane" style={{ padding: '8px 22px', marginBottom: 18 }}>
        <div className="cb-setrow">
          <span className="cb-seticon"><TrendingUp size={17} /></span>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontWeight: 600 }}>Reduce motion</div>
            <div className="cb-muted" style={{ fontSize: 12.5 }}>Calms page transitions and bar animations.</div>
          </div>
          <button className={`cb-switch ${draftReduced ? 'on' : ''}`} role="switch" aria-checked={draftReduced} aria-label="Reduce motion" onClick={() => setDraftReduced((v) => !v)}><span className="cb-switch-knob" /></button>
        </div>
        <div className="cb-setrow">
          <span className="cb-seticon"><Bell size={17} /></span>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontWeight: 600 }}>In-app toasts</div>
            <div className="cb-muted" style={{ fontSize: 12.5 }}>Confirmations for captures and tasks.</div>
          </div>
          <button className={`cb-switch ${notify ? 'on' : ''}`} role="switch" aria-checked={notify} aria-label="In-app toasts" onClick={() => setNotify((v) => !v)}><span className="cb-switch-knob" /></button>
        </div>
        <div className="cb-setrow">
          <span className="cb-seticon"><Command size={17} /></span>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontWeight: 600 }}>Weekly overview</div>
            <div className="cb-muted" style={{ fontSize: 12.5 }}>A Sunday-evening digest toggle (cosmetic for now).</div>
          </div>
          <button className={`cb-switch ${weekly ? 'on' : ''}`} role="switch" aria-checked={weekly} aria-label="Weekly overview" onClick={() => setWeekly((v) => !v)}><span className="cb-switch-knob" /></button>
        </div>
      </div>

      <div className="cb-pane" style={{ padding: '8px 22px', marginBottom: 18 }}>
        <div className="cb-setrow">
          <span className="cb-seticon"><MonitorSmartphone size={17} /></span>
          <div style={{ flex: 1 }}>
            <div style={{ fontWeight: 600 }}>This PC</div>
            <div className="cb-muted" style={{ fontSize: 12.5 }}>{system?.hostname || 'Windows'} · {system?.timezone || 'local time'} · local data only</div>
          </div>
          <button className="cb-btn cb-btn-sm" onClick={() => props.onNavigate('computer')}>Computer</button>
        </div>
      </div>

      <AnimatePresence>
        {dirty ? (
          <motion.div className="cb-savebar cb-float" initial={{ y: 70, opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: 70, opacity: 0 }} transition={{ duration: 0.3, ease: [0.22, 0.9, 0.36, 1] }}>
            <span style={{ fontWeight: 600, fontSize: 13.5 }}>Unsaved preferences</span>
            <div style={{ display: 'flex', gap: 8 }}>
              <button className="cb-btn cb-btn-ghost cb-btn-sm" onClick={() => setDraftReduced(reduced)}>Discard</button>
              <button className="cb-btn cb-btn-ink cb-btn-sm" onClick={() => void save()}>Save preferences</button>
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  );
}
