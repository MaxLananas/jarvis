import { useEffect, useRef, useState } from 'react';
import Mic from 'lucide-react/dist/esm/icons/mic.js';
import MicOff from 'lucide-react/dist/esm/icons/mic-off.js';
import { api } from '../lib/api';
import type { Navigate, ToastFn } from '../App';

interface Props {
  onNavigate: Navigate;
  onToast: ToastFn;
}

export default function WakeWordListener({ onNavigate, onToast }: Props) {
  const [active, setActive] = useState(false);
  const [lastHeard, setLastHeard] = useState('');
  const recogRef = useRef<any>(null);
  const activeRef = useRef(false);

  const handleCommand = async (rawCmd: string) => {
    const cmd = rawCmd.trim().toLowerCase();
    if (!cmd) return;
    setLastHeard(cmd);
    if (cmd.includes('note')) {
      onNavigate('notes');
      onToast('OK Jarvis', 'Ouverture des Notes');
    } else if (cmd.includes('power lab') || cmd.includes('powerlab')) {
      onNavigate('powerlab');
      onToast('OK Jarvis', 'Ouverture de Power Lab');
    } else if (cmd.includes('paramètre') || cmd.includes('setting') || cmd.includes('réglage')) {
      onNavigate('settings');
      onToast('OK Jarvis', 'Ouverture des Paramètres');
    } else if (cmd.includes('chat')) {
      onNavigate('chat');
      onToast('OK Jarvis', 'Ouverture du Chat');
    } else if (cmd.includes('agent')) {
      onNavigate('agents');
      onToast('OK Jarvis', 'Ouverture des Agents');
    } else if (cmd.includes('accueil') || cmd.includes('home')) {
      onNavigate('home');
      onToast('OK Jarvis', 'Retour à l accueil');
    } else if (cmd.startsWith('ajoute une tâche') || cmd.startsWith('ajoute tâche')) {
      const title = rawCmd.replace(/^ajoute\s+(une\s+)?tâche\s*/i, '').trim();
      if (title) {
        await api.quickAddTask(title).catch(() => undefined);
        onToast('OK Jarvis', 'Tâche ajoutée : ' + title);
      }
    } else if (cmd.includes('tâche') || cmd.includes('workspace')) {
      onNavigate('workspace');
      onToast('OK Jarvis', 'Ouverture de Workspace');
    } else {
      onToast('OK Jarvis', 'Commande détectée : ' + rawCmd);
    }
  };

  const toggle = () => {
    const SpeechRec = (window as any).SpeechRecognition || (window as any).webkitSpeechRecognition;
    if (!SpeechRec) {
      onToast('OK Jarvis', 'Reconnaissance vocale non disponible.', 'error');
      return;
    }
    if (activeRef.current) {
      activeRef.current = false;
      setActive(false);
      try { recogRef.current?.stop(); } catch {}
      return;
    }
    const rec = new SpeechRec();
    rec.lang = 'fr-FR';
    rec.continuous = true;
    rec.interimResults = false;
    rec.onresult = (ev: any) => {
      for (let i = ev.resultIndex; i < ev.results.length; i++) {
        if (!ev.results[i].isFinal) continue;
        const text = (ev.results[i][0]?.transcript ?? '').trim();
        const lower = text.toLowerCase();
        const match = lower.match(/(?:ok|hey|salut)\s+jarvis[,:]?\s*(.*)/i);
        if (match) {
          void handleCommand(match[1] || text);
        }
      }
    };
    rec.onend = () => {
      if (activeRef.current) {
        try { rec.start(); } catch {}
      }
    };
    rec.onerror = () => {
      activeRef.current = false;
      setActive(false);
    };
    recogRef.current = rec;
    activeRef.current = true;
    setActive(true);
    rec.start();
    onToast('OK Jarvis actif', 'Dis « OK Jarvis ouvre les notes » ou « OK Jarvis ajoute une tâche ... »');
  };

  useEffect(() => () => { activeRef.current = false; try { recogRef.current?.stop(); } catch {} }, []);

  return (
    <button
      onClick={toggle}
      className={active ? 'btn primary' : 'btn'}
      title={lastHeard ? 'Dernière commande : ' + lastHeard : 'Activer l écoute OK Jarvis'}
      style={{
        position: 'fixed',
        right: 18,
        bottom: 18,
        zIndex: 40,
        borderRadius: 999,
        padding: '8px 14px',
        boxShadow: '0 8px 24px rgba(0,0,0,0.35)',
      }}
    >
      {active ? <Mic size={14} /> : <MicOff size={14} />}
      <span>{active ? 'OK Jarvis: ON' : 'OK Jarvis'}</span>
    </button>
  );
}
