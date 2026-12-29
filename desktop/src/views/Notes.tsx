import { useEffect, useMemo, useState } from 'react';
import Check from 'lucide-react/dist/esm/icons/check.js';
import FileText from 'lucide-react/dist/esm/icons/file-text.js';
import ListTodo from 'lucide-react/dist/esm/icons/list-todo.js';
import Loader2 from 'lucide-react/dist/esm/icons/loader-2.js';
import Sparkles from 'lucide-react/dist/esm/icons/sparkles.js';
import Trash2 from 'lucide-react/dist/esm/icons/trash-2.js';
import { api, errorText } from '../lib/api';
import DictationDune from '../components/DictationDune';
import type { Navigate, ToastFn } from '../App';

interface Props {
  onNavigate: Navigate;
  onToast: ToastFn;
}

interface DraftNote {
  title: string;
  body: string;
  tags: string[];
  keep: boolean;
}

interface DraftTask {
  title: string;
  due: string | null;
  priority: number;
  tags: string[];
  keep: boolean;
}

interface DraftLink {
  from: string;
  to: string;
}

/**
 * A scrap block and a button. "Organiser" asks one provider for structure and shows what came back —
 * notes, tasks, tags and the links between notes — and nothing is written until "Enregistrer".
 * The picture is plain SVG: no layout engine, so it cannot be the thing that breaks.
 */
