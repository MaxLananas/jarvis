import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import Bot from 'lucide-react/dist/esm/icons/bot.js';
import ChevronDown from 'lucide-react/dist/esm/icons/chevron-down.js';
import MessageSquarePlus from 'lucide-react/dist/esm/icons/message-square-plus.js';
import Send from 'lucide-react/dist/esm/icons/send.js';
import Users from 'lucide-react/dist/esm/icons/users.js';
import Square from 'lucide-react/dist/esm/icons/square.js';
import Trash2 from 'lucide-react/dist/esm/icons/trash-2.js';
import Wrench from 'lucide-react/dist/esm/icons/wrench.js';
import { api, errorText, onJarvisEvent } from '../lib/api';
import { relativeTime } from '../lib/format';
import type { Navigate } from '../App';

interface Props {
  onNavigate: Navigate;
  initialPrompt: string | null;
  onPromptConsumed: () => void;
}

/**
 * Secours uniquement : la vraie liste vient de providerPresets() (les cinq ids Groq vérifiés sur
 * /openai/v1/models). Les anciens llama-3.3-70b-versatile et llama-3.1-8b-instant ont été retirés par
 * Groq et ne doivent plus apparaître nulle part, y compris ici.
 */
const FALLBACK_MODELS = [
  'openai/gpt-oss-120b',
  'openai/gpt-oss-20b',
  'qwen/qwen3.8-27b',
  'openai/gpt-oss-safeguard-20b',
  'allam-2-7b',
];

interface LiveTool {
  callId: string;
  name: string;
  args: any;
  risk: string;
  running?: boolean;
  ok?: boolean | null;
  result?: any;
}

