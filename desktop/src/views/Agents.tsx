import { useCallback, useEffect, useState } from 'react';
import Bot from 'lucide-react/dist/esm/icons/bot.js';
import Check from 'lucide-react/dist/esm/icons/check.js';
import Cloud from 'lucide-react/dist/esm/icons/cloud.js';
import Copy from 'lucide-react/dist/esm/icons/copy.js';
import Play from 'lucide-react/dist/esm/icons/play.js';
import RefreshCw from 'lucide-react/dist/esm/icons/refresh-cw.js';
import ShieldAlert from 'lucide-react/dist/esm/icons/shield-alert.js';
import Square from 'lucide-react/dist/esm/icons/square.js';
import Wrench from 'lucide-react/dist/esm/icons/wrench.js';
import X from 'lucide-react/dist/esm/icons/x.js';
import { api, errorText, onJarvisEvent } from '../lib/api';
import { relativeTime } from '../lib/format';
import type { Navigate, ToastFn } from '../App';

interface Props {
  onApproval: (id: string, allow: boolean) => void;
  onNavigate: Navigate;
  onToast: ToastFn;
}

export default function Agents({ onApproval, onNavigate, onToast }: Props) {
  const [status, setStatus] = useState<any>(null);
  const [gateway, setGateway] = useState<any>(null);
  const [gatewayBusy, setGatewayBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState('all');

  const refresh = useCallback(async () => {
    try {
      const [agent, gw] = await Promise.all([api.agentStatus(), api.gatewayStatus()]);
      setStatus(agent);
      setGateway(gw);
      setError(null);
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), 3000);
    let unlisten: (() => void) | undefined;
    onJarvisEvent((event) => {
      if (event.type.startsWith('chat.') || event.type.startsWith('approval.') || event.type.startsWith('automation.') || event.type.startsWith('gateway.')) void refresh();
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      window.clearInterval(timer);
      unlisten?.();
    };
  }, [refresh]);

  const startGateway = async () => {
    setGatewayBusy(true);
    try {
      const next = await api.gatewayStart();
      setGateway(next);
      onToast('Tunnel Cloudflare démarré', 'Attends l’adresse trycloudflare.com puis copie le texte pour arena.ai.');
    } catch (err) {
      onToast('Tunnel impossible à démarrer', errorText(err), 'error');
    } finally {
      setGatewayBusy(false);
    }
  };

  const stopGateway = async () => {
    setGatewayBusy(true);
    try {
      setGateway(await api.gatewayStop());
      onToast('Tunnel arrêté', 'Les clés appairées ont été oubliées.');
    } catch (err) {
      onToast('Arrêt impossible', errorText(err), 'error');
    } finally {
      setGatewayBusy(false);
    }
  };

  const revokeGateway = async () => {
    setGatewayBusy(true);
    try {
      setGateway(await api.gatewayRevoke());
      onToast('Agents révoqués', 'Un nouveau code d’appariement a été généré.');
    } catch (err) {
      onToast('Révocation impossible', errorText(err), 'error');
    } finally {
      setGatewayBusy(false);
    }
  };

  const copyGatewayBlock = async () => {
    const text = gateway?.instructions ?? '';
    if (!gateway?.url) {
      onToast('Tunnel pas encore prêt', 'Attends que l’adresse trycloudflare.com apparaisse avant de copier.', 'error');
      return;
    }
    try {
      const copied = await api.copyClipboard(text);
      if (copied) onToast('Texte copié', 'Colle-le tel quel dans l’agent IA sur arena.ai.');
      else onToast('Copie refusée par le presse-papiers', undefined, 'error');
    } catch (err) {
      onToast('Copie impossible', errorText(err), 'error');
    }
  };

  const tools: any[] = (status?.tools ?? []).filter((tool: any) => filter === 'all' || tool.risk === filter);
  const provider = status?.provider ?? {};

  return (
    <div className="view cb-page">
      <div className="cb-pagehead">
        <div>
          <h1 className="cb-pagetitle">Agent Center</h1>
          <div className="cb-pagesub">Providers, active runs, tool permissions and approval requests.</div>
        </div>
        <div className="cb-pageactions">
          <button className="btn" onClick={() => void refresh()}>
            <RefreshCw size={14} /> Refresh
          </button>
        </div>
      </div>
      {gateway?.running ? (
        <div className="msg error" style={{ marginBottom: 14, display: 'flex', alignItems: 'center', gap: 10 }}>
          <ShieldAlert size={16} />
          <span className="grow">
            Tunnel ouvert : les agents admis ont les droits complets de ce compte (fichiers, exécution de programmes,
            bureau et saisie) sans demander d'approbation. Le bouton STOP coupe le tunnel, révoque le bail et arrête la
            commande en cours.
          </span>
          <button className="btn danger" onClick={() => void stopGateway()} disabled={gatewayBusy}>
            <Square size={13} /> STOP
          </button>
        </div>
      ) : null}
      {error ? <div className="msg error" style={{ marginBottom: 14 }}>{error}</div> : null}

      <div className="cb-cols"><div className="cb-colmain">
        <div className="panel">
          <div className="panel-head">
            <div className="panel-title">
              <ShieldAlert size={15} /> Approvals & running work
            </div>
            <span className={`chip ${(status?.pendingApprovals?.length ?? 0) > 0 ? 'warn' : ''}`}>{status?.pendingApprovals?.length ?? 0} pending</span>
          </div>
          <div className="panel-body flush">
            {(status?.pendingApprovals ?? []).map((approval: any) => (
              <div className="list-row" key={approval.id}>
                <span className="risk high">{approval.tool}</span>
                <div className="grow" style={{ minWidth: 0 }}>
                  <div className="truncate">{approval.explain || 'No explanation'}</div>
                  <div className="hint">waiting {relativeTime(approval.createdAt).replace(' ago', '')}</div>
                </div>
                <button className="btn small" onClick={() => onApproval(approval.id, false)}>
                  <X size={12} /> Deny
                </button>
                <button className="btn small primary" onClick={() => onApproval(approval.id, true)}>
                  <Check size={12} /> Allow
                </button>
              </div>
            ))}
            {(status?.running ?? []).map((key: string) => (
              <div className="list-row" key={key}>
                <span className="dot ok" />
                <span className="grow truncate mono" style={{ fontSize: 12 }}>{key}</span>
                <span className="chip accent">running</span>
              </div>
            ))}
            {(status?.pendingApprovals ?? []).length === 0 && (status?.running ?? []).length === 0 ? (
              <div className="empty">
                <strong>Nothing is running</strong>
                Start a conversation or a workflow; high-risk tools will appear here for approval.
              </div>
            ) : null}
          </div>
        </div>
<div className="panel" style={{ marginBottom: 16 }}>
        <div className="panel-head">
          <div className="panel-title">
            <Cloud size={15} /> Tunnel Cloudflare & agents IA externes (arena.ai)
          </div>
          <span className={`chip ${gateway?.url ? 'accent' : gateway?.running ? 'warn' : ''}`}>
            {gateway?.url ? 'tunnel actif' : gateway?.running ? gateway.state : 'arrêté'}
          </span>
        </div>
        <div className="panel-body col" style={{ gap: 12 }}>
          <div className="hint">
            Ouvre le dossier de travail à un agent IA externe via un tunnel Cloudflare supervisé. Chaque requête est signée Ed25519 et vérifiée par Rust (jail, politique, chaîne d’audit) : lecture, création, modification et suppression de fichiers uniquement, aucune commande shell.
          </div>
          {gateway?.error ? <div className="msg error">{gateway.error}</div> : null}
          <div className="row" style={{ flexWrap: 'wrap', gap: 8 }}>
            {gateway?.running ? (
              <button className="btn" onClick={() => void stopGateway()} disabled={gatewayBusy}>
                <Square size={13} /> Arrêter le tunnel
              </button>
            ) : (
              <button className="btn primary" onClick={() => void startGateway()} disabled={gatewayBusy}>
                <Play size={13} /> Démarrer le tunnel
              </button>
            )}
            <button className="btn" onClick={() => void refresh()}>
              <RefreshCw size={13} /> Rafraîchir
            </button>
            <button className="btn" onClick={() => void revokeGateway()} disabled={gatewayBusy || !gateway?.running}>
              <X size={13} /> Révoquer les agents
            </button>
            <button className="btn primary" onClick={() => void copyGatewayBlock()} disabled={!gateway?.url}>
              <Copy size={13} /> Copier le texte pour arena.ai
            </button>
          </div>
          {gateway?.running ? (
            <div className="grid-2">
              <div className="panel" style={{ background: 'transparent' }}>
                <div className="panel-body col" style={{ gap: 6 }}>
                  <div className="row">
                    <span className="muted" style={{ width: 130 }}>URL du tunnel</span>
                    <span className="mono grow truncate">{gateway.url ?? 'en attente de Cloudflare…'}</span>
                  </div>
                  <div className="row">
                    <span className="muted" style={{ width: 130 }}>Code d’appariement</span>
                    <span className="pair-code">{gateway.code}</span>
                  </div>
                  <div className="row">
                    <span className="muted" style={{ width: 130 }}>Dossier partagé</span>
                    <span className="mono grow truncate" style={{ fontSize: 12 }}>{gateway.workspace}</span>
                  </div>
                </div>
              </div>
              <div className="panel" style={{ background: 'transparent' }}>
                <div className="panel-body col" style={{ gap: 6 }}>
                  <div className="row">
                    <span className="muted" style={{ width: 130 }}>Écoute locale</span>
                    <span className="mono grow truncate" style={{ fontSize: 12 }}>{gateway.local}</span>
                  </div>
                  <div className="row">
                    <span className="muted" style={{ width: 130 }}>Helper</span>
                    <span className="mono grow truncate" style={{ fontSize: 12 }}>{gateway.helper}</span>
                  </div>
                  <div className="row">
                    <span className="muted" style={{ width: 130 }}>Audit</span>
                    <span className="mono grow truncate" style={{ fontSize: 12 }}>{gateway.auditPath}</span>
                  </div>
                </div>
              </div>
            </div>
          ) : (
            <div className="hint">Démarre le tunnel pour obtenir l’URL et le code, puis copie le texte complet dans la conversation arena.ai.</div>
          )}
          {(gateway?.agents ?? []).length > 0 ? (
            <div className="col" style={{ gap: 6 }}>
              <span className="label">Agents appairés</span>
              {(gateway.agents ?? []).map((agent: any) => (
                <div className="row" key={agent.public}>
                  <span className="dot ok" />
                  <span className="grow truncate">{agent.name}</span>
                  <span className="mono truncate" style={{ fontSize: 11, maxWidth: 220 }}>{agent.public}</span>
                </div>
              ))}
            </div>
          ) : null}
          {gateway?.manual ? (
            <div className="msg">
              Un agent sans le code du pavé demande à entrer : <strong className="mono">{gateway.manual.code}</strong> ({gateway.manual.name}). Il n’est admis que s’il présente ce code via /px1/pair/prove.
            </div>
          ) : null}
          {gateway?.instructions ? (
            <>
              <div className="row">
                <span className="label grow">Pavé prêt à copier (code + URL + protocole signé complet)</span>
                <button className="btn small primary" onClick={() => void copyGatewayBlock()} disabled={!gateway?.url}>
                  <Copy size={12} /> Copier
                </button>
              </div>
              <textarea
                className="input mono"
                readOnly
                value={gateway.instructions}
                onFocus={(event) => event.currentTarget.select()}
                aria-label="Texte d’appariement pour agent IA externe"
                style={{ width: '100%', minHeight: 320, fontSize: 12, lineHeight: 1.45, whiteSpace: 'pre', resize: 'vertical' }}
              />
              {gateway?.url ? null : <div className="hint">L’URL du tunnel s’affichera dans ce texte dès que Cloudflare l’aura attribuée.</div>}
            </>
          ) : null}
          {(gateway?.acts ?? []).length > 0 ? (
            <div className="col" style={{ gap: 4 }}>
              <span className="label">Dernières actions de l’agent externe</span>
              {(gateway.acts ?? []).slice(-6).reverse().map((act: any, index: number) => (
                <div className="row" key={`${act.at}-${index}`}>
                  <span className="chip">{act.kind}</span>
                  <span className="hint grow truncate">{act.detail}</span>
                </div>
              ))}
            </div>
          ) : null}
        </div>
      </div>

      <div className="panel" style={{ marginBottom: 16 }}>
        <div className="panel-head">
          <div className="panel-title">
            <Wrench size={15} /> Tool registry <span className="hint" style={{ fontWeight: 400 }}>{tools.length} tools</span>
          </div>
          <div className="row">
            {['all', 'low', 'medium', 'high'].map((risk) => (
              <button key={risk} className={`btn small ${filter === risk ? 'primary' : ''}`} onClick={() => setFilter(risk)}>
                {risk}
              </button>
            ))}
          </div>
        </div>
        <div className="panel-body flush">
          {tools.map((tool) => (
            <div className="list-row" key={tool.name}>
              <span className="mono" style={{ width: 150, fontSize: 12 }}>{tool.name}</span>
              <span className="risk" style={{ width: 62, textAlign: 'center' }}>
                {tool.risk === 'high' ? 'approval' : tool.risk === 'medium' ? 'write' : 'read'}
              </span>
              <span className="grow truncate soft">{tool.description}</span>
              <span className={`risk ${tool.risk}`}>{tool.risk}</span>
            </div>
          ))}
        </div>
      </div>

      <div className="panel">
        <div className="panel-head">
          <div className="panel-title">Recent tool executions</div>
          <button className="btn ghost small" onClick={() => onNavigate('home')}>
            Full activity
          </button>
        </div>
        <div className="panel-body flush">
          {(status?.recentCalls ?? []).length === 0 ? (
            <div className="empty">No tool calls yet.</div>
          ) : (
            (status?.recentCalls ?? []).map((item: any) => (
              <div className="list-row" key={item.id}>
                <span className={`dot ${item.status === 'ok' ? 'ok' : 'bad'}`} />
                <div className="grow" style={{ minWidth: 0 }}>
                  <div className="truncate">{item.title}</div>
                  <div className="hint truncate">
                    {item.detail} · {item.actor} · {relativeTime(item.createdAt)}
                  </div>
                </div>
                <span className={`risk ${item.risk}`}>{item.risk}</span>
              </div>
            ))
          )}
        </div>
      </div>
      </div><aside className="cb-colside"><div className="panel">
          <div className="panel-head">
            <div className="panel-title">
              <Bot size={15} /> Provider
            </div>
            <span className={`chip ${provider.keySet ? 'accent' : 'warn'}`}>{provider.keySet ? 'connected' : 'no key'}</span>
          </div>
          <div className="panel-body col" style={{ gap: 8 }}>
            <div className="row">
              <span className="muted" style={{ width: 74 }}>Model</span>
              <span className="mono grow truncate">{provider.model}</span>
            </div>
            <div className="row">
              <span className="muted" style={{ width: 74 }}>Endpoint</span>
              <span className="mono grow truncate" style={{ fontSize: 12 }}>{provider.baseUrl}</span>
            </div>
            <div className="row">
              <span className="muted" style={{ width: 74 }}>Agent</span>
              <span className="grow">Orchestrator · tool calling · streaming</span>
            </div>
            <div className="hint">
              The model proposes tool calls. Rust checks the risk table, asks you for high-risk actions and logs every call.
            </div>
            <div className="row">
              <button className="btn small" onClick={() => onNavigate('settings')}>
                Configure provider
              </button>
              <button className="btn small" onClick={() => onNavigate('chat')}>
                Open chat
              </button>
            </div>
          </div>
        </div></aside></div>
    </div>
  );
}
