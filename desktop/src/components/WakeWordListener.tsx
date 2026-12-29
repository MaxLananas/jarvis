import { useEffect, useRef, useState } from 'react';
import Mic from 'lucide-react/dist/esm/icons/mic.js';
import MicOff from 'lucide-react/dist/esm/icons/mic-off.js';
import { api } from '../lib/api';
import type { Navigate, ToastFn } from '../App';
import DictationDune from './DictationDune';

interface Props {
  onNavigate: Navigate;
  onToast: ToastFn;
}

/* Quick routes: pure navigation + fast capture stay local and instant.
   Everything else goes to the Chat agent (tools: web_search, process_run,
   files...) seeded with the spoken command, so Jarvis really executes it. */
const QUICK_NAV: [RegExp, string][] = [
  [/(notes?|bloc[- ]?notes)/i, 'notes'],
  [/(power ?lab)/i, 'powerlab'],
  [/(paramètres?|settings|réglages?)/i, 'settings'],
  [/(chat|discuter|parler)/i, 'chat'],
  [/(agents?)/i, 'agents'],
  [/(workspace|espace de travail)/i, 'workspace'],
  [/(computer|ordinateur|pc)/i, 'computer'],
  [/(dépôt|depot|git)/i, 'depot'],
  [/(actions?|automations?|automatisation)/i, 'automations'],
  [/(cerveau|mémoire|memoire)/i, 'cerveau'],
  [/(accueil|home|dashboard|command center)/i, 'home'],
];

