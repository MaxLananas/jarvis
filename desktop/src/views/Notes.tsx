import { useEffect, useMemo, useRef, useState } from 'react';
import Check from 'lucide-react/dist/esm/icons/check.js';
import FileText from 'lucide-react/dist/esm/icons/file-text.js';
import ListTodo from 'lucide-react/dist/esm/icons/list-todo.js';
import Loader2 from 'lucide-react/dist/esm/icons/loader-2.js';
import Mic from 'lucide-react/dist/esm/icons/mic.js';
import MicOff from 'lucide-react/dist/esm/icons/mic-off.js';
import Sparkles from 'lucide-react/dist/esm/icons/sparkles.js';
import Trash2 from 'lucide-react/dist/esm/icons/trash-2.js';
import { api, errorText } from '../lib/api';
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
  const [listening, setListening] = useState(false);
  const [interim, setInterim] = useState('');
  const recogRef = useRef<any>(null);

  const toggleDictation = () => {
    const SpeechRec = (window as any).SpeechRecognition || (window as any).webkitSpeechRecognition;
    if (!SpeechRec) {
      onToast('Micro', 'Reconnaissance vocale non disponible dans ce navigateur.', 'error');
      return;
    }
    if (listening && recogRef.current) {
      recogRef.current.stop();
      setListening(false);
      setInterim('');
      return;
    }
    const rec = new SpeechRec();
    rec.lang = 'fr-FR';
    rec.continuous = true;
    rec.interimResults = true;
    rec.onresult = (ev: any) => {
      let live = '';
      let finalChunk = '';
      for (let i = ev.resultIndex; i < ev.results.length; i++) {
        const transcript = ev.results[i][0]?.transcript ?? '';
        if (ev.results[i].isFinal) {
          finalChunk += transcript + ' ';
        } else {
          live += transcript;
        }
      }
      if (finalChunk.trim()) {
        setRaw((prev) => (prev ? prev.trimEnd() + ' ' + finalChunk.trim() : finalChunk.trim()));
      }
      setInterim(live);
    };
    rec.onerror = () => {
      setListening(false);
      setInterim('');
    };
    rec.onend = () => {
      setListening(false);
      setInterim('');
    };
    recogRef.current = rec;
    rec.start();
    setListening(true);
    onToast('Dictée active', 'Parle normalement en français…');
  };

  useEffect(() => () => { try { recogRef.current?.stop(); } catch {} }, []);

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
    <div className="view">
      <div className="view-header">
        <div>
          <h1 className="view-title">Notes</h1>
          <div className="view-sub">Colle en vrac, organise, relis, puis enregistre. Rien n'est écrit avant ton accord.</div>
        </div>
        <div className="view-actions">
          <select className="input" value={presetId} onChange={(event) => setPresetId(event.target.value)} disabled={busy}>
            {presets.map((item) => (
              <option key={item.id} value={item.id}>
                {item.name}
              </option>
            ))}
            {presets.length === 0 ? <option value="groq">Groq (API key)</option> : null}
          </select>
          <button className={listening ? 'btn primary' : 'btn'} onClick={toggleDictation} title="Dicter au micro">
            {listening ? <MicOff size={14} /> : <Mic size={14} />} {listening ? 'Stop micro' : 'Dicter'}
          </button>
          <button className="btn primary" onClick={() => void organize()} disabled={busy || !raw.trim()}>
            {busy ? <Loader2 size={14} /> : <Sparkles size={14} />} Organiser
          </button>
          <button className="btn" onClick={() => void save()} disabled={busy || pending === 0}>
            <Check size={14} /> Enregistrer {pending > 0 ? `(${pending})` : ''}
          </button>
        </div>
      </div>

      {error ? <div className="msg error" style={{ marginBottom: 14 }}>{error}</div> : null}

      <div className="panel" style={{ marginBottom: 14 }}>
        <div className="panel-head">
          <div className="panel-title">Notes en vrac</div>
          <span className="hint">{listening ? 'Micro actif… ' + (interim || '') : raw.length + ' caractères'}</span>
        </div>
        <div className="panel-body">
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
        <div className="grid-2" style={{ marginBottom: 14 }}>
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
                  <circle cx={point.x} cy={point.y} r={26} fill="var(--accent, #6366f1)" opacity={0.9} />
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
    </div>
  );
}