export default function Notes({ onToast }: Props) {
  const [raw, setRaw] = useState('');
  const [presetId, setPresetId] = useState('groq');
  const [presets, setPresets] = useState<any[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [notes, setNotes] = useState<DraftNote[]>([]);
  const [tasks, setTasks] = useState<DraftTask[]>([]);
  const [links, setLinks] = useState<DraftLink[]>([]);


  useEffect(() => {
    api
      .providerPresets()
      .then((list) => setPresets(Array.isArray(list) ? list : []))
      .catch(() => undefined);
  }, []);

  const organize = async () => {
    const text = raw.trim();
    if (!text || busy) return;
    setBusy(true);
    setError('');
    try {
      const response = await api.organizeNotes(text, presetId, null);
      const result = response?.result ?? {};
      const nextNotes: DraftNote[] = (Array.isArray(result.notes) ? result.notes : []).map((note: any) => ({
        title: String(note?.title ?? 'Note'),
        body: String(note?.body ?? ''),
        tags: Array.isArray(note?.tags) ? note.tags.map(String) : [],
        keep: true,
      }));
      const nextTasks: DraftTask[] = (Array.isArray(result.tasks) ? result.tasks : []).map((task: any) => ({
        title: String(task?.title ?? 'Tâche'),
        due: task?.due ? String(task.due) : null,
        priority: Number(task?.priority ?? 2) || 2,
        tags: Array.isArray(task?.tags) ? task.tags.map(String) : [],
        keep: true,
      }));
      const nextLinks: DraftLink[] = (Array.isArray(result.links) ? result.links : []).map((link: any) => ({
        from: String(link?.from ?? ''),
        to: String(link?.to ?? ''),
      }));
      setNotes(nextNotes);
      setTasks(nextTasks);
      setLinks(nextLinks);
      if (nextNotes.length === 0 && nextTasks.length === 0) {
        setError('La réponse ne contenait ni note ni tâche exploitable.');
      }
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  const save = async () => {
    if (busy) return;
    setBusy(true);
    let created = 0;
    try {
      for (const note of notes.filter((item) => item.keep && item.title.trim())) {
        await api.saveNote({ id: null, title: note.title.trim(), body: note.body, tags: note.tags });
        created += 1;
      }
      for (const task of tasks.filter((item) => item.keep && item.title.trim())) {
        // The model answers with a date, the task store wants milliseconds. 09:00 local keeps a date-only
        // answer from landing on the previous day through a timezone shift.
        const dueAt = task.due ? Date.parse(`${task.due}T09:00:00`) : null;
        await api.createTask({
          title: task.title.trim(),
          tags: task.tags,
          priority: task.priority,
          dueAt: Number.isFinite(dueAt) ? dueAt : null,
        });
        created += 1;
      }
      onToast('Enregistré', `${created} élément(s) créés`);
      setNotes([]);
      setTasks([]);
      setLinks([]);
      setRaw('');
    } catch (err) {
      onToast('Enregistrement impossible', errorText(err), 'error');
    } finally {
      setBusy(false);
    }
  };

  const graph = useMemo(() => {
    const titles = notes
      .filter((note) => note.keep)
      .map((note) => note.title.trim())
      .filter(Boolean);
    const cx = 320;
    const cy = 175;
    const radius = 125;
    const positions = new Map<string, { x: number; y: number }>();
    positions.set('Notes', { x: cx, y: cy });
    titles.forEach((title, index) => {
      const angle = (Math.PI * 2 * index) / Math.max(titles.length, 1) - Math.PI / 2;
      positions.set(title, { x: cx + Math.cos(angle) * radius, y: cy + Math.sin(angle) * radius });
    });
    const edges: DraftLink[] = titles.map((title) => ({ from: 'Notes', to: title }));
    for (const link of links) {
      if (link.from !== link.to && positions.has(link.from) && positions.has(link.to)) edges.push(link);
    }
    const at = (name: string) => positions.get(name) ?? { x: cx, y: cy };
    return { titles, edges, at };
  }, [notes, links]);

  const pending = notes.filter((note) => note.keep).length + tasks.filter((task) => task.keep).length;

  return (
    <div className="view cb-page">
      <div className="cb-pagehead">
        <div>
          <h1 className="cb-pagetitle">Notes</h1>
          <div className="cb-pagesub">Colle en vrac, organise, relis, puis enregistre. Rien n'est écrit avant ton accord.</div>
        </div>
        <div className="cb-pageactions">
          <select className="input" value={presetId} onChange={(event) => setPresetId(event.target.value)} disabled={busy}>
            {presets.map((item) => (
              <option key={item.id} value={item.id}>
                {item.name}
              </option>
            ))}
            {presets.length === 0 ? <option value="groq">Groq (API key)</option> : null}
          </select>
          <button className="btn primary" onClick={() => void organize()} disabled={busy || !raw.trim()}>
            {busy ? <Loader2 size={14} /> : <Sparkles size={14} />} Organiser
          </button>
          <button className="btn" onClick={() => void save()} disabled={busy || pending === 0}>
            <Check size={14} /> Enregistrer {pending > 0 ? `(${pending})` : ''}
          </button>
        </div>
      </div>

      {error ? <div className="msg error" style={{ marginBottom: 14 }}>{error}</div> : null}

      <div className="cb-cols"><div className="cb-colmain">
      <div className="panel" style={{ marginBottom: 14 }}>
        <div className="panel-head">
          <div className="panel-title">Notes en vrac</div>
          <span className="hint">{raw.length} caractères</span>
        </div>
        <div className="panel-body">
          <DictationDune
            microphone
            lang="fr-FR"
            value={raw}
            onTranscript={(text) => setRaw(text)}
            placeholder="Colle du texte, ou appuie sur le micro et parle…"
            listeningLabel="Dicte maintenant…"
            processingLabel="Prêt"
            color="#ededeb"
            muted="#8e8e8a"
            surface="#161616"
            border="rgba(255,255,255,0.085)"
            buttonColor="#262626"
            font="'Urbanist','Segoe UI Variable Display','Segoe UI',system-ui,sans-serif"
            ariaLabel="Dictée"
            style={{ minHeight: 0, height: 190, marginBottom: 12 }}
            onError={(e) => onToast('Micro', e.message, 'error')}
          />
          <textarea
            className="input"
            style={{ minHeight: 160, fontFamily: 'inherit', resize: 'vertical' }}
            value={raw}
            onChange={(event) => setRaw(event.target.value)}
            placeholder="Colle ici tout ce qui traîne : idées, courses, appels à passer, liens, restes de réunion…"
          />
        </div>
      </div>

      {notes.length + tasks.length > 0 ? (
        
          <div className="panel">
            <div className="panel-head">
              <div className="panel-title"><FileText size={12} /> Notes proposées</div>
              <span className="hint">{notes.length}</span>
            </div>
            <div className="panel-body">
              {notes.map((note, index) => (
                <div key={`note-${index}`} style={{ marginBottom: 10, paddingBottom: 10, borderBottom: '1px solid var(--border)' }}>
                  <div className="row" style={{ gap: 8, alignItems: 'center' }}>
                    <input
                      type="checkbox"
                      checked={note.keep}
                      onChange={(event) =>
                        setNotes((list) => list.map((item, i) => (i === index ? { ...item, keep: event.target.checked } : item)))
                      }
                    />
                    <input
                      className="input"
                      value={note.title}
                      onChange={(event) =>
                        setNotes((list) => list.map((item, i) => (i === index ? { ...item, title: event.target.value } : item)))
                      }
                    />
                    <button
                      className="icon-btn"
                      aria-label="Retirer cette note"
                      onClick={() => setNotes((list) => list.filter((_, i) => i !== index))}
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                  <textarea
                    className="input"
                    style={{ marginTop: 6, minHeight: 70, fontFamily: 'inherit' }}
                    value={note.body}
                    onChange={(event) =>
                      setNotes((list) => list.map((item, i) => (i === index ? { ...item, body: event.target.value } : item)))
                    }
                  />
                  {note.tags.length > 0 ? (
                    <div className="row" style={{ gap: 6, marginTop: 6, flexWrap: 'wrap' }}>
                      {note.tags.map((tag) => (
                        <span key={tag} className="chip">{tag}</span>
                      ))}
                    </div>
                  ) : null}
                </div>
              ))}
              {notes.length === 0 ? <div className="hint">Aucune note proposée.</div> : null}
            </div>
          </div>

          
      ) : null}

      
      </div><aside className="cb-colside">
      {tasks.length > 0 ? (
        <div className="panel">
            <div className="panel-head">
              <div className="panel-title"><ListTodo size={12} /> Tâches proposées</div>
              <span className="hint">{tasks.length}</span>
            </div>
            <div className="panel-body">
              {tasks.map((task, index) => (
                <div key={`task-${index}`} className="row" style={{ gap: 8, alignItems: 'center', marginBottom: 8 }}>
                  <input
                    type="checkbox"
                    checked={task.keep}
                    onChange={(event) =>
                      setTasks((list) => list.map((item, i) => (i === index ? { ...item, keep: event.target.checked } : item)))
                    }
                  />
                  <input
                    className="input"
                    value={task.title}
                    onChange={(event) =>
                      setTasks((list) => list.map((item, i) => (i === index ? { ...item, title: event.target.value } : item)))
                    }
                  />
                  <span className="chip">P{task.priority}</span>
                </div>
              ))}
              {tasks.length === 0 ? <div className="hint">Aucune tâche proposée.</div> : null}
            </div>
          </div>
      ) : null}
      {graph.titles.length > 0 ? (
        <div className="panel">
          <div className="panel-head">
            <div className="panel-title">Carte mentale</div>
            <span className="hint">{graph.titles.length} note(s) · {graph.edges.length} lien(s)</span>
          </div>
          <div className="panel-body">
            <svg viewBox="0 0 640 350" width="100%" height={330} role="img" aria-label="Carte des notes et de leurs liens">
              {graph.edges.map((edge, index) => {
                const a = graph.at(edge.from);
                const b = graph.at(edge.to);
                return (
                  <line key={`edge-${index}`} x1={a.x} y1={a.y} x2={b.x} y2={b.y} stroke="var(--border)" strokeWidth={1.5} />
                );
              })}
              {Array.from(graph.at('Notes') ? [['Notes', graph.at('Notes')] as const] : []).map(([name, point]) => (
                <g key="center">
                  <circle cx={point.x} cy={point.y} r={26} fill="var(--accent, #a9a9a5)" opacity={0.9} />
                  <text x={point.x} y={point.y + 4} textAnchor="middle" fontSize={11} fill="#fff">{name}</text>
                </g>
              ))}
              {graph.titles.map((title) => {
                const point = graph.at(title);
                return (
                  <g key={`node-${title}`}>
                    <circle cx={point.x} cy={point.y} r={8} fill="var(--border)" />
                    <text x={point.x} y={point.y - 14} textAnchor="middle" fontSize={11} fill="currentColor">
                      {title.length > 22 ? `${title.slice(0, 21)}…` : title}
                    </text>
                  </g>
                );
              })}
            </svg>
          </div>
        </div>
      ) : null}
      </aside></div>
    </div>
  );
}
