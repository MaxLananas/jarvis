import { useCallback, useEffect, useMemo, useState } from 'react';
import BarChart3 from 'lucide-react/dist/esm/icons/bar-chart-3.js';
import BookOpen from 'lucide-react/dist/esm/icons/book-open.js';
import Brain from 'lucide-react/dist/esm/icons/brain.js';
import Check from 'lucide-react/dist/esm/icons/check.js';
import Circle from 'lucide-react/dist/esm/icons/circle.js';
import Clock from 'lucide-react/dist/esm/icons/clock.js';
import FolderKanban from 'lucide-react/dist/esm/icons/folder-kanban.js';
import ListTodo from 'lucide-react/dist/esm/icons/list-todo.js';
import Plus from 'lucide-react/dist/esm/icons/plus.js';
import Search from 'lucide-react/dist/esm/icons/search.js';
import Sparkles from 'lucide-react/dist/esm/icons/sparkles.js';
import Trash2 from 'lucide-react/dist/esm/icons/trash-2.js';
import X from 'lucide-react/dist/esm/icons/x.js';
import { api, errorText } from '../lib/api';
import { formatDate, relativeTime } from '../lib/format';
import type { Navigate, ToastFn } from '../App';

interface Props {
  pendingNote: string | null;
  onNoteConsumed: () => void;
  onToast: ToastFn;
  onNavigate: Navigate;
}

type Tab = 'tasks' | 'projects' | 'review' | 'memory' | 'skills';

const pick = (row: any, ...keys: string[]): any => {
  for (const key of keys) {
    const value = row?.[key];
    if (value !== undefined && value !== null) return value;
  }
  return undefined;
};

const isDone = (task: any) => pick(task, 'status') === 'done' || !!pick(task, 'completedAt', 'completed_at');
const dueAt = (task: any) => pick(task, 'dueAt', 'due_at') as number | undefined;
const spent = (task: any) => Number(pick(task, 'spentMinutes', 'spent_minutes') ?? 0);
const estimate = (task: any) => pick(task, 'estimateMinutes', 'estimate_minutes') as number | undefined;

function Chip({ children, tone = 'plain' }: { children: React.ReactNode; tone?: 'plain' | 'warn' | 'ok' | 'accent' }) {
  return <span className={`ws-chip ws-chip-${tone}`}>{children}</span>;
}

