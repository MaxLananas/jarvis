import { useCallback, useEffect, useMemo, useState } from 'react';
import AlertTriangle from 'lucide-react/dist/esm/icons/alert-triangle.js';
import ArrowRight from 'lucide-react/dist/esm/icons/arrow-right.js';
import CalendarClock from 'lucide-react/dist/esm/icons/calendar-clock.js';
import Check from 'lucide-react/dist/esm/icons/check.js';
import Command from 'lucide-react/dist/esm/icons/command.js';
import FolderKanban from 'lucide-react/dist/esm/icons/folder-kanban.js';
import History from 'lucide-react/dist/esm/icons/history.js';
import MessageSquare from 'lucide-react/dist/esm/icons/message-square.js';
import Plus from 'lucide-react/dist/esm/icons/plus.js';
import RefreshCw from 'lucide-react/dist/esm/icons/refresh-cw.js';
import Search from 'lucide-react/dist/esm/icons/search.js';
import ShieldAlert from 'lucide-react/dist/esm/icons/shield-alert.js';
import StickyNote from 'lucide-react/dist/esm/icons/sticky-note.js';
import Timer from 'lucide-react/dist/esm/icons/timer.js';
import { api, errorText } from '../lib/api';
import { dueLabel, formatDateTime, formatTime, priorityLabel, relativeTime } from '../lib/format';
import type { Navigate, ToastFn } from '../App';

const ACTIVITY_KINDS = ['all', 'tool', 'task', 'note', 'fs', 'telegram', 'automation', 'approval', 'workflow', 'secret', 'backup', 'project', 'memory', 'screen', 'app'];

interface Props {
  dashboard: any;
  onNavigate: Navigate;
  onRefresh: () => void;
  onOpenPalette: () => void;
  onToast: ToastFn;
}

