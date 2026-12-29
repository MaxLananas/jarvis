import { useCallback, useEffect, useState } from 'react';
import { History, RefreshCw, Search } from 'lucide-react';
import { api, errorText } from '../lib/api';
import { formatDateTime, relativeTime } from '../lib/format';

const KINDS = ['all', 'tool', 'task', 'note', 'fs', 'telegram', 'automation', 'approval', 'workflow', 'secret', 'backup', 'project', 'memory', 'screen', 'app'];

export default function Activity() {
  const [items, setItems] = useState<any[]>([]);
  const [query, setQuery] = useState('');
  const [kind, setKind] = useState('all');
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setItems(await api.listActivity(query || undefined, 300, kind));
      setError(null);
    } catch (err) {
      setError(errorText(err));
    }
  }, [kind, query]);

  useEffect(() => {
    const timer = window.setTimeout(() => void refresh(), 120);
    return () => window.clearTimeout(timer);
  }, [refresh]);

  return (
    <div className="view">
      <div className="view-header">
        <div>
          <h1 className="view-title">Activity</h1>
          <div className="view-sub">Every action Jarvis or an external agent performed, including refusals. This log is written by Rust, not by the model.</div>
        </div>
        <div className="view-actions">
          <button className="btn" onClick={() => void refresh()}>
            <RefreshCw size={14} /> Refresh
          </button>
        </div>
      </div>

      <div className="panel" style={{ marginBottom: 14 }}>
        <div className="panel-body row wrap">
          <div className="row grow" style={{ minWidth: 220, gap: 6 }}>
            <Search size={14} style={{ color: 'var(--muted)' }} />
            <input className="input" placeholder="Search title, detail or actor…" value={query} onChange={(event) => setQuery(event.target.value)} aria-label="Search activity" />
          </div>
          <select className="select" style={{ width: 170 }} value={kind} onChange={(event) => setKind(event.target.value)} aria-label="Filter by kind">
            {KINDS.map((item) => (
              <option key={item} value={item}>
                {item === 'all' ? 'All kinds' : item}
              </option>
            ))}
          </select>
          <span className="hint">{items.length} entries</span>
        </div>
      </div>

      {error ? <div className="msg error" style={{ marginBottom: 14 }}>{error}</div> : null}

      <div className="panel">
        <div className="panel-body flush">
          {items.length === 0 ? (
            <div className="empty">
              <strong>No matching activity</strong>
              Actions appear here as soon as Jarvis, Telegram or a workflow touches something.
            </div>
          ) : (
            items.map((item) => (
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
                    <div className="hint" style={{ marginTop: 3, wordBreak: 'break-word', userSelect: 'text' }}>
                      {item.detail}
                    </div>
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
    </div>
  );
}
