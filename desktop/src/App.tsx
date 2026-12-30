import { useCallback, useEffect, useMemo, useRef, useState, type ComponentType } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { AnimatePresence, motion, useReducedMotion } from 'motion/react';
import {
  ChevronDown,
  Minus,
  Search,
  Square,
  X,
} from 'lucide-react';
import Brain from '@tabler/icons-react/icons/IconBrain';
import Monitor from '@tabler/icons-react/icons/IconDeviceDesktop';
import FileText from '@tabler/icons-react/icons/IconFileText';
import Command from '@tabler/icons-react/icons/IconFlask';
import GitBranch from '@tabler/icons-react/icons/IconGitPullRequest';
import HomeIcon from '@tabler/icons-react/icons/IconHome';
import Sparkles from 'lucide-react/dist/esm/icons/sparkles.js';
import LayoutDashboard from '@tabler/icons-react/icons/IconLayoutDashboard';
import ListTodo from '@tabler/icons-react/icons/IconListCheck';
import MessageSquare from '@tabler/icons-react/icons/IconMessage';
import Bot from '@tabler/icons-react/icons/IconRobot';
import SettingsIcon from '@tabler/icons-react/icons/IconSettings';
import Workflow from '@tabler/icons-react/icons/IconAutomation';
import { api, errorText, onJarvisEvent } from './lib/api';
import CommandPalette from './components/CommandPalette';
import WakeWordListener from './components/WakeWordListener';
import Corbel from './components/Corbel';
import Chat from './views/Chat';
import Agents from './views/Agents';
import AgentRuns from './views/AgentRuns';
import Workspace from './views/Workspace';
import Computer from './views/Computer';
import Automations from './views/Automations';
import Settings from './views/Settings';
import Notes from './views/Notes';
import PowerLab from './views/PowerLab';
import Cerveau from './views/Cerveau';
import Depot from './views/Depot';

export type ViewId = 'home' | 'chat' | 'agents' | 'agentruns' | 'workspace' | 'notes' | 'computer' | 'automations' | 'depot' | 'powerlab' | 'cerveau' | 'settings';

interface Toast {
  id: number;
  title: string;
  body?: string;
  kind?: 'info' | 'error';
}

const NAV: { id: ViewId; label: string; icon: ComponentType<any>; group: string }[] = [
  { id: 'home', label: 'Command Center', icon: LayoutDashboard, group: 'Overview' },
  { id: 'chat', label: 'Jarvis Chat', icon: MessageSquare, group: 'Assistant' },
  { id: 'agents', label: 'Agents', icon: Bot, group: 'Assistant' },
  { id: 'agentruns', label: 'Agent Runs', icon: Bot, group: 'Assistant' },
  { id: 'workspace', label: 'Workspace', icon: ListTodo, group: 'Personal' },
  { id: 'notes', label: 'Notes', icon: FileText, group: 'Personal' },
  { id: 'computer', label: 'Computer', icon: Monitor, group: 'Automation' },
  { id: 'automations', label: 'Actions', icon: Workflow, group: 'Automation' },
  { id: 'depot', label: 'Dépôt', icon: GitBranch, group: 'Automation' },
  { id: 'powerlab', label: 'Power Lab', icon: Command, group: 'Automation' },
  { id: 'cerveau', label: 'Cerveau', icon: Brain, group: 'Automation' },
  { id: 'settings', label: 'Settings', icon: SettingsIcon, group: 'System' },
];

function applyTheme(_theme: string) {
  // Corbel noir : theme is locked to dark (mono) everywhere.
  document.documentElement.dataset.theme = 'dark';
}