export default function Home({ dashboard, onNavigate, onRefresh, onOpenPalette, onToast }: Props) {
  const [capture, setCapture] = useState('');
  const [busy, setBusy] = useState(false);
  const [actQuery, setActQuery] = useState('');
  const [actKind, setActKind] = useState('all');
  const [actItems, setActItems] = useState<any[]>([]);
  const [actError, setActError] = useState<string | null>(null);
  const refreshActivity = useCallback(async () => {
    try {
      setActItems(await api.listActivity(actQuery || undefined, 300, actKind));
      setActError(null);
    } catch (e) {
      setActError(errorText(e));
    }
  }, [actKind, actQuery]);
  useEffect(() => {
    const t = window.setTimeout(() => void refreshActivity(), 120);
    return () => window.clearTimeout(t);
  }, [refreshActivity]);

  const plan: any[] = dashboard?.plan ?? [];
  const upcoming: any[] = dashboard?.upcoming ?? [];
  const projects: any[] = dashboard?.projects ?? [];
  const notes: any[] = dashboard?.recentNotes ?? [];
  const activity: any[] = dashboard?.recentActivity ?? [];
  const stats = dashboard?.stats ?? { days: [] };
  const counts = dashboard?.counts ?? {};
  const maxDay = useMemo(() => Math.max(1, ...(stats.days ?? []).map((day: any) => day.completed ?? 0)), [stats]);

  const submitCapture = async () => {
    const text = capture.trim();
    if (!text) return;
    setBusy(true);
    try {
      const lower = text.toLowerCase();
      const task = lower.startsWith('todo ') || lower.startsWith('task ');
      if (task) {
        const offset = lower.startsWith('todo ') ? 5 : 5;
        const created = await api.quickAddTask(text.slice(offset).trim());
        onToast('Task added', created.title);
      } else {
        const result = await api.quickCapture(text);
        onToast(result.kind === 'task' ? 'Task added' : 'Note saved', result.title);
      }
      setCapture('');
      onRefresh();
    } catch (error) {
      onToast('Could not capture', errorText(error), 'error');
    } finally {
      setBusy(false);
    }
  };

  const complete = async (id: string) => {
    try {
      await api.completeTask(id);
      onRefresh();
    } catch (error) {
      onToast('Could not complete the task', errorText(error), 'error');
    }
  };

  return (
    <div className="view">
      <div className="hero">
        <div>
          <h1>{dashboard?.greeting ?? 'Welcome back'}</h1>
          <div className="hero-line">
            {dashboard?.localDate ? new Date(dashboard.localTime).toLocaleDateString('en-GB', { weekday: 'long', day: 'numeric', month: 'long', timeZone: 'America/Guadeloupe' }) : 'Loading…'}
            {' · '}
            {counts.open ?? 0} open · {counts.dueToday ?? 0} due today · {counts.overdue ?? 0} overdue
          </div>
        </div>
        <div className="hero-actions">
          <button className="btn" onClick={onOpenPalette}>
            <Command size={14} /> Command palette <kbd>Ctrl K</kbd>
          </button>
          <button className="btn primary" onClick={() => onNavigate('chat')}>
            <MessageSquare size={14} /> Ask Jarvis
          </button>
        </div>
      </div>

      <div className="quick-add">
        <input
          className="input"
          style={{ height: 38 }}
          placeholder="Quick capture — “todo Fix the Minecraft crash tomorrow !high #mod 45m” or a note…"
          value={capture}
          onChange={(event) => setCapture(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') void submitCapture();
          }}
        />
        <button className="btn primary" onClick={() => void submitCapture()} disabled={busy || !capture.trim()}>
          <Plus size={14} /> Capture
        </button>
      </div>

      {dashboard?.approvals?.length ? (
        <div className="panel" style={{ borderColor: 'var(--warn)', marginBottom: 16 }}>
          <div className="panel-body row">
            <ShieldAlert size={17} style={{ color: 'var(--warn)' }} />
            <div className="grow">
              <strong>{dashboard.approvals.length} action(s) waiting for your approval</strong>
              <div className="hint">{dashboard.approvals[0].explain || dashboard.approvals[0].tool}</div>
            </div>
            <button className="btn" onClick={() => onNavigate('agents')}>
              Review <ArrowRight size={13} />
            </button>
          </div>
        </div>
      ) : null}

      <div className="stat-strip">
        <div className="stat">
          <span className="stat-value">{counts.overdue ?? 0}</span>
          <span className="stat-label">Overdue</span>
        </div>
        <div className="stat">
          <span className="stat-value">{counts.dueToday ?? 0}</span>
          <span className="stat-label">Due today</span>
        </div>
        <div className="stat">
          <span className="stat-value">{stats.weekCompleted ?? 0}</span>
          <span className="stat-label">Done this week</span>
        </div>
        <div className="stat">
          <span className="stat-value">{Math.round((stats.weekMinutes ?? 0) / 60 * 10) / 10}h</span>
          <span className="stat-label">Tracked this week</span>
        </div>
        <div className="stat">
          <span className="stat-value">{dashboard?.running?.length ?? 0}</span>
          <span className="stat-label">Running now</span>
        </div>
      </div>

      <div className="grid-2">
        <div className="col">
          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">
                <Timer size={15} /> Today’s priorities
              </div>
              <button className="btn ghost small" onClick={() => onNavigate('workspace')}>
                Open workspace <ArrowRight size={12} />
              </button>
            </div>
            <div className="panel-body flush">
              {plan.length === 0 ? (
                <div className="empty">
                  <strong>Nothing planned yet</strong>
                  Add a task above with “todo …”, or ask Jarvis to plan your day.
                </div>
              ) : (
                plan.map((task) => (
                  <div className="task-row" key={task.id}>
                    <button className="task-check" aria-label={`Complete ${task.title}`} onClick={() => void complete(task.id)}>
                      <Check size={11} />
                    </button>
                    <div className="grow">
                      <div className="task-title">{task.title}</div>
                      <div className="task-meta">
                        {task.priority > 0 ? <span className={`chip ${task.priority >= 3 ? 'warn' : ''}`}>{priorityLabel(task.priority)}</span> : null}
                        {task.dueAt ? (
                          <span className={`chip ${task.dueAt < Date.now() ? 'danger' : ''}`}>
                            <CalendarClock size={11} /> {dueLabel(task.dueAt)}
                          </span>
                        ) : null}
                        {task.estimateMinutes ? <span className="chip">{task.estimateMinutes}m</span> : null}
                        {task.projectId ? <span className="chip indigo">{projects.find((p) => p.id === task.projectId)?.name ?? 'Project'}</span> : null}
                      </div>
                    </div>
                  </div>
                ))
              )}
            </div>
          </div>

          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">
                <CalendarClock size={15} /> Upcoming deadlines
              </div>
            </div>
            <div className="panel-body flush">
              {upcoming.length === 0 ? (
                <div className="empty">No deadlines in the next seven days.</div>
              ) : (
                upcoming.map((task) => (
                  <div className="list-row" key={task.id}>
                    <span className="dot warn" />
                    <span className="grow truncate">{task.title}</span>
                    <span className="muted mono" style={{ fontSize: 11.5 }}>
                      {formatDateTime(task.dueAt)}
                    </span>
                  </div>
                ))
              )}
            </div>
          </div>

          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">Completed · last 14 days</div>
              <span className="hint">{stats.totalCompleted ?? 0} total</span>
            </div>
            <div className="panel-body">
              <div className="bar-chart" role="img" aria-label="Tasks completed per day">
                {(stats.days ?? []).map((day: any) => (
                  <div key={day.date} className={`bar ${day.completed > 0 ? 'has' : ''}`} style={{ height: `${Math.max(4, (day.completed / maxDay) * 100)}%` }} title={`${day.date}: ${day.completed} completed`} />
                ))}
              </div>
              <div className="row" style={{ justifyContent: 'space-between', marginTop: 6 }}>
                <span className="hint">{stats.days?.[0]?.date?.slice(5)}</span>
                <span className="hint">today</span>
              </div>
            </div>
          </div>
        </div>

        <div className="col">
          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">
                <FolderKanban size={15} /> Active projects
              </div>
              <button className="btn ghost small" onClick={() => onNavigate('workspace')}>
                All projects
              </button>
            </div>
            <div className="panel-body flush">
              {projects.length === 0 ? (
                <div className="empty">No projects yet. Create one in the Workspace tab.</div>
              ) : (
                projects.map((project) => (
                  <div className="list-row" key={project.id}>
                    <span className="dot" style={{ background: project.color }} />
                    <span className="grow truncate">{project.name}</span>
                    <span className="muted">{project.openTasks} open</span>
                  </div>
                ))
              )}
            </div>
          </div>

          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">
                <StickyNote size={15} /> Recently captured
              </div>
              <button className="btn ghost small" onClick={() => onNavigate('workspace')}>
                Notes
              </button>
            </div>
            <div className="panel-body flush">
              {notes.length === 0 ? (
                <div className="empty">No notes yet. Press Ctrl+Space anywhere to capture one.</div>
              ) : (
                notes.map((note) => (
                  <div className="list-row clickable" key={note.id} onClick={() => onNavigate('workspace', { noteId: note.id })}>
                    <div className="grow" style={{ minWidth: 0 }}>
                      <div className="truncate" style={{ fontWeight: 550 }}>
                        {note.title}
                      </div>
                      <div className="hint truncate">{note.excerpt || 'Empty note'}</div>
                    </div>
                    <span className="hint">{relativeTime(note.updatedAt)}</span>
                  </div>
                ))
              )}
            </div>
          </div>

          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">
                <History size={15} /> Activity — full log
              </div>
              <button className="btn ghost small" onClick={() => void refreshActivity()}>
                <RefreshCw size={13} /> Refresh
              </button>
            </div>
            <div className="panel-body row wrap" style={{ gap: 8 }}>
              <div className="row grow" style={{ minWidth: 220, gap: 6 }}>
                <Search size={14} style={{ color: 'var(--muted)' }} />
                <input className="input" placeholder="Search title, detail or actor…" value={actQuery} onChange={(e) => setActQuery(e.target.value)} aria-label="Search activity" />
              </div>
              <select className="select" style={{ width: 170 }} value={actKind} onChange={(e) => setActKind(e.target.value)} aria-label="Filter by kind">
                {ACTIVITY_KINDS.map((k) => (
                  <option key={k} value={k}>{k === 'all' ? 'All kinds' : k}</option>
                ))}
              </select>
              <span className="hint">{actItems.length} entries</span>
            </div>
            {actError ? <div className="msg error" style={{ margin: '0 14px 10px' }}>{actError}</div> : null}
            <div className="panel-body flush" style={{ maxHeight: 440, overflowY: 'auto' }}>
              {actItems.length === 0 ? (
                <div className="empty">
                  <strong>No matching activity</strong>
                  Actions appear here as soon as Jarvis, Telegram or a workflow touches something.
                </div>
              ) : (
                actItems.map((item) => (
                  <div className="list-row" key={item.id} style={{ alignItems: 'flex-start', padding: '10px 16px' }}>
                    <History size={13} style={{ marginTop: 3, color: 'var(--muted)' }} />
                    <div className="grow" style={{ minWidth: 0 }}>
                      <div className="row wrap" style={{ gap: 7 }}>
                        <span style={{ fontWeight: 560 }}>{item.title}</span>
                        <span className={`chip ${item.actor === 'owner' ? '' : 'indigo'}`}>{item.actor}</span>
                        <span className={`chip ${item.status === 'ok' ? 'accent' : item.status === 'denied' ? 'warn' : 'danger'}`}>{item.status}</span>
                        <span className={`risk ${item.risk}`}>{item.risk}</span>
                        <span className="hint mono" style={{ fontSize: 10.5 }}>{item.kind}</span>
                      </div>
                      {item.detail ? (
                        <div className="hint" style={{ marginTop: 3, wordBreak: 'break-word', userSelect: 'text' }}>{item.detail}</div>
                      ) : null}
                    </div>
                    <div style={{ textAlign: 'right', flex: 'none' }}>
                      <div className="hint">{relativeTime(item.createdAt)}</div>
                      <div className="hint mono" style={{ fontSize: 10.5 }}>{formatDateTime(item.createdAt)}</div>
                    </div>
                  </div>
                ))
              )}
            </div>
          </div>

          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">Model & connection</div>
            </div>
            <div className="panel-body col" style={{ gap: 8 }}>
              <div className="row">
                <span className={`dot ${dashboard?.provider?.keySet ? 'ok' : 'warn'}`} />
                <span className="grow">
                  {dashboard?.provider?.keySet ? 'Provider connected' : 'No provider key yet'}
                </span>
                <span className="mono hint truncate" style={{ maxWidth: 160 }}>
                  {dashboard?.provider?.model}
                </span>
              </div>
              <div className="row">
                <span className={`dot ${dashboard?.telegram?.polling ? 'ok' : ''}`} />
                <span className="grow">Telegram</span>
                <span className="hint">{dashboard?.telegram?.polling ? 'polling' : dashboard?.telegram?.ownerId ? 'paired' : 'not paired'}</span>
              </div>
              <button className="btn small" onClick={() => onNavigate('settings')}>
                Configure
              </button>
            </div>
          </div>
        </div>
      </div>
      <div className="hint" style={{ marginTop: 18 }}>
        Local time {formatTime(Date.now())} · America/Guadeloupe · all data stays on this machine
      </div>
    </div>
  );
}