export default function Workspace({ pendingNote, onNoteConsumed, onToast, onNavigate }: Props) {
  const [tab, setTab] = useState<Tab>('tasks');
  const [tasks, setTasks] = useState<any[]>([]);
  const [projects, setProjects] = useState<any[]>([]);
  const [memory, setMemory] = useState<any[]>([]);
  const [skills, setSkills] = useState<{ skills: any[]; count: number; drafts: number; root?: string }>({
    skills: [],
    count: 0,
    drafts: 0,
  });
  const [busy, setBusy] = useState(false);

  const reload = useCallback(async () => {
    const [t, p, m, s] = await Promise.allSettled([
      api.listTasks(true),
      api.listProjects(),
      api.listMemory(),
      api.skillsList(),
    ]);
    if (t.status === 'fulfilled') setTasks(t.value ?? []);
    if (p.status === 'fulfilled') setProjects(p.value ?? []);
    if (m.status === 'fulfilled') setMemory(m.value ?? []);
    if (s.status === 'fulfilled') setSkills(s.value as any);
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  // Une note arrivee de l'exterieur (palette, capture rapide) appartient a la vue Notes : on y va
  // plutot que d'ouvrir un onglet qui ne la montre pas.
  useEffect(() => {
    if (pendingNote) {
      onNavigate('notes', { noteId: pendingNote });
      onNoteConsumed();
    }
  }, [pendingNote, onNavigate, onNoteConsumed]);

  const stats = useMemo(() => {
    const open = tasks.filter((task) => !isDone(task));
    const now = Date.now();
    const late = open.filter((task) => (dueAt(task) ?? Infinity) < now);
    const minutes = tasks.reduce((sum, task) => sum + spent(task), 0);
    return { open: open.length, late: late.length, minutes, total: tasks.length };
  }, [tasks]);

  return (
    <div className="view cb-page ws-view">
      <style>{STYLE}</style>

      <header className="cb-pagehead">
        <div>
          <h1 className="cb-pagetitle">Atelier</h1>
          <div className="cb-pagesub">
            Tâches, projets, mémoire et savoir-faire. Tout ce qui est appris reste à toi, en fichiers lisibles.
          </div>
        </div>
        <div className="cb-pageactions">
          <button className="btn" onClick={() => onNavigate('chat', { chatSeed: 'Aide-moi à organiser ma journée à partir de mes tâches ouvertes.' })}>
            <Sparkles size={14} /> Planifier avec Jarvis
          </button>
        </div>
      </header>

      <div className="ws-stats">
        <div className="ws-stat">
          <span className="ws-stat-value">{stats.open}</span>
          <span className="ws-stat-label">ouvertes</span>
        </div>
        <div className={`ws-stat${stats.late ? ' ws-stat-alert' : ''}`}>
          <span className="ws-stat-value">{stats.late}</span>
          <span className="ws-stat-label">en retard</span>
        </div>
        <div className="ws-stat">
          <span className="ws-stat-value">{Math.round(stats.minutes / 60)}h</span>
          <span className="ws-stat-label">de travail noté</span>
        </div>
        <div className="ws-stat">
          <span className="ws-stat-value">{skills.count}</span>
          <span className="ws-stat-label">compétences</span>
        </div>
      </div>

      <nav className="ws-tabs">
        {(
          [
            ['tasks', 'Tâches', ListTodo],
            ['projects', 'Projets', FolderKanban],
            ['review', 'Revue', BarChart3],
            ['memory', 'Mémoire', Brain],
            ['skills', 'Savoir-faire', BookOpen],
          ] as const
        ).map(([id, label, Icon]) => (
          <button key={id} className={`ws-tab${tab === id ? ' ws-tab-on' : ''}`} onClick={() => setTab(id as Tab)}>
            <Icon size={14} /> {label}
            {id === 'skills' && skills.drafts > 0 ? <span className="ws-badge">{skills.drafts}</span> : null}
          </button>
        ))}
      </nav>

      {tab === 'tasks' && <TasksTab tasks={tasks} projects={projects} reload={reload} onToast={onToast} busy={busy} setBusy={setBusy} />}
      {tab === 'projects' && <ProjectsTab projects={projects} tasks={tasks} reload={reload} onToast={onToast} />}
      {tab === 'review' && <ReviewTab tasks={tasks} projects={projects} skills={skills} />}
      {tab === 'memory' && <MemoryTab rows={memory} reload={reload} onToast={onToast} />}
      {tab === 'skills' && <SkillsTab state={skills} reload={reload} onToast={onToast} />}
    </div>
  );
}

function TasksTab({
  tasks,
  projects,
  reload,
  onToast,
  busy,
  setBusy,
}: {
  tasks: any[];
  projects: any[];
  reload: () => Promise<void>;
  onToast: ToastFn;
  busy: boolean;
  setBusy: (value: boolean) => void;
}) {
  const [text, setText] = useState('');
  const [projectId, setProjectId] = useState('');
  const [filter, setFilter] = useState<'open' | 'done' | 'all'>('open');
  const [needle, setNeedle] = useState('');

  const projectName = (id?: string) => projects.find((project) => pick(project, 'id') === id)?.name ?? '';

  const visible = useMemo(() => {
    const now = Date.now();
    return tasks
      .filter((task) => {
        const done = isDone(task);
        if (filter === 'open' && done) return false;
        if (filter === 'done' && !done) return false;
        if (projectId && pick(task, 'projectId', 'project_id') !== projectId) return false;
        if (needle && !String(pick(task, 'title') ?? '').toLowerCase().includes(needle.toLowerCase())) return false;
        return true;
      })
      .sort((a, b) => {
        const doneA = isDone(a) ? 1 : 0;
        const doneB = isDone(b) ? 1 : 0;
        if (doneA !== doneB) return doneA - doneB;
        const priority = Number(pick(b, 'priority') ?? 0) - Number(pick(a, 'priority') ?? 0);
        if (priority !== 0) return priority;
        return (dueAt(a) ?? now + 3.15e12) - (dueAt(b) ?? now + 3.15e12);
      });
  }, [tasks, filter, projectId, needle]);

  const add = async () => {
    const value = text.trim();
    if (!value || busy) return;
    setBusy(true);
    try {
      await api.quickAddTask(value, projectId || undefined);
      setText('');
      await reload();
      onToast('Tâche ajoutée', value.slice(0, 80));
    } catch (error) {
      onToast('Ajout impossible', errorText(error), 'error');
    } finally {
      setBusy(false);
    }
  };

  const complete = async (task: any) => {
    try {
      await api.completeTask(pick(task, 'id'));
      await reload();
    } catch (error) {
      onToast('Impossible de terminer', errorText(error), 'error');
    }
  };

  const remove = async (task: any) => {
    try {
      await api.deleteTask(pick(task, 'id'));
      await reload();
      onToast('Tâche supprimée');
    } catch (error) {
      onToast('Suppression impossible', errorText(error), 'error');
    }
  };

  const focus = async (task: any) => {
    try {
      await api.focusStart('work', 25, pick(task, 'id'));
      onToast('Session de 25 minutes lancée', String(pick(task, 'title') ?? ''));
    } catch (error) {
      onToast('Session impossible', errorText(error), 'error');
    }
  };

  return (
    <section className="ws-panel">
      <div className="ws-add">
        <input
          className="ws-input"
          placeholder="Ajouter une tâche et appuyer sur Entrée…"
          value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') void add();
          }}
        />
        <select className="ws-select" value={projectId} onChange={(event) => setProjectId(event.target.value)}>
          <option value="">sans projet</option>
          {projects.map((project) => (
            <option key={pick(project, 'id')} value={pick(project, 'id')}>
              {project.name}
            </option>
          ))}
        </select>
        <button className="btn btn-primary" disabled={busy || !text.trim()} onClick={() => void add()}>
          <Plus size={14} /> Ajouter
        </button>
      </div>

      <div className="ws-toolbar">
        <div className="ws-segment">
          {(['open', 'done', 'all'] as const).map((value) => (
            <button key={value} className={filter === value ? 'on' : ''} onClick={() => setFilter(value)}>
              {value === 'open' ? 'Ouvertes' : value === 'done' ? 'Terminées' : 'Toutes'}
            </button>
          ))}
        </div>
        <label className="ws-search">
          <Search size={14} />
          <input placeholder="Filtrer…" value={needle} onChange={(event) => setNeedle(event.target.value)} />
        </label>
      </div>

      <ul className="ws-list">
        {visible.length === 0 && <li className="ws-empty">Rien à afficher ici. Une tâche ajoutée plus haut apparaît immédiatement.</li>}
        {visible.map((task) => {
          const done = isDone(task);
          const due = dueAt(task);
          const late = !done && due !== undefined && due < Date.now();
          const project = projectName(pick(task, 'projectId', 'project_id'));
          return (
            <li key={pick(task, 'id')} className={`ws-row${done ? ' ws-row-done' : ''}`}>
              <button className="ws-check" onClick={() => void complete(task)} title="Terminer">
                {done ? <Check size={14} /> : <Circle size={14} />}
              </button>
              <div className="ws-row-main">
                <div className="ws-row-title">{pick(task, 'title')}</div>
                <div className="ws-row-meta">
                  {project && <Chip tone="accent">{project}</Chip>}
                  {due !== undefined && <Chip tone={late ? 'warn' : 'plain'}>{late ? 'en retard · ' : ''}{formatDate(due)}</Chip>}
                  {Number(pick(task, 'priority') ?? 0) > 0 && <Chip tone="warn">P{Number(pick(task, 'priority'))}</Chip>}
                  {spent(task) > 0 && (
                    <Chip>
                      <Clock size={11} /> {spent(task)} min{estimate(task) ? ` / ${estimate(task)}` : ''}
                    </Chip>
                  )}
                  {Array.isArray(pick(task, 'tags')) &&
                    (pick(task, 'tags') as string[]).slice(0, 3).map((tag) => <Chip key={tag}>#{tag}</Chip>)}
                </div>
              </div>
              <div className="ws-row-actions">
                {!done && (
                  <button className="ws-icon" title="Session de 25 minutes" onClick={() => void focus(task)}>
                    <Clock size={14} />
                  </button>
                )}
                <button className="ws-icon ws-danger" title="Supprimer" onClick={() => void remove(task)}>
                  <Trash2 size={14} />
                </button>
              </div>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function ProjectsTab({
  projects,
  tasks,
  reload,
  onToast,
}: {
  projects: any[];
  tasks: any[];
  reload: () => Promise<void>;
  onToast: ToastFn;
}) {
  const [name, setName] = useState('');
  const [color, setColor] = useState('#a9a9a5');

  const create = async () => {
    const value = name.trim();
    if (!value) return;
    try {
      await api.createProject(value, color);
      setName('');
      await reload();
      onToast('Projet créé', value);
    } catch (error) {
      onToast('Création impossible', errorText(error), 'error');
    }
  };

  const remove = async (project: any) => {
    try {
      await api.deleteProject(pick(project, 'id'));
      await reload();
      onToast('Projet supprimé');
    } catch (error) {
      onToast('Suppression impossible', errorText(error), 'error');
    }
  };

  return (
    <section className="ws-panel">
      <div className="ws-add">
        <input className="ws-input" placeholder="Nom du projet…" value={name} onChange={(event) => setName(event.target.value)} onKeyDown={(event) => event.key === 'Enter' && void create()} />
        <input className="ws-color" type="color" value={color} onChange={(event) => setColor(event.target.value)} />
        <button className="btn btn-primary" onClick={() => void create()} disabled={!name.trim()}>
          <Plus size={14} /> Créer
        </button>
      </div>

      <div className="ws-grid">
        {projects.length === 0 && <div className="ws-empty">Aucun projet. Un projet regroupe des tâches et sert de filtre partout ailleurs.</div>}
        {projects.map((project) => {
          const id = pick(project, 'id');
          const mine = tasks.filter((task) => pick(task, 'projectId', 'project_id') === id);
          const done = mine.filter(isDone).length;
          const ratio = mine.length ? Math.round((done / mine.length) * 100) : 0;
          return (
            <article key={id} className="ws-card">
              <div className="ws-card-top">
                <span className="ws-dot" style={{ background: pick(project, 'color') ?? '#a9a9a5' }} />
                <strong>{project.name}</strong>
                <button className="ws-icon ws-danger" onClick={() => void remove(project)} title="Supprimer">
                  <Trash2 size={13} />
                </button>
              </div>
              {project.description ? <p className="ws-card-sub">{project.description}</p> : null}
              <div className="ws-bar">
                <span style={{ width: `${ratio}%`, background: pick(project, 'color') ?? '#a9a9a5' }} />
              </div>
              <div className="ws-card-foot">
                <span>{mine.length - done} ouvertes</span>
                <span>{ratio}%</span>
              </div>
            </article>
          );
        })}
      </div>
    </section>
  );
}

function ReviewTab({ tasks, projects, skills }: { tasks: any[]; projects: any[]; skills: any }) {
  const days = useMemo(() => {
    const buckets: { label: string; count: number }[] = [];
    for (let index = 6; index >= 0; index -= 1) {
      const day = new Date();
      day.setHours(0, 0, 0, 0);
      day.setDate(day.getDate() - index);
      const next = day.getTime() + 86_400_000;
      const count = tasks.filter((task) => {
        const when = pick(task, 'completedAt', 'completed_at') as number | undefined;
        return when !== undefined && when >= day.getTime() && when < next;
      }).length;
      buckets.push({ label: day.toLocaleDateString('fr-FR', { weekday: 'short' }), count });
    }
    return buckets;
  }, [tasks]);

  const peak = Math.max(1, ...days.map((day) => day.count));
  const open = tasks.filter((task) => !isDone(task));
  const late = open.filter((task) => (dueAt(task) ?? Infinity) < Date.now()).slice(0, 6);

  return (
    <section className="ws-panel">
      <h2 className="ws-h2">Sept derniers jours</h2>
      <div className="ws-chart">
        {days.map((day) => (
          <div key={day.label} className="ws-chart-col">
            <div className="ws-chart-bar" style={{ height: `${Math.max(6, (day.count / peak) * 100)}%` }} title={`${day.count} terminée(s)`} />
            <span className="ws-chart-label">{day.label}</span>
            <span className="ws-chart-value">{day.count}</span>
          </div>
        ))}
      </div>

      <div className="ws-split">
        <div>
          <h2 className="ws-h2">En retard</h2>
          {late.length === 0 ? (
            <p className="ws-empty">Rien en retard. C'est rare, ça se savoure.</p>
          ) : (
            <ul className="ws-list">
              {late.map((task) => (
                <li key={pick(task, 'id')} className="ws-row">
                  <div className="ws-row-main">
                    <div className="ws-row-title">{pick(task, 'title')}</div>
                    <div className="ws-row-meta">
                      <Chip tone="warn">{formatDate(dueAt(task) ?? 0)}</Chip>
                    </div>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </div>
        <div>
          <h2 className="ws-h2">Ce que Jarvis a appris</h2>
          <p className="ws-empty">
            {skills.count} compétence(s) enregistrée(s)
            {skills.drafts ? `, dont ${skills.drafts} brouillon(s) à relire` : ''}. {projects.length} projet(s) suivi(s),{' '}
            {open.length} tâche(s) ouverte(s).
          </p>
        </div>
      </div>
    </section>
  );
}

function MemoryTab({ rows, reload, onToast }: { rows: any[]; reload: () => Promise<void>; onToast: ToastFn }) {
  const [text, setText] = useState('');
  const [kind, setKind] = useState('fact');
  const [needle, setNeedle] = useState('');

  const visible = rows.filter((row) => String(pick(row, 'text') ?? '').toLowerCase().includes(needle.toLowerCase()));

  const save = async () => {
    const value = text.trim();
    if (!value) return;
    try {
      await api.saveMemory(value, kind);
      setText('');
      await reload();
      onToast('Mémoire enregistrée');
    } catch (error) {
      onToast('Enregistrement impossible', errorText(error), 'error');
    }
  };

  return (
    <section className="ws-panel">
      <div className="ws-add">
        <input className="ws-input" placeholder="Quelque chose à retenir…" value={text} onChange={(event) => setText(event.target.value)} onKeyDown={(event) => event.key === 'Enter' && void save()} />
        <select className="ws-select" value={kind} onChange={(event) => setKind(event.target.value)}>
          <option value="fact">fait</option>
          <option value="preference">préférence</option>
          <option value="decision">décision</option>
        </select>
        <button className="btn btn-primary" onClick={() => void save()} disabled={!text.trim()}>
          <Plus size={14} /> Retenir
        </button>
      </div>
      <label className="ws-search ws-search-wide">
        <Search size={14} />
        <input placeholder="Chercher dans la mémoire…" value={needle} onChange={(event) => setNeedle(event.target.value)} />
      </label>
      <ul className="ws-list">
        {visible.length === 0 && <li className="ws-empty">Rien en mémoire pour l'instant.</li>}
        {visible.map((row) => (
          <li key={pick(row, 'id')} className="ws-row">
            <div className="ws-row-main">
              <div className="ws-row-title">{pick(row, 'text')}</div>
              <div className="ws-row-meta">
                <Chip tone="accent">{pick(row, 'kind') ?? 'fait'}</Chip>
                <Chip>{relativeTime(pick(row, 'createdAt', 'created_at'))}</Chip>
              </div>
            </div>
            <div className="ws-row-actions">
              <button
                className="ws-icon ws-danger"
                title="Supprimer"
                onClick={async () => {
                  try {
                    await api.deleteMemory(pick(row, 'id'));
                    await reload();
                  } catch (error) {
                    onToast('Suppression impossible', errorText(error), 'error');
                  }
                }}
              >
                <Trash2 size={14} />
              </button>
            </div>
          </li>
        ))}
      </ul>
    </section>
  );
}

function SkillsTab({ state, reload, onToast }: { state: any; reload: () => Promise<void>; onToast: ToastFn }) {
  const [open, setOpen] = useState<any | null>(null);
  const [needle, setNeedle] = useState('');
  const [hits, setHits] = useState<any[] | null>(null);
  const [draft, setDraft] = useState({ title: '', when: '', tags: '', body: '' });
  const [writing, setWriting] = useState(false);

  const skills: any[] = state.skills ?? [];
  const visible = hits ?? skills.filter((skill) => !String(skill.name).startsWith('_brouillons/'));
  const drafts = skills.filter((skill) => String(skill.name).startsWith('_brouillons/'));

  const search = async () => {
    if (!needle.trim()) {
      setHits(null);
      return;
    }
    try {
      const found = await api.skillSearch(needle.trim());
      setHits(found ?? []);
    } catch (error) {
      onToast('Recherche impossible', errorText(error), 'error');
    }
  };

  const read = async (name: string) => {
    try {
      setOpen(await api.skillRead(name));
    } catch (error) {
      onToast('Lecture impossible', errorText(error), 'error');
    }
  };

  const save = async () => {
    if (!draft.title.trim() || !draft.body.trim()) return;
    try {
      await api.skillSave({
        title: draft.title.trim(),
        when: draft.when.trim(),
        body: draft.body,
        tags: draft.tags
          .split(',')
          .map((tag) => tag.trim())
          .filter(Boolean),
      });
      setDraft({ title: '', when: '', tags: '', body: '' });
      setWriting(false);
      setHits(null);
      await reload();
      onToast('Compétence enregistrée', 'Elle sera proposée dès le prochain tour.');
    } catch (error) {
      onToast('Écriture impossible', errorText(error), 'error');
    }
  };

  const remove = async (name: string) => {
    try {
      await api.skillDelete(name);
      if (open?.name === name) setOpen(null);
      setHits(null);
      await reload();
      onToast('Compétence supprimée');
    } catch (error) {
      onToast('Suppression impossible', errorText(error), 'error');
    }
  };

  return (
    <section className="ws-panel ws-skills">
      <div className="ws-add">
        <label className="ws-search">
          <Search size={14} />
          <input
            placeholder="Chercher un savoir-faire…"
            value={needle}
            onChange={(event) => setNeedle(event.target.value)}
            onKeyDown={(event) => event.key === 'Enter' && void search()}
          />
        </label>
        <button className="btn" onClick={() => void search()}>
          Chercher
        </button>
        <button className="btn btn-primary" onClick={() => setWriting((value) => !value)}>
          <Plus size={14} /> Nouvelle compétence
        </button>
      </div>

      {writing && (
        <div className="ws-form">
          <input className="ws-input" placeholder="Titre" value={draft.title} onChange={(event) => setDraft({ ...draft, title: event.target.value })} />
          <input className="ws-input" placeholder="Quand s'en servir (une phrase)" value={draft.when} onChange={(event) => setDraft({ ...draft, when: event.target.value })} />
          <input className="ws-input" placeholder="Étiquettes séparées par des virgules" value={draft.tags} onChange={(event) => setDraft({ ...draft, tags: event.target.value })} />
          <textarea className="ws-textarea" rows={7} placeholder="Les étapes, en Markdown. Écris aussi ce qui a raté d'abord." value={draft.body} onChange={(event) => setDraft({ ...draft, body: event.target.value })} />
          <div className="ws-form-actions">
            <button className="btn" onClick={() => setWriting(false)}>
              Annuler
            </button>
            <button className="btn btn-primary" onClick={() => void save()} disabled={!draft.title.trim() || !draft.body.trim()}>
              Enregistrer
            </button>
          </div>
        </div>
      )}

      <div className="ws-skills-grid">
        <ul className="ws-list">
          {visible.length === 0 && <li className="ws-empty">Aucune compétence {hits ? 'ne correspond' : 'enregistrée'}.</li>}
          {visible.map((skill) => (
            <li key={skill.name} className={`ws-row ws-row-click${open?.name === skill.name ? ' ws-row-on' : ''}`} onClick={() => void read(skill.name)}>
              <div className="ws-row-main">
                <div className="ws-row-title">{skill.title ?? skill.name}</div>
                <div className="ws-row-meta">
                  <Chip>{skill.name}</Chip>
                  {skill.when ? <Chip tone="accent">{skill.when}</Chip> : null}
                  {Number(skill.uses ?? 0) > 0 ? <Chip tone="ok">utilisée {skill.uses}×</Chip> : null}
                </div>
              </div>
            </li>
          ))}
          {drafts.length > 0 && (
            <li className="ws-empty">
              {drafts.length} brouillon(s) proposé(s) par Jarvis après une tâche : {drafts.map((draft) => draft.name.replace('_brouillons/', '')).join(', ')}.
            </li>
          )}
        </ul>

        <aside className="ws-reader">
          {open ? (
            <>
              <div className="ws-reader-head">
                <div>
                  <strong>{open.title}</strong>
                  <div className="ws-row-meta">
                    <Chip>{open.name}</Chip>
                    <Chip>v{open.version}</Chip>
                    <Chip tone="ok">{open.uses} usage(s)</Chip>
                  </div>
                </div>
                <div className="ws-row-actions">
                  <button className="ws-icon ws-danger" title="Supprimer" onClick={() => void remove(open.name)}>
                    <Trash2 size={14} />
                  </button>
                  <button className="ws-icon" title="Fermer" onClick={() => setOpen(null)}>
                    <X size={14} />
                  </button>
                </div>
              </div>
              {open.when ? <p className="ws-reader-when">{open.when}</p> : null}
              <pre className="ws-reader-body">{open.body}</pre>
            </>
          ) : (
            <p className="ws-empty">Choisis une compétence à gauche pour lire ses étapes. Chaque lecture est tracée.</p>
          )}
        </aside>
      </div>
    </section>
  );
}

const STYLE = `
.ws-view { --ws-line: var(--border, rgba(255,255,255,.09)); --ws-card: var(--panel-2, rgba(255,255,255,.03)); }
.ws-stats { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; margin: 14px 0 18px; }
.ws-stat { background: var(--ws-card); border: 1px solid var(--ws-line); border-radius: 14px; padding: 12px 14px; display: flex; flex-direction: column; gap: 2px; }
.ws-stat-value { font-size: 22px; font-weight: 650; letter-spacing: -.02em; }
.ws-stat-label { font-size: 11.5px; opacity: .62; text-transform: uppercase; letter-spacing: .08em; }
.ws-stat-alert .ws-stat-value { color: #e8bd62; }
.ws-tabs { display: flex; gap: 6px; flex-wrap: wrap; margin-bottom: 14px; }
.ws-tab { display: inline-flex; align-items: center; gap: 7px; padding: 8px 13px; border-radius: 999px; border: 1px solid var(--ws-line); background: transparent; color: inherit; font-size: 13px; cursor: pointer; transition: background .15s, border-color .15s; }
.ws-tab:hover { background: rgba(255,255,255,.05); }
.ws-tab-on { background: rgba(255,255,255,.16); border-color: rgba(255,255,255,.5); }
.ws-badge { background: #e8bd62; color: #161616; font-size: 10px; font-weight: 700; border-radius: 999px; padding: 1px 6px; }
.ws-panel { display: flex; flex-direction: column; gap: 12px; }
.ws-add { display: flex; gap: 8px; flex-wrap: wrap; }
.ws-input, .ws-select, .ws-textarea { background: var(--ws-card); border: 1px solid var(--ws-line); color: inherit; border-radius: 10px; padding: 9px 12px; font: inherit; font-size: 13px; }
.ws-input { flex: 1 1 240px; }
.ws-textarea { width: 100%; resize: vertical; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12.5px; line-height: 1.55; }
.ws-color { width: 42px; height: 38px; padding: 2px; border-radius: 10px; border: 1px solid var(--ws-line); background: var(--ws-card); }
.ws-toolbar { display: flex; gap: 10px; align-items: center; justify-content: space-between; flex-wrap: wrap; }
.ws-segment { display: inline-flex; border: 1px solid var(--ws-line); border-radius: 999px; overflow: hidden; }
.ws-segment button { background: transparent; border: 0; color: inherit; padding: 7px 13px; font-size: 12.5px; cursor: pointer; opacity: .72; }
.ws-segment button.on { background: rgba(255,255,255,.18); opacity: 1; }
.ws-search { display: inline-flex; align-items: center; gap: 7px; background: var(--ws-card); border: 1px solid var(--ws-line); border-radius: 999px; padding: 7px 12px; }
.ws-search-wide { width: 100%; }
.ws-search input { background: transparent; border: 0; outline: none; color: inherit; font: inherit; font-size: 13px; width: 100%; }
.ws-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
.ws-row { display: flex; align-items: center; gap: 11px; padding: 10px 12px; border: 1px solid var(--ws-line); border-radius: 12px; background: var(--ws-card); }
.ws-row-click { cursor: pointer; }
.ws-row-click:hover { border-color: rgba(255,255,255,.45); }
.ws-row-on { border-color: rgba(255,255,255,.7); background: rgba(255,255,255,.1); }
.ws-row-done .ws-row-title { text-decoration: line-through; opacity: .5; }
.ws-row-main { flex: 1; min-width: 0; }
.ws-row-title { font-size: 13.5px; font-weight: 520; overflow: hidden; text-overflow: ellipsis; }
.ws-row-meta { display: flex; gap: 6px; flex-wrap: wrap; margin-top: 5px; align-items: center; }
.ws-row-actions { display: flex; gap: 4px; }
.ws-check { background: transparent; border: 1px solid var(--ws-line); color: inherit; border-radius: 999px; width: 26px; height: 26px; display: grid; place-items: center; cursor: pointer; flex: none; }
.ws-check:hover { border-color: rgba(255,255,255,.6); }
.ws-icon { background: transparent; border: 1px solid transparent; color: inherit; opacity: .7; border-radius: 8px; width: 28px; height: 28px; display: grid; place-items: center; cursor: pointer; }
.ws-icon:hover { opacity: 1; background: rgba(255,255,255,.07); }
.ws-danger:hover { color: #e8bd62; }
.ws-chip { display: inline-flex; align-items: center; gap: 4px; font-size: 11px; padding: 2px 8px; border-radius: 999px; border: 1px solid var(--ws-line); background: rgba(255,255,255,.03); opacity: .85; }
.ws-chip-accent { border-color: rgba(255,255,255,.45); color: #b8b8b4; }
.ws-chip-warn { border-color: rgba(255,138,91,.5); color: #f2937c; }
.ws-chip-ok { border-color: rgba(111,211,176,.45); color: #6fd3b0; }
.ws-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 10px; }
.ws-card { border: 1px solid var(--ws-line); border-radius: 14px; padding: 13px; background: var(--ws-card); display: flex; flex-direction: column; gap: 9px; }
.ws-card-top { display: flex; align-items: center; gap: 8px; }
.ws-card-top strong { flex: 1; font-size: 13.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.ws-card-sub { margin: 0; font-size: 12px; opacity: .65; }
.ws-dot { width: 9px; height: 9px; border-radius: 999px; flex: none; }
.ws-bar { height: 6px; border-radius: 999px; background: rgba(255,255,255,.08); overflow: hidden; }
.ws-bar span { display: block; height: 100%; border-radius: 999px; }
.ws-card-foot { display: flex; justify-content: space-between; font-size: 11.5px; opacity: .6; }
.ws-chart { display: flex; align-items: flex-end; gap: 10px; height: 150px; padding: 10px 4px 0; }
.ws-chart-col { flex: 1; display: flex; flex-direction: column; align-items: center; gap: 6px; height: 100%; justify-content: flex-end; }
.ws-chart-bar { width: 100%; max-width: 42px; border-radius: 8px 8px 4px 4px; background: linear-gradient(180deg, rgba(255,255,255,.85), rgba(255,255,255,.25)); }
.ws-chart-label { font-size: 11px; opacity: .6; text-transform: capitalize; }
.ws-chart-value { font-size: 11px; opacity: .85; }
.ws-split { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; margin-top: 8px; }
.ws-h2 { font-size: 12px; text-transform: uppercase; letter-spacing: .09em; opacity: .55; margin: 6px 0; font-weight: 600; }
.ws-empty { font-size: 12.5px; opacity: .55; padding: 12px; border: 1px dashed var(--ws-line); border-radius: 12px; list-style: none; }
.ws-form { display: flex; flex-direction: column; gap: 8px; border: 1px solid var(--ws-line); border-radius: 14px; padding: 12px; background: var(--ws-card); }
.ws-form-actions { display: flex; justify-content: flex-end; gap: 8px; }
.ws-skills-grid { display: grid; grid-template-columns: minmax(240px, 340px) 1fr; gap: 14px; align-items: start; }
.ws-reader { border: 1px solid var(--ws-line); border-radius: 14px; background: var(--ws-card); padding: 14px; min-height: 200px; }
.ws-reader-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 10px; }
.ws-reader-when { font-size: 12.5px; opacity: .7; margin: 9px 0 0; }
.ws-reader-body { margin: 10px 0 0; white-space: pre-wrap; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12.5px; line-height: 1.6; max-height: 46vh; overflow: auto; }
@media (max-width: 900px) { .ws-stats { grid-template-columns: repeat(2, 1fr); } .ws-split, .ws-skills-grid { grid-template-columns: 1fr; } }
`;
