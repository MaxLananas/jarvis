import { useEffect, useMemo, useRef, useState } from 'react';
import * as Dialog from '@radix-ui/react-dialog';
import { motion, useReducedMotion } from 'motion/react';
import AppWindow from 'lucide-react/dist/esm/icons/app-window.js';
import Bot from 'lucide-react/dist/esm/icons/bot.js';
import FileText from 'lucide-react/dist/esm/icons/file-text.js';
import FolderKanban from 'lucide-react/dist/esm/icons/folder-kanban.js';
import LayoutDashboard from 'lucide-react/dist/esm/icons/layout-dashboard.js';
import ListTodo from 'lucide-react/dist/esm/icons/list-todo.js';
import MemoryStick from 'lucide-react/dist/esm/icons/memory-stick.js';
import MessageSquare from 'lucide-react/dist/esm/icons/message-square.js';
import Monitor from 'lucide-react/dist/esm/icons/monitor.js';
import Plus from 'lucide-react/dist/esm/icons/plus.js';
import Search from 'lucide-react/dist/esm/icons/search.js';
import SettingsIcon from 'lucide-react/dist/esm/icons/settings.js';
import StickyNote from 'lucide-react/dist/esm/icons/sticky-note.js';
import Workflow from 'lucide-react/dist/esm/icons/workflow.js';
import { api, errorText } from '../lib/api';
import type { Navigate, ToastFn, ViewId } from '../App';

interface Item {
  id: string;
  title: string;
  subtitle?: string;
  kind: string;
  icon: React.ReactNode;
  run: () => void;
}

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onNavigate: Navigate;
  onToast: ToastFn;
  onRefresh: () => void;
}

/** Raycast-style fuzzy match: every character of the query appears in order. */
export function fuzzy(text: string, query: string): number {
  const haystack = text.toLowerCase();
  const needle = query.toLowerCase().trim();
  if (!needle) return 1;
  if (haystack.startsWith(needle)) return 100;
  if (haystack.includes(needle)) return 60;
  let index = 0;
  let score = 0;
  let streak = 0;
  for (const char of needle) {
    const found = haystack.indexOf(char, index);
    if (found === -1) return 0;
    streak = found === index ? streak + 1 : 0;
    score += 4 + streak * 3 - Math.min(found - index, 6);
    index = found + 1;
  }
  return Math.max(1, score);
}

const icon = (node: React.ReactNode) => <span style={{ color: 'var(--muted)', display: 'grid' }}>{node}</span>;