export default function Chat({ onNavigate, initialPrompt, onPromptConsumed }: Props) {
  const [sessions, setSessions] = useState<any[]>([]);
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [messages, setMessages] = useState<any[]>([]);
  const [draft, setDraft] = useState('');
  const [streaming, setStreaming] = useState('');
  const [reasoningLive, setReasoningLive] = useState('');
  const [partialText, setPartialText] = useState('');
  const [delegatePreset, setDelegatePreset] = useState('dev-squad');
  const [teamRunId, setTeamRunId] = useState<string | null>(null);
  const [teamStatus, setTeamStatus] = useState<any | null>(null);
  const streamingRef = useRef('');
  const [offlineCount, setOfflineCount] = useState<number>(() => {
    try { return (JSON.parse(localStorage.getItem('jarvis-offline-queue') || '[]') as unknown[]).length; } catch { return 0; }
  });
  const [running, setRunning] = useState(false);
  const [liveTools, setLiveTools] = useState<LiveTool[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [model, setModel] = useState<string>('');
  const [defaultModel, setDefaultModel] = useState<string>('');
  const [showModel, setShowModel] = useState(false);
  const [presets, setPresets] = useState<any[]>([]);
  const [presetId, setPresetId] = useState<string>('groq');
  const [showProvider, setShowProvider] = useState(false);
  const [detected, setDetected] = useState<string[]>([]);
  const [detecting, setDetecting] = useState(false);
  const [multi, setMulti] = useState(false);
  const [multiPicks, setMultiPicks] = useState<string[]>([]);
  const [columns, setColumns] = useState<Record<string, { label: string; text: string; done: boolean; error?: string }>>({});
  const scrollRef = useRef<HTMLDivElement>(null);
  const sessionRef = useRef<string | null>(null);
  const draftRef = useRef<HTMLTextAreaElement>(null);

  const refreshSessions = useCallback(async () => {
    const list = await api.listSessions();
    setSessions(list);
    return list;
  }, []);

  const openSession = useCallback(async (id: string) => {
    setSessionId(id);
    sessionRef.current = id;
    setLiveTools([]);
    setStreaming('');
    setRunning(false);
    setError(null);
    try {
      setMessages(await api.listMessages(id));
    } catch (error) {
      setError(errorText(error));
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const [list, settings, providerList] = await Promise.all([
          refreshSessions(),
          api.getSettings().catch(() => null),
          api.providerPresets().catch(() => []),
        ]);
        if (cancelled) return;
        if (Array.isArray(providerList) && providerList.length > 0) setPresets(providerList);
        if (settings?.provider?.model) setDefaultModel(settings.provider.model);
        if (settings?.provider?.preset) setPresetId(settings.provider.preset);
        if (initialPrompt === '__new__') {
          onPromptConsumed();
          const created = await api.newSession();
          await refreshSessions();
          if (!cancelled) await openSession(created.id);
        } else if (list.length > 0) {
          await openSession(list[0].id);
        } else {
          const created = await api.newSession();
          await refreshSessions();
          if (!cancelled) await openSession(created.id);
        }
        if (initialPrompt && initialPrompt !== '__new__') {
          setDraft(initialPrompt);
          onPromptConsumed();
        }
      } catch (error) {
        if (!cancelled) setError(errorText(error));
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onJarvisEvent((event) => {
      if (event.sessionId !== sessionRef.current) return;
      if (event.type === 'chat.multi.delta') {
        const id = String(event.targetId ?? '');
        const label = String(event.label ?? event.model ?? id);
        const chunk = String(event.text ?? '');
        setColumns((prev) => ({
          ...prev,
          [id]: { label, text: (prev[id]?.text ?? '') + chunk, done: false },
        }));
      } else if (event.type === 'chat.multi.done') {
        const id = String(event.targetId ?? '');
        const label = String(event.label ?? id);
        setColumns((prev) => ({
          ...prev,
          [id]: { label, text: String(event.content ?? prev[id]?.text ?? ''), done: true },
        }));
      } else if (event.type === 'chat.multi.error') {
        const id = String(event.targetId ?? '');
        const label = String(event.label ?? id);
        setColumns((prev) => ({
          ...prev,
          [id]: { label, text: prev[id]?.text ?? '', done: true, error: String(event.message ?? 'échec') },
        }));
      } else if (event.type === 'chat.multi.finished') {
        setRunning(false);
        setStreaming('');
        setError(null);
        (async () => {
          try {
            setMessages(await api.listMessages(event.sessionId));
            await refreshSessions();
          } catch {
            /* the columns already say what happened */
          }
        })();
      } else if (event.type === 'chat.delta') {
        setStreaming((text) => text + String(event.text ?? ''));
        if (typeof event.reasoning === 'string' && event.reasoning) setReasoningLive(event.reasoning);
      } else if (event.type === 'chat.tool') {
        setLiveTools((tools) => {
          const existing = tools.find((tool) => tool.callId === event.callId);
          const next: LiveTool = {
            callId: event.callId,
            name: event.name,
            args: event.args,
            risk: event.risk,
            running: event.running === true,
            ok: event.ok,
            result: event.result,
          };
          if (existing) return tools.map((tool) => (tool.callId === event.callId ? { ...tool, ...next, running: event.running === true } : tool));
          return [...tools, next];
        });
      } else if (event.type === 'chat.done') {
        setRunning(false);
        setStreaming('');
        setReasoningLive('');
        setPartialText('');
        setLiveTools([]);
        (async () => {
          try {
            setMessages(await api.listMessages(event.sessionId));
            await refreshSessions();
          } catch {
            /* the message is already visible through the stream */
          }
        })();
      } else if (event.type === 'chat.error') {
        setRunning(false);
        setPartialText(streamingRef.current);
        setStreaming('');
        setReasoningLive('');
        setError(String(event.message ?? 'unknown error'));
      } else if (event.type === 'chat.cancelled') {
        setRunning(false);
        setPartialText(streamingRef.current);
        setStreaming('');
        setReasoningLive('');
        setError('Stopped.');
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, [refreshSessions]);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight, behavior: 'smooth' });
  }, [messages, streaming, liveTools.length]);

  useEffect(() => { streamingRef.current = streaming; }, [streaming]);

  // Délégation à l'équipe : suivi du run jusqu'à son insertion dans la conversation.
  useEffect(() => {
    if (!teamRunId) return;
    let alive = true;
    const t = setInterval(async () => {
      try {
        const st = await api.teamRunStatus(teamRunId);
        if (!alive) return;
        setTeamStatus(st);
        if (st.status !== 'running') {
          clearInterval(t);
          setTeamRunId(null);
          if (sessionId) {
            try { setMessages(await api.listMessages(sessionId)); } catch { /* la carte garde la réponse */ }
          }
        }
      } catch { /* prochain tic */ }
    }, 3000);
    return () => { alive = false; clearInterval(t); };
  }, [teamRunId, sessionId]);

  const newChat = async () => {
    const created = await api.newSession();
    await refreshSessions();
    await openSession(created.id);
    draftRef.current?.focus();
  };

  const removeSession = async (id: string) => {
    try {
      await api.deleteSession(id);
      const list = await refreshSessions();
      if (sessionId === id) {
        if (list.length > 0) await openSession(list[0].id);
        else await newChat();
      }
    } catch (error) {
      setError(errorText(error));
    }
  };

  const send = async () => {
    const text = draft.trim();
    if (!text || running || !sessionId) return;
    setDraft('');
    setError(null);
    setRunning(true);
    setStreaming('');
    setReasoningLive('');
    setPartialText('');
    setLiveTools([]);
    setMessages((list) => [...list, { id: `local-${Date.now()}`, role: 'user', content: text, createdAt: Date.now() }]);
    try {
      if (multi && multiPicks.length > 0) {
        setColumns({});
        await api.sendMessageMulti(
          sessionId,
          text,
          multiPicks.map((preset) => ({ preset })),
        );
      } else {
        await api.sendMessage(sessionId, text, model || null);
      }
    } catch (error) {
      setRunning(false);
      enqueueOffline(text);
      setError(errorText(error) + ' — message gardé en file hors-ligne');
    }
  };

  const enqueueOffline = (text: string) => {
    try {
      const q = JSON.parse(localStorage.getItem('jarvis-offline-queue') || '[]') as any[];
      q.push({ sessionId, text, at: Date.now() });
      localStorage.setItem('jarvis-offline-queue', JSON.stringify(q));
      setOfflineCount(q.length);
    } catch { /* le stockage local peut être plein : l'erreur reste affichée */ }
  };

  const flushOffline = async () => {
    if (running) return;
    let q: any[] = [];
    try { q = JSON.parse(localStorage.getItem('jarvis-offline-queue') || '[]'); } catch { q = []; }
    const item = q[0];
    if (!item) return;
    const target = item.sessionId || sessionId;
    if (!target) return;
    try {
      await api.sendMessage(target, String(item.text), model || null);
      q = q.slice(1);
      localStorage.setItem('jarvis-offline-queue', JSON.stringify(q));
      setOfflineCount(q.length);
      if (target === sessionId) {
        setMessages((list) => [...list, { id: `local-${Date.now()}`, role: 'user', content: String(item.text), createdAt: Date.now() }]);
        setRunning(true);
        setError(null);
      }
    } catch { /* il reste en file pour le prochain essai */ }
  };

  const delegate = async () => {
    const goal = draft.trim();
    if (!goal || !sessionId || running || teamRunId) return;
    setDraft('');
    setError(null);
    setMessages((list) => [...list, { id: `local-${Date.now()}`, role: 'user', content: goal, createdAt: Date.now() }]);
    try {
      const r = await api.teamRunStart(goal, delegatePreset, null, sessionId);
      setTeamRunId(String(r.runId));
      setTeamStatus({ id: r.runId, status: 'running', preset: r.preset, goal });
    } catch (e) {
      setError(errorText(e));
    }
  };

  const continueFromPartial = async () => {
    if (!partialText || running || !sessionId) return;
    const tail = partialText.slice(-4000);
    setPartialText('');
    setError(null);
    setRunning(true);
    setStreaming('');
    setReasoningLive('');
    try {
      await api.sendMessage(sessionId, `Continue ta réponse précédente exactement là où elle s’est interrompue, sans la répéter ni la résumer :

${tail}`, model || null);
    } catch (e) {
      setRunning(false);
      setError(errorText(e));
    }
  };

  const cancel = async () => {
    if (!sessionId) return;
    try {
      await api.cancelChat(sessionId);
    } catch (error) {
      setError(errorText(error));
    }
  };

  /**
   * Écrit les quatre clés de réglage que Settings.tsx écrit déjà. Le backend relit ces valeurs à chaque
   * appel (provider_base_url / provider_model), donc le changement prend effet sans redémarrer l'app.
   */
  const applyProvider = async (id: string) => {
    const found = presets.find((item) => item.id === id);
    setShowProvider(false);
    setShowModel(false);
    if (!found) return;
    setPresetId(id);
    setDetected([]);
    setModel('');
    try {
      await api.setSetting('provider.base_url', found.baseUrl ?? '');
      await api.setSetting('provider.model', found.model ?? '');
      await api.setSetting('provider.keyless', found.keyless ? 'on' : 'off');
      await api.setSetting('provider.preset', id);
      setDefaultModel(found.model ?? '');
    } catch (error) {
      setError(errorText(error));
    }
  };

  const pickModel = async (name: string) => {
    setShowModel(false);
    setModel(name);
    if (!name) return;
    try {
      await api.setSetting('provider.model', name);
      setDefaultModel(name);
    } catch (error) {
      setError(errorText(error));
    }
  };

  const detectModels = async () => {
    setDetecting(true);
    try {
      const result = await api.providerModels();
      const list: string[] = Array.isArray(result.models) ? result.models : [];
      setDetected(list);
      if (list.length === 0) setError('La détection n’a renvoyé aucun modèle pour ce fournisseur.');
    } catch (error) {
      setDetected([]);
      setError(errorText(error));
    } finally {
      setDetecting(false);
    }
  };

  const visible = useMemo(
    () =>
      messages.filter((message) => {
        if (message.role === 'tool') return true;
        if (message.role === 'assistant') return Boolean(message.content && String(message.content).trim());
        return message.role === 'user';
      }),
    [messages],
  );

  // Uniquement les fournisseurs qui annoncent au moins un modèle : la liste vient du Rust, pas du TSX.
  const providerChoices = useMemo(
    () => presets.filter((item) => Array.isArray(item.models) && item.models.length > 0),
    [presets],
  );
  const currentPreset = useMemo(
    () => presets.find((item) => item.id === presetId) ?? null,
    [presets, presetId],
  );
  const modelChoices = useMemo(() => {
    const base: string[] = currentPreset?.models?.length ? currentPreset.models : FALLBACK_MODELS;
    return Array.from(new Set<string>([...base, ...detected]));
  }, [currentPreset, detected]);

  return (
    <div className="view cb-page" style={{ paddingBottom: 12, display: 'flex', flexDirection: 'column' }}>
      <div className="cb-pagehead" style={{ marginBottom: 12 }}>
        <div>
          <h1 className="cb-pagetitle">Jarvis Chat</h1>
          <div className="cb-pagesub">Streaming responses, tool calling and owner approval. Every call is logged.</div>
        </div>
        
      </div>

      <div className="chat-layout">
        <div className="panel session-pane">
          <div className="panel-head">
            <div className="panel-title">Conversations</div>
            <span className="hint">{sessions.length}</span>
          </div>
          <div className="session-list">
            {sessions.map((session) => (
              <div key={session.id} className={`session-item ${session.id === sessionId ? 'active' : ''}`} onClick={() => void openSession(session.id)}>
                <div className="grow" style={{ minWidth: 0 }}>
                  <div className="session-title">{session.title}</div>
                  <div className="session-meta">
                    {session.messageCount} messages · {relativeTime(session.updatedAt)}
                  </div>
                </div>
                <button
                  className="icon-btn"
                  aria-label="Delete conversation"
                  onClick={(event) => {
                    event.stopPropagation();
                    void removeSession(session.id);
                  }}
                >
                  <Trash2 size={13} />
                </button>
              </div>
            ))}
          </div>
        </div>

        <div className="panel chat-pane">
          <div className="panel-head">
            <div className="panel-title">{sessions.find((session) => session.id === sessionId)?.title ?? 'Conversation'}</div>
            <span className="hint">{messages.length} messages</span>
            <div className="chat-toolbar">
              <div style={{ position: 'relative' }}>
            <button className="btn" onClick={() => { setShowProvider((open) => !open); setShowModel(false); }} title="Fournisseur utilisé pour le prochain message">
              <Bot size={14} /> <span className="truncate" style={{ maxWidth: 150 }}>{currentPreset?.name ?? 'Fournisseur'}</span> <ChevronDown size={13} />
            </button>
            {showProvider ? (
              <div className="panel" style={{ position: 'absolute', right: 0, top: 36, zIndex: 20, width: 300, maxHeight: 420, overflowY: 'auto', boxShadow: 'var(--shadow)' }}>
                <div className="panel-body flush">
                  {providerChoices.length === 0 ? (
                    <div className="list-row"><span className="grow hint">Liste des fournisseurs indisponible</span></div>
                  ) : null}
                  {providerChoices.map((item) => (
                    <div
                      key={item.id}
                      className="list-row clickable"
                      onClick={() => void applyProvider(item.id)}
                      style={item.id === presetId ? { background: 'var(--surface-2)' } : undefined}
                    >
                      <span className="grow truncate">{item.name}</span>
                      {item.keyless ? <span className="chip">sans clé</span> : null}
                    </div>
                  ))}
                </div>
              </div>
            ) : null}
          </div>
          <div style={{ position: 'relative' }}>
            <button className="btn" onClick={() => { setShowModel((open) => !open); setShowProvider(false); }} title="Modèle utilisé pour le prochain message">
              <span className="truncate mono" style={{ maxWidth: 190, fontSize: 12 }}>{model || defaultModel || 'model'}</span> <ChevronDown size={13} />
            </button>
            {showModel ? (
              <div className="panel" style={{ position: 'absolute', right: 0, top: 36, zIndex: 20, width: 320, maxHeight: 420, overflowY: 'auto', boxShadow: 'var(--shadow)' }}>
                <div className="panel-body flush">
                  <div className="list-row clickable" onClick={() => void pickModel(defaultModel)}>
                    <span className="grow">Défaut du fournisseur ({defaultModel || 'réglages'})</span>
                  </div>
                  {modelChoices.map((name) => (
                    <div key={name} className="list-row clickable" onClick={() => void pickModel(name)}>
                      <span className="grow truncate mono" style={{ fontSize: 12 }}>{name}</span>
                      {name === (model || defaultModel) ? <span className="chip accent">actif</span> : null}
                    </div>
                  ))}
                  <div className="list-row clickable" onClick={() => void detectModels()}>
                    <span className="grow">{detecting ? 'Détection…' : 'Détecter les modèles (/models)'}</span>
                  </div>
                </div>
              </div>
            ) : null}
          </div>
          <div style={{ position: 'relative' }}>
            <button
              className={`btn ${multi ? 'primary' : ''}`}
              onClick={() => setMulti((open) => !open)}
              title="Interroger plusieurs fournisseurs en parallèle — les réponses s'affichent côte à côte"
            >
              Multi{multiPicks.length > 0 ? ` · ${multiPicks.length}` : ''} <ChevronDown size={13} />
            </button>
            {multi ? (
              <div className="panel" style={{ position: 'absolute', right: 0, top: 36, zIndex: 20, width: 320, maxHeight: 420, overflowY: 'auto', boxShadow: 'var(--shadow)' }}>
                <div className="panel-body flush">
                  <div className="list-row">
                    <span className="grow hint">Coche les fournisseurs à interroger en même temps</span>
                  </div>
                  {providerChoices.map((item) => {
                    const picked = multiPicks.includes(item.id);
                    return (
                      <div
                        key={item.id}
                        className="list-row clickable"
                        onClick={() =>
                          setMultiPicks((picks) => (picked ? picks.filter((id) => id !== item.id) : [...picks, item.id]))
                        }
                      >
                        <span className="grow truncate">{item.name}</span>
                        {item.keyless ? <span className="chip">sans clé</span> : null}
                        <span className={`chip ${picked ? 'accent' : ''}`}>{picked ? 'inclus' : 'ajouter'}</span>
                      </div>
                    );
                  })}
                  {multiPicks.length > 0 ? (
                    <div className="list-row clickable" onClick={() => setMultiPicks([])}>
                      <span className="grow">Tout décocher</span>
                    </div>
                  ) : null}
                </div>
              </div>
            ) : null}
          </div>
          <button className="btn primary" onClick={() => void newChat()}>
            <MessageSquarePlus size={14} /> New chat
          </button>
            </div>
          </div>
          <div className="chat-scroll" ref={scrollRef}>
            {Object.keys(columns).length > 0 ? (
              <div
                className="grid-2"
                style={{
                  gridTemplateColumns: `repeat(${Math.min(Object.keys(columns).length, 3)}, minmax(0, 1fr))`,
                  gap: 10,
                  marginBottom: 12,
                }}
              >
                {Object.entries(columns).map(([id, column]) => (
                  <div key={id} className="panel" style={{ minWidth: 0 }}>
                    <div className="panel-head">
                      <div className="panel-title truncate" style={{ fontSize: 12 }}>{column.label}</div>
                      <span className={`chip ${column.error ? 'danger' : column.done ? 'accent' : ''}`}>
                        {column.error ? 'échec' : column.done ? 'fini' : 'en cours'}
                      </span>
                    </div>
                    <div className="panel-body" style={{ whiteSpace: 'pre-wrap', fontSize: 12, maxHeight: 320, overflowY: 'auto' }}>
                      {column.error ?? (column.text || '…')}
                    </div>
                  </div>
                ))}
              </div>
            ) : null}
            {visible.length === 0 && !streaming ? (
              <div className="empty" style={{ margin: 'auto' }}>
                <strong>Ask Jarvis to do something</strong>
                “Compile my Rust project and explain the errors.” · “Organize my priorities for today.” · “Create a note about this idea and link it to my project.”
              </div>
            ) : null}
            {visible.map((message) => {
              if (message.role === 'tool') {
                return <PersistedTool key={message.id} name={message.toolName ?? 'tool'} content={message.content} />;
              }
              return (
                <div key={message.id} className={`msg ${message.role === 'user' ? 'user' : 'assistant'}`}>
                  <div className="msg-role">{message.role === 'user' ? 'You' : 'Jarvis'}</div>
                  {message.content}
                </div>
              );
            })}
            {liveTools.map((tool) => (
              <div className="tool-card" key={tool.callId}>
                <div className="row">
                  <Wrench size={12} />
                  <span className="grow mono">{tool.name}</span>
                  <span className={`risk ${tool.risk}`}>{tool.risk}</span>
                  {tool.running ? <span className="chip">running…</span> : tool.ok === true ? <span className="chip accent">done</span> : tool.ok === false ? <span className="chip danger">failed</span> : null}
                </div>
                <pre>{JSON.stringify(tool.args, null, 2)}</pre>
                {tool.result !== undefined && tool.ok !== null ? <pre>{JSON.stringify(tool.result, null, 2).slice(0, 1800)}</pre> : null}
              </div>
            ))}
            {streaming || reasoningLive ? (
              <div className="msg assistant">
                <div className="msg-role">Jarvis</div>
                {reasoningLive ? (
                  <details style={{ marginBottom: 6 }}>
                    <summary className="hint" style={{ cursor: 'pointer' }}>Raisonnement en cours…</summary>
                    <div className="hint" style={{ whiteSpace: 'pre-wrap', marginTop: 4 }}>{reasoningLive}</div>
                  </details>
                ) : null}
                {streaming ? <span className="typing">{streaming}</span> : null}
              </div>
            ) : null}
            {running && !streaming && liveTools.length === 0 ? (
              <div className="msg assistant">
                <div className="msg-role">Jarvis</div>
                <span className="typing">Thinking</span>
              </div>
            ) : null}
            {error ? <div className="msg error">{error}</div> : null}
            {partialText && !running ? (
              <div style={{ padding: '2px 4px' }}>
                <button className="btn" onClick={() => void continueFromPartial()}>Continuer la réponse interrompue</button>
              </div>
            ) : null}
          </div>
          {teamStatus ? (
            <div className="panel" style={{ margin: '0 12px 8px' }}>
              <div className="panel-head">
                <div className="panel-title">🤝 Équipe {String(teamStatus.preset ?? delegatePreset)} — {String(teamStatus.status ?? '')}{teamStatus.calls != null ? ` · ${teamStatus.calls} appels` : ''}</div>
                {teamStatus.status === 'running' && teamRunId ? (
                  <button className="btn small" onClick={async () => { try { await api.teamCancel(teamRunId); } catch { /* déjà terminé */ } }}>Annuler</button>
                ) : null}
              </div>
              <div className="panel-body" style={{ display: 'grid', gap: 6 }}>
                {teamStatus.status === 'running' ? <span className="hint">L'équipe travaille sur votre message… la réponse arrivera dans la conversation.</span> : null}
                {teamStatus.result?.final ? <div style={{ whiteSpace: 'pre-wrap', fontSize: 13 }}>{String(teamStatus.result.final).slice(0, 3000)}</div> : null}
                {teamStatus.result?.criticDisagrees ? <span className="hint" style={{ color: '#f0b429' }}>⚠️ Désaccord du critique — détail dans PowerLab › Équipe.</span> : null}
              </div>
            </div>
          ) : null}
          {offlineCount > 0 ? (
            <div className="msg error" style={{ margin: '0 12px 8px' }}>
              {offlineCount} message(s) en file hors-ligne
              <button className="btn small" style={{ marginLeft: 8 }} onClick={() => void flushOffline()}>Renvoyer</button>
            </div>
          ) : null}
          <div className="composer">
            <textarea
              ref={draftRef}
              value={draft}
              placeholder="Message Jarvis…  (Enter sends, Shift+Enter for a new line)"
              onChange={(event) => setDraft(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && !event.shiftKey) {
                  event.preventDefault();
                  void send();
                }
              }}
              rows={1}
              aria-label="Message Jarvis"
            />
            <select className="input" style={{ width: 150 }} value={delegatePreset} onChange={(e) => setDelegatePreset(e.target.value)} aria-label="Preset d'équipe">
              <option value="dev-squad">Équipe dev</option>
              <option value="lab">Lab scientifique</option>
              <option value="night-crew">Équipage de nuit</option>
              <option value="audit">Audit croisé</option>
              <option value="solo">Solo</option>
            </select>
            <button className="btn" onClick={() => void delegate()} disabled={!draft.trim() || running || !!teamRunId} title="Confier le message à l'équipe d'agents (PowerLab)">
              <Users size={14} /> Équipe
            </button>
            {running ? (
              <button className="btn danger" onClick={() => void cancel()}>
                <Square size={13} /> Stop
              </button>
            ) : (
              <button className="btn primary" onClick={() => void send()} disabled={!draft.trim()}>
                <Send size={14} /> Send
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

function PersistedTool({ name, content }: { name: string; content: string }) {
  let pretty = content;
  let ok = true;
  try {
    const parsed = JSON.parse(content);
    pretty = JSON.stringify(parsed, null, 2);
    ok = !parsed.error;
  } catch {
    /* plain text result */
  }
  return (
    <details className="tool-card">
      <summary>
        <Wrench size={12} />
        <span className="grow">{name}</span>
        <span className={`risk ${ok ? 'low' : 'high'}`}>{ok ? 'ok' : 'failed'}</span>
      </summary>
      <pre>{pretty.slice(0, 2000)}</pre>
    </details>
  );
}
