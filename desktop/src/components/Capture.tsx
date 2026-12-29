import { useEffect, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { listen } from '@tauri-apps/api/event';
import Check from 'lucide-react/dist/esm/icons/check.js';
import StickyNote from 'lucide-react/dist/esm/icons/sticky-note.js';
import { api, errorText } from '../lib/api';

/** Quick capture overlay, opened from any application with Ctrl+Space. */
export default function Capture() {
  const [text, setText] = useState('');
  const [status, setStatus] = useState<{ ok: boolean; message: string } | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const win = getCurrentWindow();

  useEffect(() => {
    document.documentElement.dataset.theme = 'dark';
    document.documentElement.dataset.motion = 'on';
    inputRef.current?.focus();
    const unlistenPromise = listen('capture.focus', () => {
      setStatus(null);
      setText('');
      window.setTimeout(() => inputRef.current?.focus(), 30);
    });
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        void win.hide();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      unlistenPromise.then((unlisten) => unlisten());
    };
  }, [win]);

  const submit = async () => {
    const value = text.trim();
    if (!value) {
      void win.hide();
      return;
    }
    try {
      const result = await api.quickCapture(value);
      setStatus({ ok: true, message: `${result.kind === 'task' ? 'Task added' : 'Note saved'}: ${result.title}` });
      setText('');
      window.setTimeout(() => void win.hide(), 450);
    } catch (error) {
      setStatus({ ok: false, message: errorText(error) });
    }
  };

  return (
    <div className="capture" data-tauri-drag-region>
      <div className="capture-row" data-tauri-drag-region>
        {status?.ok ? (
          <Check size={20} style={{ color: 'var(--accent)' }} />
        ) : (
          <StickyNote size={20} style={{ color: 'var(--accent)' }} />
        )}
        <input
          ref={inputRef}
          value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') {
              event.preventDefault();
              void submit();
            }
          }}
          placeholder="Capture a note, or start with “todo ” to add a task…"
          aria-label="Quick capture"
          autoFocus
        />
        <kbd>Enter</kbd>
      </div>
      <div className="capture-hint" style={status && !status.ok ? { color: 'var(--danger)' } : undefined}>
        {status ? status.message : 'Anything else becomes a Markdown note. Dates, #tags, !high and 30m work in tasks. Esc closes.'}
      </div>
    </div>
  );
}