export default function CommandPalette({ open, onOpenChange, onNavigate, onToast, onRefresh }: Props) {
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<any>({ apps: [], notes: [], tasks: [], projects: [], files: [], memories: [] });
  const [selected, setSelected] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);
  const reduced = useReducedMotion();

  useEffect(() => {
    if (!open) {
      setQuery('');
      setSelected(0);
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const term = query.trim();
    if (!term) {
      setResults({ apps: [], notes: [], tasks: [], projects: [], files: [], memories: [] });
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const found = await api.universalSearch(term);
        if (!cancelled) setResults(found);
      } catch {
        if (!cancelled) setResults({ apps: [], notes: [], tasks: [], projects: [], files: [], memories: [] });
      }
    }, 100);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [query, open]);

  const close = () => onOpenChange(false);

  const commands = useMemo<Item[]>(() => {
    const go = (view: ViewId, subtitle?: string, extra?: string): Item => ({
      id: `nav-${view}${extra ?? ''}`,
      title: view === 'home' ? 'Command Center' : view.charAt(0).toUpperCase() + view.slice(1),
      subtitle: subtitle ?? 'Open view',
      kind: 'command',
      icon: icon(
        view === 'home' ? <LayoutDashboard size={15} /> : view === 'chat' ? <MessageSquare size={15} /> : view === 'agents' ? <Bot size={15} /> : view === 'workspace' ? <ListTodo size={15} /> : view === 'computer' ? <Monitor size={15} /> : view === 'automations' ? <Workflow size={15} /> : <SettingsIcon size={15} />,
      ),
      run: () => onNavigate(view, extra ? { noteId: extra } : undefined),
    });
    return [
      go('home', 'Today, projects, approvals'),
      go('chat', 'Talk to Jarvis with tools'),
      go('agents', 'Providers, tools, running work'),
      go('workspace', 'Tasks, notes, projects'),
      go('computer', 'Processes, windows, screenshot'),
      go('automations', 'Visual workflows'),
      go('settings', 'Models, Telegram, hotkey, backup'),
      {
        id: 'action-new-chat',
        title: 'New conversation',
        subtitle: 'Start a fresh Jarvis chat',
        kind: 'action',
        icon: icon(<Plus size={15} />),
        run: () => {
          onNavigate('chat', { chatSeed: '__new__' });
        },
      },
      {
        id: 'action-daily-note',
        title: "Open today's daily note",
        subtitle: 'Markdown daily note in the knowledge base',
        kind: 'action',
        icon: icon(<StickyNote size={15} />),
        run: async () => {
          try {
            const note = await api.dailyNote();
            onNavigate('workspace', { noteId: note.id });
          } catch (error) {
            onToast('Could not open the daily note', errorText(error), 'error');
          }
        },
      },
      {
        id: 'action-backup',
        title: 'Export a backup',
        subtitle: 'Write a JSON bundle of tasks, notes, workflows and memories',
        kind: 'action',
        icon: icon(<FolderKanban size={15} />),
        run: async () => {
          try {
            const result = await api.backupExport();
            onToast('Backup written', result.path);
            onRefresh();
          } catch (error) {
            onToast('Backup failed', errorText(error), 'error');
          }
        },
      },
    ];
  }, [onNavigate, onToast, onRefresh]);

  const items = useMemo<Item[]>(() => {
    const term = query.trim();
    const commandHits = commands
      .map((command) => ({ command, score: fuzzy(`${command.title} ${command.subtitle ?? ''}`, term) }))
      .filter((hit) => hit.score > 0)
      .sort((a, b) => b.score - a.score)
      .map((hit) => hit.command);

    const dynamic: Item[] = [
      ...(results.apps ?? []).map((app: any) => ({
        id: `app-${app.id}`,
        title: app.title,
        subtitle: 'Launch application',
        kind: 'app',
        icon: icon(<AppWindow size={15} />),
        run: async () => {
          try {
            await api.launchApp(app.title);
            onToast('Launched', app.title);
          } catch (error) {
            onToast('Could not launch', errorText(error), 'error');
          }
        },
      })),
      ...(results.notes ?? []).map((note: any) => ({
        id: `note-${note.id}`,
        title: note.title,
        subtitle: note.subtitle || 'Open note',
        kind: 'note',
        icon: icon(<FileText size={15} />),
        run: () => onNavigate('workspace', { noteId: note.id }),
      })),
      ...(results.tasks ?? []).map((task: any) => ({
        id: `task-${task.id}`,
        title: task.title,
        subtitle: task.subtitle,
        kind: 'task',
        icon: icon(<ListTodo size={15} />),
        run: () => onNavigate('workspace'),
      })),
      ...(results.projects ?? []).map((project: any) => ({
        id: `project-${project.id}`,
        title: project.title,
        subtitle: project.subtitle,
        kind: 'project',
        icon: icon(<FolderKanban size={15} />),
        run: () => onNavigate('workspace'),
      })),
      ...(results.files ?? []).map((file: any) => ({
        id: `file-${file.id}`,
        title: file.title,
        subtitle: 'Workspace file',
        kind: 'file',
        icon: icon(<FileText size={15} />),
        run: () => onNavigate('computer'),
      })),
      ...(results.memories ?? []).map((memory: any) => ({
        id: `memory-${memory.id}`,
        title: memory.title,
        subtitle: 'Saved memory',
        kind: 'memory',
        icon: icon(<MemoryStick size={15} />),
        run: () => onNavigate('workspace'),
      })),
    ];

    const merged: Item[] = [];
    const seen = new Set<string>();
    for (const item of [...(term ? dynamic : []), ...commandHits]) {
      if (!seen.has(item.id)) {
        seen.add(item.id);
        merged.push(item);
      }
    }
    return merged.slice(0, 40);
  }, [commands, query, results, onNavigate, onToast]);

  useEffect(() => {
    setSelected(0);
  }, [items.length, query]);

  useEffect(() => {
    const node = listRef.current?.querySelector<HTMLElement>(`[data-index="${selected}"]`);
    node?.scrollIntoView({ block: 'nearest' });
  }, [selected]);

  const execute = (item: Item | undefined) => {
    if (!item) return;
    close();
    void item.run();
  };

  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="overlay">
          <Dialog.Content
            className="palette"
            aria-describedby={undefined}
            onKeyDown={(event) => {
              if (event.key === 'ArrowDown') {
                event.preventDefault();
                setSelected((index) => (items.length ? (index + 1) % items.length : 0));
              } else if (event.key === 'ArrowUp') {
                event.preventDefault();
                setSelected((index) => (items.length ? (index - 1 + items.length) % items.length : 0));
              } else if (event.key === 'Enter') {
                event.preventDefault();
                execute(items[selected]);
              }
            }}
          >
            <Dialog.Title style={{ position: 'absolute', width: 1, height: 1, overflow: 'hidden', clip: 'rect(0 0 0 0)' }}>
              Command palette
            </Dialog.Title>
            <div className="palette-input-row">
              <Search size={17} style={{ color: 'var(--muted)' }} />
              <input
                className="palette-input"
                autoFocus
                placeholder="Search apps, notes, tasks, files, commands…"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                aria-label="Search"
              />
              <kbd>Esc</kbd>
            </div>
            <div className="palette-list" ref={listRef} role="listbox">
              {items.length === 0 ? (
                <div className="empty">
                  <strong>No results</strong>
                  Try a shorter word, or type a command such as “new chat”.
                </div>
              ) : (
                items.map((item, index) => (
                  <motion.button
                    key={item.id}
                    data-index={index}
                    role="option"
                    aria-selected={index === selected}
                    className={`palette-item ${index === selected ? 'active' : ''}`}
                    onMouseEnter={() => setSelected(index)}
                    onClick={() => execute(item)}
                    initial={reduced ? false : { opacity: 0 }}
                    animate={{ opacity: 1 }}
                    transition={{ duration: 0.09 }}
                  >
                    {item.icon}
                    <div className="grow" style={{ minWidth: 0 }}>
                      <div className="title truncate">{item.title}</div>
                      {item.subtitle ? <div className="sub truncate">{item.subtitle}</div> : null}
                    </div>
                    <span className="kind">{item.kind}</span>
                  </motion.button>
                ))
              )}
            </div>
            <div className="palette-foot">
              <span>
                <kbd>↑</kbd> <kbd>↓</kbd> navigate
              </span>
              <span>
                <kbd>Enter</kbd> run
              </span>
              <span style={{ marginLeft: 'auto' }}>
                Global launcher <kbd>Ctrl</kbd>+<kbd>Space</kbd>
              </span>
            </div>
          </Dialog.Content>
        </Dialog.Overlay>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