export default function WakeWordListener({ onNavigate, onToast }: Props) {
  const [wakeOn, setWakeOn] = useState(false);
  const [captureOpen, setCaptureOpen] = useState(false);
  const [lastHeard, setLastHeard] = useState('');
  const recogRef = useRef<any>(null);
  const wakeRef = useRef(false);
  const captureRef = useRef(false);

  const execute = async (rawText: string) => {
    const text = rawText.trim().replace(/^(ok|hey|salut)\s+jarvis[,:]?\s*/i, '').trim();
    if (!text) return;
    setLastHeard(text);
    const lower = text.toLowerCase();

    // Fast local capture: "ajoute une tâche ..."
    const taskMatch = text.match(/^ajoute\s+(une\s+)?tâche\s*:?\s*(.+)$/i) || text.match(/^nouvelle\s+tâche\s*:?\s*(.+)$/i);
    if (taskMatch) {
      try {
        const created = await api.quickAddTask(taskMatch[2].trim());
        onToast('OK Jarvis', 'Tâche ajoutée : ' + created.title);
      } catch {
        onToast('OK Jarvis', 'Impossible d’ajouter la tâche.', 'error');
      }
      return;
    }

    // Fast local navigation for short orders ("ouvre les notes").
    const isNavOrder = /\b(ouvre|ouvr[ei]s|va|vais|affiche|montre|amène|emmène|go to|open)\b/i.test(lower);
    if (isNavOrder) {
      for (const [re, view] of QUICK_NAV) {
        if (re.test(lower)) {
          onNavigate(view as any);
          onToast('OK Jarvis', 'J’ouvre : ' + text);
          return;
        }
      }
    }

    // Everything else: hand the spoken order to the agent (Chat + tools).
    onNavigate('chat', {
      chatSeed:
        `Commande vocale de l’utilisateur : « ${text} ».\n` +
        `Exécute-la pour de vrai avec tes outils : web_search pour chercher sur le web (actualités, infos), ` +
        `process_run pour lancer un programme — si l’utilisateur demande LibreWolf ou le navigateur, lance librewolf avec l’URL de recherche adaptée. ` +
        `Quand tu as les résultats, réponds en français par un résumé clair et direct, sans blabla.`,
    });
    onToast('OK Jarvis', 'Je m’en occupe : ' + text);
  };

  const stopWake = () => {
    wakeRef.current = false;
    setWakeOn(false);
    try { recogRef.current?.stop(); } catch { /* already stopped */ }
  };

  const startWake = () => {
    const SpeechRec = (window as any).SpeechRecognition || (window as any).webkitSpeechRecognition;
    if (!SpeechRec) {
      onToast('OK Jarvis', 'Reconnaissance vocale absente : dictée manuelle à la place.', 'error');
      setCaptureOpen(true);
      captureRef.current = true;
      return;
    }
    const rec = new SpeechRec();
    rec.lang = 'fr-FR';
    rec.continuous = true;
    rec.interimResults = false;
    rec.onresult = (ev: any) => {
      for (let i = ev.resultIndex; i < ev.results.length; i++) {
        if (!ev.results[i].isFinal) continue;
        const said = (ev.results[i][0]?.transcript ?? '').trim();
        const match = said.match(/(?:ok|hey|salut)\s+jarvis[,:]?\s*(.*)/i);
        if (!match) continue;
        const rest = (match[1] || '').trim();
        if (rest.length >= 12 && !/^(ouvre|va|affiche|ajoute)/i.test(rest)) {
          // Long order: stop wake, let Dictation Dune capture the full sentence.
          stopWake();
          setCaptureOpen(true);
          captureRef.current = true;
        } else if (rest) {
          void execute(rest);
        } else {
          // Bare wake word: open the Dune capture.
          stopWake();
          setCaptureOpen(true);
          captureRef.current = true;
        }
      }
    };
    rec.onend = () => {
      if (wakeRef.current) {
        try { rec.start(); } catch { /* restart race */ }
      }
    };
    rec.onerror = () => stopWake();
    recogRef.current = rec;
    wakeRef.current = true;
    setWakeOn(true);
    try { rec.start(); } catch { /* already started */ }
    onToast('OK Jarvis actif', 'Dis « OK Jarvis ouvre les notes », « OK Jarvis ajoute une tâche … » ou n’importe quelle demande.');
  };

  const toggleWake = () => {
    if (wakeRef.current) stopWake();
    else startWake();
  };

  const closeCapture = (restartWake: boolean) => {
    setCaptureOpen(false);
    captureRef.current = false;
    if (restartWake) startWake();
  };

  useEffect(() => () => {
    wakeRef.current = false;
    try { recogRef.current?.stop(); } catch { /* unmounted */ }
  }, []);

  return (
    <>
      {captureOpen ? (
        <div
          style={{
            position: 'fixed', right: 18, bottom: 64, zIndex: 60, width: 472, maxWidth: 'calc(100vw - 36px)',
            borderRadius: 24, background: '#0b0b0b', boxShadow: '0 30px 70px rgba(0,0,0,0.65), inset 0 0 0 1px rgba(255,255,255,0.085)',
            padding: 10,
          }}
          role="dialog" aria-label="Commande vocale Jarvis"
        >
          <DictationDune
            microphone
            lang="fr-FR"
            defaultListening
            clearOnStart
            placeholder="Dis ta commande à Jarvis…"
            listeningLabel="Je t’écoute…"
            processingLabel="Jarvis s’en occupe"
            color="#ededeb"
            muted="#8e8e8a"
            surface="#161616"
            border="rgba(255,255,255,0.085)"
            buttonColor="#262626"
            font="'Urbanist','Segoe UI Variable Display','Segoe UI',system-ui,sans-serif"
            ariaLabel="Commande vocale"
            style={{ minHeight: 0, height: 190 }}
            onStop={(text) => {
              const t = text.trim();
              closeCapture(false);
              if (t) void execute(t);
              else if (wakeRef.current) startWake();
            }}
            onError={(e) => onToast('Micro', e.message, 'error')}
          />
          <button
            className="btn"
            style={{ marginTop: 8, width: '100%' }}
            onClick={() => closeCapture(wakeRef.current)}
          >
            Annuler
          </button>
        </div>
      ) : null}
      <button
        onClick={toggleWake}
        className={wakeOn || captureOpen ? 'btn primary' : 'btn'}
        title={lastHeard ? 'Dernière commande : ' + lastHeard : 'Activer l’écoute « OK Jarvis »'}
        style={{
          position: 'fixed', right: 18, bottom: 18, zIndex: 40, borderRadius: 999,
          padding: '8px 14px', boxShadow: '0 8px 24px rgba(0,0,0,0.35)', display: 'inline-flex',
          alignItems: 'center', gap: 7,
        }}
      >
        {wakeOn || captureOpen ? <Mic size={14} /> : <MicOff size={14} />}
        <span>{captureOpen ? 'Jarvis t’écoute…' : wakeOn ? 'OK Jarvis : ON' : 'OK Jarvis'}</span>
      </button>
    </>
  );
}