export default function App() {
  const [view, setView] = useState<ViewId>('home');
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [dashboard, setDashboard] = useState<any>(null);
  const [system, setSystem] = useState<any>(null);
  const [approvals, setApprovals] = useState<any[]>([]);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [theme, setTheme] = useState('dark');
  const [jarvisSettings, setJarvisSettings] = useState<any>(null);
  const [reduced, setReduced] = useState(false);
  const [pendingNote, setPendingNote] = useState<string | null>(null);
  const [chatSeed, setChatSeed] = useState<string | null>(null);
  const [corbelPage, setCorbelPage] = useState<'dashboard' | 'tasks' | 'today' | 'settings'>('dashboard');
  const toastId = useRef(1);
  const [loadError, setLoadError] = useState<string | null>(null);
  const motionReduced = useReducedMotion();

  const pushToast = useCallback((title: string, body?: string, kind: Toast['kind'] = 'info') => {
    const id = toastId.current++;
    setToasts((list) => [...list.slice(-3), { id, title, body, kind }]);
    window.setTimeout(() => setToasts((list) => list.filter((toast) => toast.id !== id)), 5200);
  }, []);

  const refreshDashboard = useCallback(async () => {
    try {
      const data = await api.dashboard();
      setDashboard(data);
      setApprovals(data.approvals ?? []);
      setLoadError(null);
    } catch (error) {
      setLoadError(errorText(error));
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const [boot, settings] = await Promise.all([api.bootstrap(), api.getSettings()]);
        if (cancelled) return;
        setSystem(boot.system);
        setTheme(settings.theme);
        setJarvisSettings(settings);
        setReduced(settings.reduceMotion === true || settings.reduceMotion === 'on' || Boolean(settings.reduceMotion));
        applyTheme(settings.theme);
        await refreshDashboard();
      } catch (error) {
        if (!cancelled) setLoadError(errorText(error));
      }
    })();
    const timer = window.setInterval(() => {
      refreshDashboard();
    }, 20_000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [refreshDashboard]);

  useEffect(() => {
    document.documentElement.dataset.motion = reduced || motionReduced ? 'off' : 'on';
  }, [reduced, motionReduced]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onJarvisEvent((event) => {
      if (event.type === 'approval.requested') {
        setApprovals((list) => (list.some((item) => item.id === event.id) ? list : [...list, event]));
      } else if (event.type === 'approval.expired') {
        setApprovals((list) => list.filter((item) => item.id !== event.id));
        pushToast('Approval expired', 'Nobody answered in two minutes, so the action was refused.');
      } else if (event.type === 'notification') {
        pushToast(String(event.title ?? 'Jarvis'), String(event.body ?? ''));
      } else if (event.type === 'chat.error' || event.type === 'automation.run') {
        if (event.type === 'automation.run' && event.status !== 'running') refreshDashboard();
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, [pushToast, refreshDashboard]);

  useEffect(() => {
    const onKey = (keyboard: KeyboardEvent) => {
      if ((keyboard.ctrlKey || keyboard.metaKey) && keyboard.key.toLowerCase() === 'k') {
        keyboard.preventDefault();
        setPaletteOpen((open) => !open);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const navigate = useCallback((next: ViewId, options?: { noteId?: string; chatSeed?: string }) => {
    if (options?.noteId) setPendingNote(options.noteId);
    if (options?.chatSeed) setChatSeed(options.chatSeed);
    setView(next);
    setPaletteOpen(false);
  }, []);

  const resolveApproval = useCallback(
    async (id: string, allow: boolean) => {
      setApprovals((list) => list.filter((item) => item.id !== id));
      try {
        await api.resolveApproval(id, allow);
      } catch (error) {
        pushToast('Could not answer the request', errorText(error), 'error');
      }
    },
    [pushToast],
  );

  const pendingApproval = approvals[0];
  const counts = dashboard?.counts ?? {};
  const navBadges: Partial<Record<ViewId, number>> = {
    workspace: counts.open ?? 0,
    agents: approvals.length,
  };

  const grouped = useMemo(() => {
    const groups: { group: string; items: typeof NAV }[] = [];
    for (const item of NAV) {
      const found = groups.find((group) => group.group === item.group);
      if (found) found.items.push(item);
      else groups.push({ group: item.group, items: [item] });
    }
    return groups;
  }, []);

  const win = getCurrentWindow();

  return (
    <>
      {(
        <div className="cb" data-theme="dark" data-palette="mono" style={{ position: 'fixed', inset: 0, zIndex: 70, pointerEvents: 'none', background: 'transparent' }}>
          <header className="cb-topbar" style={{ pointerEvents: 'auto', background: 'rgba(11,11,11,0.88)', backdropFilter: 'blur(16px)', padding: '14px 28px 12px' }}>
            <button className="cb-brand" data-tauri-drag-region onClick={() => { setCorbelPage('dashboard'); setView('home'); }}>
              <span className="cb-brand-mark"><Sparkles size={19} /></span>
              <span>
                <span className="cb-brand-name">Corbel</span>
                <span className="cb-brand-sub" style={{ display: 'block' }}>Jarvis · {system?.hostname || 'this PC'}</span>
              </span>
            </button>
            <nav className="cb-tabs" aria-label="Sections">
              <button className={`cb-tab ${view === 'home' && corbelPage === 'dashboard' ? 'on' : ''}`} onClick={() => { setCorbelPage('dashboard'); setView('home'); }} aria-current={view === 'home' && corbelPage === 'dashboard' ? 'page' : undefined}>
                <LayoutDashboard size={15} /> Dashboard
              </button>
              <button className={`cb-tab ${view === 'home' && corbelPage === 'tasks' ? 'on' : ''}`} onClick={() => { setCorbelPage('tasks'); setView('home'); }} aria-current={view === 'home' && corbelPage === 'tasks' ? 'page' : undefined}>
                <ListTodo size={15} /> Tasks{(dashboard?.counts?.open ?? 0) > 0 ? <span className="cnt">{dashboard.counts.open}</span> : null}
              </button>
              <button className={`cb-tab ${view === 'home' && corbelPage === 'today' ? 'on' : ''}`} onClick={() => { setCorbelPage('today'); setView('home'); }} aria-current={view === 'home' && corbelPage === 'today' ? 'page' : undefined}>
                <HomeIcon size={15} /> Today
              </button>
              <button className={`cb-tab ${view === 'chat' ? 'on' : ''}`} onClick={() => setView('chat')} title="Ask Jarvis" aria-current={view === 'chat' ? 'page' : undefined}>
                <Sparkles size={15} /> Ask Jarvis
              </button>
            </nav>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
              <button className="cb-btn cb-btn-sm" onClick={() => setPaletteOpen(true)} title="Search everything (Ctrl K)">
                <Search size={14} /> Search <span className="cb-kbd">Ctrl K</span>
              </button>
              <button className="cb-avatar-chip" onClick={() => setView('settings')} title="Settings" aria-label="Settings">
                <span className="cb-av" style={{ width: 36, height: 36, fontSize: 12.5, ['--h' as any]: 42 }}>MX</span>
              </button>
              <div className="cb-winbtns">
                <button className="cb-winbtn" onClick={() => win.minimize()} aria-label="Minimize"><Minus size={15} /></button>
                <button className="cb-winbtn" onClick={() => win.toggleMaximize()} aria-label="Maximize"><Square size={11} /></button>
                <button className="cb-winbtn close" onClick={() => win.close()} aria-label="Close"><X size={15} /></button>
              </div>
            </div>
          </header>
          <nav className="cb-docknav" aria-label="Dock" style={{ pointerEvents: 'auto' }}>
            {NAV.map((item) => {
              const Icon = item.icon;
              const badge = navBadges[item.id];
              const active = view === item.id;
              return (
                <button key={item.id} className="cb-dock-btn" data-on={active || undefined} onClick={() => { if (item.id === 'home') setCorbelPage('dashboard'); setView(item.id); }} aria-label={item.label} aria-current={active ? 'page' : undefined}>
                  <Icon size={21} /><span className="cb-tipr">{item.label}</span>
                  {badge ? <span style={{ position: 'absolute', top: 1, right: 1, minWidth: 18, height: 18, padding: '0 5px', borderRadius: 999, background: '#ededeb', color: '#111111', fontSize: 11, fontWeight: 700, lineHeight: '18px', textAlign: 'center' }}>{badge}</span> : null}
                </button>
              );
            })}
          </nav>
        </div>
      )}
      <div className="titlebar" style={{ display: 'none' }}>
        <div className="titlebar-drag" data-tauri-drag-region>
          <div className="brand-mark">J</div>
          <div>
            <div className="brand-name">Proxtrace Jarvis</div>
          </div>
          <div className="brand-sub" style={{ marginLeft: 8 }}>
            {system ? `${system.hostname || 'Windows'} · ${system.timezone}` : ''}
          </div>
        </div>
        <button className="titlebar-search" onClick={() => setPaletteOpen(true)} title="Universal search and commands">
          <Search size={13} />
          <span className="grow truncate" style={{ textAlign: 'left' }}>
            Search apps, notes, tasks, commands…
          </span>
          <kbd>Ctrl K</kbd>
        </button>
        <div style={{ width: 10 }} />
        <div className="titlebar-actions">
          <button className="win-btn" onClick={() => win.minimize()} aria-label="Minimize">
            <Minus size={14} />
          </button>
          <button className="win-btn" onClick={() => win.toggleMaximize()} aria-label="Maximize">
            <Square size={11} />
          </button>
          <button className="win-btn close" onClick={() => win.close()} aria-label="Close">
            <X size={14} />
          </button>
        </div>
      </div>

      <div className="shell" style={{ height: '100dvh', gridTemplateColumns: 'minmax(0,1fr)' }}>
        <aside className="sidebar" style={{ display: 'none' }}>
          {grouped.map((section) => (
            <div key={section.group}>
              <div className="nav-section">{section.group}</div>
              {section.items.map((item) => {
                const Icon = item.icon;
                const badge = navBadges[item.id];
                return (
                  <button
                    key={item.id}
                    className={`nav-item ${view === item.id ? 'active' : ''}`}
                    onClick={() => setView(item.id)}
                    aria-current={view === item.id ? 'page' : undefined}
                  >
                    <Icon size={15} strokeWidth={1.9} />
                    <span className="grow truncate">{item.label}</span>
                    {badge ? <span className={`nav-count ${item.id === 'agents' ? 'warn' : ''}`}>{badge}</span> : null}
                  </button>
                );
              })}
            </div>
          ))}
          <div className="sidebar-foot">
            <div className="health">
              <span className={`dot ${dashboard?.provider?.keySet ? 'ok' : 'warn'}`} />
              <span>Model {dashboard?.provider?.keySet ? 'connected' : 'not configured'}</span>
            </div>
            <div className="health">
              <span className={`dot ${dashboard?.telegram?.polling ? 'ok' : dashboard?.telegram?.ownerId ? 'warn' : ''}`} />
              <span>Telegram {dashboard?.telegram?.polling ? 'listening' : dashboard?.telegram?.ownerId ? 'paired' : 'idle'}</span>
            </div>
            <div className="health">
              <span className="dot ok" />
              <span>Local data only</span>
            </div>
          </div>
        </aside>

        <main className="main" style={view === 'home' ? { padding: 0, overflow: 'hidden' } : { padding: '80px 26px 28px 104px' }}>
          {loadError ? (
            <div className="view">
              <div className="panel" style={{ borderColor: 'var(--danger)' }}>
                <div className="panel-body">
                  <strong>Jarvis could not load its state.</strong>
                  <p className="hint" style={{ marginTop: 6 }}>
                    {loadError}
                  </p>
                  <button className="btn" style={{ marginTop: 10 }} onClick={() => refreshDashboard()}>
                    Try again
                  </button>
                </div>
              </div>
            </div>
          ) : (
            <AnimatePresence mode="wait" initial={false}>
              <motion.div
                key={view}
                style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}
                initial={motionReduced ? false : { opacity: 0, y: 5 }}
                animate={{ opacity: 1, y: 0 }}
                exit={motionReduced ? undefined : { opacity: 0, y: -4 }}
                transition={{ duration: 0.16, ease: [0.22, 0.9, 0.36, 1] }}
              >
                {view === 'home' && (
                  <Corbel
                    dashboard={dashboard}
                    system={system}
                    settings={jarvisSettings}
                    reduced={reduced}
                    onReducedChange={(v) => setReduced(v)}
                    onNavigate={navigate}
                    onRefresh={refreshDashboard}
                    onOpenPalette={() => setPaletteOpen(true)}
                    page={corbelPage}
                    onPageChange={setCorbelPage}
                    hideChrome
                    onToast={pushToast}
                  />
                )}
                {view === 'chat' && <Chat onNavigate={navigate} initialPrompt={chatSeed} onPromptConsumed={() => setChatSeed(null)} />}
                {view === 'agents' && <Agents onApproval={resolveApproval} onNavigate={navigate} onToast={pushToast} />}
                {view === 'agentruns' && <AgentRuns onToast={pushToast} />}
                {view === 'workspace' && (
                  <Workspace pendingNote={pendingNote} onNoteConsumed={() => setPendingNote(null)} onToast={pushToast} onNavigate={navigate} />
                )}
                {view === 'notes' && <Notes onNavigate={navigate} onToast={pushToast} />}
                {view === 'computer' && <Computer onToast={pushToast} />}
                {view === 'automations' && <Automations onToast={pushToast} />}
                {view === 'depot' && <Depot onToast={pushToast} />}
                {view === 'powerlab' && <PowerLab onToast={pushToast} />}
        {view === 'cerveau' && <Cerveau onToast={pushToast} />}
                                {view === 'settings' && (
                  <Settings
                    onThemeChange={(next) => {
                      setTheme(next);
                      applyTheme(next);
                    }}
                    onReducedChange={setReduced}
                    onToast={pushToast}
                  />
                )}
              </motion.div>
            </AnimatePresence>
          )}
        </main>
      </div>

      <WakeWordListener onNavigate={setView} onToast={pushToast} />
      <CommandPalette
        open={paletteOpen}
        onOpenChange={setPaletteOpen}
        onNavigate={navigate}
        onToast={pushToast}
        onRefresh={refreshDashboard}
      />

      {pendingApproval ? (
        <div className="overlay" role="alertdialog" aria-modal="true" aria-label="Approval needed">
          <div className="modal fade-in">
            <div className="row" style={{ marginBottom: 8 }}>
              <span className="risk high">high risk</span>
              <h2 className="grow" style={{ margin: 0 }}>
                Approval needed
              </h2>
            </div>
            <p>
              Jarvis wants to run <strong className="mono">{pendingApproval.tool}</strong>.
            </p>
            <p>{pendingApproval.explain || 'No explanation was given.'}</p>
            <pre>{JSON.stringify(pendingApproval.args ?? {}, null, 2)}</pre>
            <div className="modal-actions">
              <button className="btn" onClick={() => resolveApproval(pendingApproval.id, false)}>
                Deny
              </button>
              <button className="btn primary" onClick={() => resolveApproval(pendingApproval.id, true)} autoFocus>
                Allow once
              </button>
            </div>
            {approvals.length > 1 ? <div className="hint" style={{ marginTop: 10 }}>{approvals.length - 1} more request(s) waiting</div> : null}
          </div>
        </div>
      ) : null}

      <div className="toasts" aria-live="polite">
        <AnimatePresence>
          {toasts.map((toast) => (
            <motion.div
              key={toast.id}
              className={`toast ${toast.kind === 'error' ? 'error' : ''}`}
              initial={motionReduced ? false : { opacity: 0, x: 18 }}
              animate={{ opacity: 1, x: 0 }}
              exit={motionReduced ? undefined : { opacity: 0, x: 18 }}
              transition={{ duration: 0.18 }}
            >
              <div className="toast-title">{toast.title}</div>
              {toast.body ? <div className="hint">{toast.body}</div> : null}
            </motion.div>
          ))}
        </AnimatePresence>
      </div>
    </>
  );
}

export type Navigate = (view: ViewId, options?: { noteId?: string; chatSeed?: string }) => void;
export type ToastFn = (title: string, body?: string, kind?: 'info' | 'error') => void;
