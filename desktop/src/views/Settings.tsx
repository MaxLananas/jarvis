import { useCallback, useEffect, useState } from 'react';
import Bell from 'lucide-react/dist/esm/icons/bell.js';
import Bot from 'lucide-react/dist/esm/icons/bot.js';
import Cloud from 'lucide-react/dist/esm/icons/cloud.js';
import Database from 'lucide-react/dist/esm/icons/database.js';
import KeyRound from 'lucide-react/dist/esm/icons/key-round.js';
import Monitor from 'lucide-react/dist/esm/icons/monitor.js';
import Palette from 'lucide-react/dist/esm/icons/palette.js';
import RefreshCw from 'lucide-react/dist/esm/icons/refresh-cw.js';
import Save from 'lucide-react/dist/esm/icons/save.js';
import Send from 'lucide-react/dist/esm/icons/send.js';
import ShieldCheck from 'lucide-react/dist/esm/icons/shield-check.js';
import Timer from 'lucide-react/dist/esm/icons/timer.js';
import { api, errorText } from '../lib/api';
import type { ToastFn } from '../App';

interface Props {
  onThemeChange: (theme: string) => void;
  onReducedChange: (reduced: boolean) => void;
  onToast: ToastFn;
}

export default function Settings({ onThemeChange, onReducedChange, onToast }: Props) {
  const [settings, setSettings] = useState<any>(null);
  const [section, setSection] = useState<'appearance' | 'model' | 'connect' | 'data'>('appearance');
  const [baseUrl, setBaseUrl] = useState('');
  const [model, setModel] = useState('');
  const [apiKey, setApiKey] = useState('');
  const [botToken, setBotToken] = useState('');
  const [cloudflareToken, setCloudflareToken] = useState('');
  const [hotkey, setHotkey] = useState('');
  const [workspace, setWorkspace] = useState('');
  const [backupPath, setBackupPath] = useState('');
  const [pairCode, setPairCode] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [presets, setPresets] = useState<any[]>([]);
  const [presetId, setPresetId] = useState('groq');
  const [keyless, setKeyless] = useState(false);
  const [detected, setDetected] = useState<string[]>([]);
  const [imageProvider, setImageProvider] = useState('pollinations');
  const [providerBusy, setProviderBusy] = useState(false);
  const [testResult, setTestResult] = useState<string>('');
  const [testError, setTestError] = useState<string>('');

  const refresh = useCallback(async () => {
    try {
      const current = await api.getSettings();
      setSettings(current);
      setBaseUrl(current.provider?.baseUrl ?? '');
      setModel(current.provider?.model ?? '');
      setHotkey(current.hotkey ?? '');
      setWorkspace(current.workspace ?? '');
      setPairCode(current.telegram?.pairCode || null);
      setPresetId(current.provider?.preset || (current.provider?.baseUrl ? 'custom' : 'groq'));
      setKeyless(Boolean(current.provider?.keyless));
      setImageProvider(current.provider?.imageProvider || 'pollinations');
    } catch (error) {
      onToast('Could not load settings', errorText(error), 'error');
    }
  }, [onToast]);

  useEffect(() => {
    void refresh();
    api.providerPresets().then(setPresets).catch(() => undefined);
    const timer = window.setInterval(() => void refresh(), 8000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const saveSetting = async (key: string, value: string, done?: () => void) => {
    try {
      await api.setSetting(key, value);
      done?.();
      await refresh();
      onToast('Saved');
    } catch (error) {
      onToast('Could not save', errorText(error), 'error');
    }
  };

  const saveSecret = async (name: string, value: string, clear: () => void) => {
    if (!value.trim()) {
      onToast('Type a value first', undefined, 'error');
      return;
    }
    setBusy(true);
    try {
      await api.setSecret(name, value.trim());
      clear();
      await refresh();
      onToast('Secret stored', 'Encrypted with Windows DPAPI for your user account.');
    } catch (error) {
      onToast('Could not store the secret', errorText(error), 'error');
    } finally {
      setBusy(false);
    }
  };

  const applyTheme = async (theme: string) => {
    try {
      await api.setSetting('ui.theme', theme);
      onThemeChange(theme);
      await refresh();
    } catch (error) {
      onToast('Could not change the theme', errorText(error), 'error');
    }
  };

  const toggleMotion = async () => {
    const next = !settings?.reduceMotion;
    try {
      await api.setSetting('ui.reduce_motion', next ? 'on' : 'off');
      onReducedChange(next);
      await refresh();
    } catch (error) {
      onToast('Could not change motion', errorText(error), 'error');
    }
  };

  const toggleNotifications = async () => {
    const next = !settings?.notifications;
    await saveSetting('ui.notifications', next ? 'on' : 'off');
  };

  const applyHotkey = async () => {
    try {
      await api.setSetting('ui.hotkey', hotkey.trim());
      await api.applyHotkey(hotkey.trim());
      await refresh();
      onToast('Launcher shortcut updated', hotkey.trim());
    } catch (error) {
      onToast('Could not register that shortcut', errorText(error), 'error');
    }
  };

  const saveProvider = async () => {
    try {
      await api.setSetting('provider.base_url', baseUrl.trim());
      await api.setSetting('provider.model', model.trim());
      await api.setSetting('provider.preset', presetId || 'custom');
      await api.setSetting('provider.keyless', keyless ? 'on' : 'off');
      if (apiKey.trim()) {
        await api.setSecret('provider_api_key', apiKey.trim());
        setApiKey('');
      }
      await refresh();
      onToast('Provider saved', 'Groq keys, free presets and compatible providers work without a restart.');
    } catch (error) {
      onToast('Could not save the provider', errorText(error), 'error');
    }
  };

  const applyPreset = async (id: string) => {
    setPresetId(id);
    const found = presets.find((item) => item.id === id);
    if (!found) return;
    setBaseUrl(found.baseUrl ?? '');
    setModel(found.model ?? '');
    setKeyless(Boolean(found.keyless));
    setDetected([]);
    setProviderBusy(true);
    try {
      await api.setSetting('provider.base_url', found.baseUrl ?? '');
      await api.setSetting('provider.model', found.model ?? '');
      await api.setSetting('provider.keyless', found.keyless ? 'on' : 'off');
      await api.setSetting('provider.preset', id);
      await refresh();
      onToast('Fournisseur sélectionné', found.name);
    } catch (error) {
      onToast('Impossible de sélectionner ce fournisseur', errorText(error), 'error');
    } finally {
      setProviderBusy(false);
    }
  };

  const detectModels = async () => {
    setProviderBusy(true);
    try {
      const result = await api.providerModels();
      const list: string[] = Array.isArray(result.models) ? result.models : [];
      setDetected(list);
      onToast('Modèles détectés', `${list.length} modèle(s) via ${result.url}`);
    } catch (error) {
      setDetected([]);
      onToast('Détection des modèles impossible', errorText(error), 'error');
    } finally {
      setProviderBusy(false);
    }
  };

  const pasteInto = async (apply: (text: string) => void, label: string) => {
    try {
      const text = await navigator.clipboard.readText();
      if (!text.trim()) {
        onToast('Presse-papier vide', undefined, 'error');
        return;
      }
      apply(text.trim());
      onToast('Collé', label);
    } catch {
      onToast('Collez avec Ctrl+V', 'Le système n’a pas autorisé la lecture du presse-papier.', 'error');
    }
  };

  const testProvider = async () => {
    setProviderBusy(true);
    setTestResult('');
    setTestError('');
    try {
      await api.setSetting('provider.base_url', baseUrl.trim());
      await api.setSetting('provider.model', model.trim());
      await api.setSetting('provider.preset', presetId || 'custom');
      await api.setSetting('provider.keyless', keyless ? 'on' : 'off');
      if (apiKey.trim()) {
        await api.setSecret('provider_api_key', apiKey.trim());
        setApiKey('');
      }
      const result = await api.providerTest(model.trim() || null);
      await refresh();
      const line = `${result.model} · ${result.ms} ms · réponse « ${result.text} »`;
      setTestResult(line);
      onToast('Test réussi', line);
    } catch (error) {
      const message = errorText(error);
      setTestError(message);
      onToast('Test du fournisseur échoué', message, 'error');
    } finally {
      setProviderBusy(false);
    }
  };

  const saveImageProvider = async (value: string) => {
    setImageProvider(value);
    try {
      await api.setSetting('image.provider', value);
      await refresh();
      onToast('Fournisseur d’images enregistré', value === 'vexa' ? 'Vexa AI (/image)' : 'Pollinations (1 image / 45 s / IP)');
    } catch (error) {
      onToast('Impossible d’enregistrer le fournisseur d’images', errorText(error), 'error');
    }
  };

  const startPairing = async () => {
    try {
      const code = await api.telegramPairStart();
      setPairCode(code);
      await refresh();
      onToast('Pairing code created', 'Send it from your own private chat with the bot.');
    } catch (error) {
      onToast('Could not create a pairing code', errorText(error), 'error');
    }
  };

  const telegram = settings?.telegram ?? {};
  const provider = settings?.provider ?? {};

  return (
    <div className="view cb-page">
      <div className="cb-pagehead">
        <div>
          <h1 className="cb-pagetitle">Settings</h1>
          <div className="cb-pagesub">Models, Telegram, launcher, storage and security. Secrets are encrypted with Windows DPAPI and never shown again.</div>
        </div>
      </div>

      <div className="tabs" style={{ marginBottom: 18 }}>
        {([['appearance', 'Apparence'], ['model', 'Modèle & clés'], ['connect', 'Connexions'], ['data', 'Données & sécurité']] as [typeof section, string][]).map(([id, label]) => (
          <button key={id} className={`tab ${section === id ? 'active' : ''}`} onClick={() => setSection(id)}>{label}</button>
        ))}
      </div>

      <div className="settings-grid">
{section === 'appearance' ? (
                <div className="panel">
          <div className="panel-head">
            <div className="panel-title">
              <Palette size={15} /> Appearance & launcher
            </div>
          </div>
          <div className="panel-body">
            <div className="setting-row">
              <div>
                <div className="setting-name">Theme</div>
                <div className="setting-desc">Dark graphite or a precise light theme.</div>
              </div>
              <div className="row">
                {['dark', 'light', 'system'].map((theme) => (
                  <button key={theme} className={`btn small ${settings?.theme === theme ? 'primary' : ''}`} onClick={() => void applyTheme(theme)}>
                    {theme}
                  </button>
                ))}
              </div>
            </div>
            <div className="setting-row">
              <div>
                <div className="setting-name">Reduce motion</div>
                <div className="setting-desc">Turns off view transitions and micro-animations.</div>
              </div>
              <button className={`switch ${settings?.reduceMotion ? 'on' : ''}`} onClick={() => void toggleMotion()} aria-label="Reduce motion" />
            </div>
            <div className="setting-row">
              <div>
                <div className="setting-name">Desktop notifications</div>
                <div className="setting-desc">Toasts for workflow results and agent notifications.</div>
              </div>
              <button className={`switch ${settings?.notifications ? 'on' : ''}`} onClick={() => void toggleNotifications()} aria-label="Notifications" />
            </div>
            <div className="setting-row" style={{ alignItems: 'flex-start' }}>
              <div>
                <div className="setting-name">Global launcher shortcut</div>
                <div className="setting-desc">Opens quick capture from any application. Default CommandOrControl+Space.</div>
              </div>
              <div className="row">
                <input className="input mono" style={{ width: 190 }} value={hotkey} onChange={(event) => setHotkey(event.target.value)} aria-label="Launcher shortcut" />
                <button className="btn small" onClick={() => void applyHotkey()}>
                  Apply
                </button>
              </div>
            </div>
            <div className="setting-row">
              <div>
                <div className="setting-name">Universal command palette</div>
                <div className="setting-desc">Ctrl+K in the main window: apps, notes, tasks, projects, files and commands.</div>
              </div>
              <kbd>Ctrl K</kbd>
            </div>
          </div>
        </div>
      ) : null}{section === 'model' ? (
                <div className="panel">
          <div className="panel-head">
            <div className="panel-title">
              <Bot size={15} /> Model provider
            </div>
            <span className={`chip ${provider.keySet || keyless ? 'accent' : 'warn'}`}>{keyless ? 'sans clé' : provider.keySet ? 'key stored' : 'no key'}</span>
          </div>
          <div className="panel-body">
            <div className="field">
              <span className="label">Fournisseur</span>
              <select className="input" value={presets.some((item) => item.id === presetId) ? presetId : 'custom'} onChange={(event) => void applyPreset(event.target.value)} disabled={providerBusy}>
                {presets.map((item) => (
                  <option key={item.id} value={item.id}>
                    {item.name}{item.keyless ? ' · sans clé' : ''}
                  </option>
                ))}
                <option value="custom">Personnalisé (URL + modèle libres)</option>
              </select>
              {(() => {
                const note = presets.find((item) => item.id === presetId)?.notes;
                return note ? <span className="hint">{note}</span> : null;
              })()}
            </div>
            <div className="field">
              <span className="label">Base URL (OpenAI-compatible)</span>
              <input className="input mono" value={baseUrl} onChange={(event) => setBaseUrl(event.target.value)} placeholder="https://api.groq.com/openai/v1" />
              <span className="hint">Groq: https://api.groq.com/openai/v1 · local server: http://127.0.0.1:1234/v1</span>
            </div>
            <div className="field">
              <span className="label">Model</span>
              <input className="input mono" value={model} onChange={(event) => setModel(event.target.value)} placeholder="openai/gpt-oss-120b" list="jarvis-models" />
              <datalist id="jarvis-models">
                <option value="openai/gpt-oss-120b" />
                <option value="openai/gpt-oss-20b" />
                <option value="qwen/qwen3.8-27b" />
                <option value="openai/gpt-oss-safeguard-20b" />
                <option value="allam-2-7b" />
              </datalist>
              <span className="hint">Model names follow the provider catalogue and stay editable. Utilise « Détecter les modèles » pour interroger /models.</span>
              {detected.length > 0 ? (
                <select className="input mono" style={{ marginTop: 6 }} value={detected.includes(model) ? model : ''} onChange={(event) => event.target.value && setModel(event.target.value)}>
                  <option value="">— {detected.length} modèle(s) détecté(s) — choisir —</option>
                  {detected.map((item) => (
                    <option key={item} value={item}>{item}</option>
                  ))}
                </select>
              ) : null}
            </div>
            <div className="field">
              <span className="label">
                <KeyRound size={11} /> Clé API Groq (ou autre fournisseur) {provider.keySet ? '— enregistrée, chiffrée DPAPI ; tapez pour la remplacer' : keyless ? '— inutile pour ce fournisseur' : '— non enregistrée'}
              </span>
              <div className="row">
                <input className="input" type="password" value={apiKey} onChange={(event) => setApiKey(event.target.value)} placeholder="gsk_… (Groq)" autoComplete="off" style={{ flex: 1 }} />
                <button className="btn small" type="button" onClick={() => void pasteInto(setApiKey, 'Clé API collée — cliquez sur Tester ou Save provider.')} disabled={busy || providerBusy}>
                  Coller
                </button>
              </div>
              <span className="hint">La clé n’est jamais réaffichée en clair. Elle est chiffrée avec DPAPI pour votre compte Windows. Cliquez sur <strong>Tester la clé</strong> pour l’enregistrer et vérifier tout de suite qu’un modèle répond ; le chat utilise ensuite ce fournisseur sans redémarrage.</span>
            </div>
            <div className="row" style={{ flexWrap: 'wrap' }}>
              <button className="btn primary" onClick={() => void saveProvider()} disabled={busy || providerBusy}>
                <Save size={13} /> Save provider
              </button>
              <button className="btn" onClick={() => void detectModels()} disabled={providerBusy}>
                <RefreshCw size={13} /> Détecter les modèles
              </button>
              <button className="btn" onClick={() => void testProvider()} disabled={providerBusy}>
                {providerBusy ? 'Test…' : 'Tester la clé'}
              </button>
            </div>
            {testResult ? (
              <div className="hint" style={{ marginTop: 8, color: '#6fd3b0' }}>✓ Test réussi : {testResult}</div>
            ) : null}
            {testError ? (
              <div className="hint" style={{ marginTop: 8, color: '#f2937c' }}>✗ Échec du test : {testError}</div>
            ) : null}
            <div className="field" style={{ marginTop: 14 }}>
              <span className="label">Fournisseur d’images (outil generate_image)</span>
              <select className="input" value={imageProvider} onChange={(event) => void saveImageProvider(event.target.value)}>
                <option value="pollinations">Pollinations — sans clé, 1 image / 45 s / IP (images seulement)</option>
                <option value="vexa">Vexa AI — sans clé, modèle flux par défaut (texte + images)</option>
              </select>
              <span className="hint">Pollinations : https://image.pollinations.ai/prompt/… · Vexa : https://vexa-ai.pages.dev/image puis proxy_url. Aucun des deux n’est utilisé pour le chat Pollinations (clé requise).</span>
            </div>
            {keyless ? <div className="hint">Ce fournisseur fonctionne sans clé : le champ API key peut rester vide.</div> : null}
          </div>
        </div>
      ) : null}{section === 'connect' ? (
                <div className="panel">
          <div className="panel-head">
            <div className="panel-title">
              <Send size={15} /> Telegram
            </div>
            <span className={`chip ${telegram.polling ? 'accent' : telegram.ownerId ? 'indigo' : ''}`}>
              {telegram.polling ? 'polling' : telegram.ownerId ? `owner ${telegram.ownerId}` : 'not paired'}
            </span>
          </div>
          <div className="panel-body">
            <ol className="hint" style={{ margin: '0 0 12px 18px', padding: 0, lineHeight: 1.6 }}>
              <li>Ouvrez Telegram et écrivez à <strong>@BotFather</strong> (ou <a href="https://t.me/BotFather" target="_blank" rel="noreferrer">t.me/BotFather</a>).</li>
              <li>Envoyez <code>/newbot</code>, choisissez un nom puis un identifiant de bot qui finit par <code>bot</code>.</li>
              <li>Copiez le jeton que BotFather renvoie (forme <code>123456789:AAH…</code>).</li>
              <li>Collez-le ci-dessous puis cliquez sur <strong>Enregistrer le jeton</strong>. Il est chiffré avec DPAPI et jamais réaffiché.</li>
              <li>Cliquez sur <strong>Démarrer l’écoute</strong> : le badge passe à <em>polling</em>.</li>
              <li>Cliquez sur <strong>Nouveau code</strong>, puis envoyez le code à 6 chiffres à votre bot dans une conversation privée.</li>
              <li>Le bot répond « Paired ». Écrivez « Bonjour » : Jarvis répond. Pour une commande sensible, le bot demande une approbation avec <em>Allow once</em> / <em>Deny</em>.</li>
            </ol>
            <div className="hint" style={{ marginBottom: 12 }}>Commandes dans Telegram : <code>/help</code>, <code>/status</code>, <code>/tasks</code>, <code>/note &lt;texte&gt;</code>, <code>/cancel</code>.</div>
            <div className="field">
              <span className="label">Jeton du bot (@BotFather) {telegram.tokenSet ? '— enregistré ; tapez pour le remplacer' : '— non enregistré'}</span>
              <div className="row">
                <input className="input" type="password" value={botToken} onChange={(event) => setBotToken(event.target.value)} placeholder="123456:ABC…" autoComplete="off" style={{ flex: 1 }} />
                <button className="btn small" type="button" onClick={() => void pasteInto(setBotToken, 'Jeton du bot collé — cliquez sur Enregistrer le jeton.')}>
                  Coller
                </button>
              </div>
            </div>
            <div className="row" style={{ marginBottom: 12 }}>
              <button className="btn" onClick={() => void saveSecret('telegram_bot_token', botToken, () => setBotToken(''))} disabled={busy}>
                <Save size={13} /> Enregistrer le jeton
              </button>
              {telegram.polling ? (
                <button className="btn danger" onClick={() => void api.telegramStop().then(refresh)}>
                  Arrêter l’écoute
                </button>
              ) : (
                <button className="btn" onClick={() => void api.telegramStart().then(refresh).catch((error) => onToast('Impossible de démarrer l’écoute', errorText(error), 'error'))}>
                  Démarrer l’écoute
                </button>
              )}
            </div>
            <div className="setting-row" style={{ alignItems: 'flex-start' }}>
              <div>
                <div className="setting-name">Appariement du propriétaire</div>
                <div className="setting-desc">
                  Un seul compte Telegram numérique peut contrôler Jarvis, dans une conversation privée. Générez un code, puis envoyez-le depuis votre propre conversation avec le bot. Les autres comptes sont refusés et journalisés.
                </div>
              </div>
              <button className="btn small" onClick={() => void startPairing()}>
                Nouveau code
              </button>
            </div>
            {pairCode ? (
              <div className="row" style={{ marginTop: 10 }}>
                <span className="pair-code">{pairCode}</span>
                <span className="hint grow">Envoyez ce code à 6 chiffres à votre bot dans une conversation privée.</span>
              </div>
            ) : null}
            <div className="setting-row">
              <div>
                <div className="setting-name">Long polling</div>
                <div className="setting-desc">Sortant uniquement : aucun webhook public, aucun port ouvert. La position de lecture est enregistrée pour éviter les doublons.</div>
              </div>
              <span className={`dot ${telegram.polling ? 'ok' : ''}`} />
            </div>
          </div>
        </div>
      ) : null}{section === 'connect' ? (
                <div className="panel">
          <div className="panel-head">
            <div className="panel-title">
              <Cloud size={15} /> Cloudflare & remote access
            </div>
            <span className={`chip ${settings?.cloudflare?.tokenSet ? 'accent' : ''}`}>{settings?.cloudflare?.tokenSet ? 'token stored' : 'no token'}</span>
          </div>
          <div className="panel-body">
            <div className="field">
              <span className="label">Cloudflare API token {settings?.cloudflare?.tokenSet ? '(stored — type to replace)' : ''}</span>
              <input className="input" type="password" value={cloudflareToken} onChange={(event) => setCloudflareToken(event.target.value)} placeholder="Cloudflare scoped token" autoComplete="off" />
              <span className="hint">Encrypted with DPAPI. The tunnel helper is supervised by the My Jarvis tunnel component.</span>
            </div>
            <button className="btn" onClick={() => void saveSecret('cloudflare_token', cloudflareToken, () => setCloudflareToken(''))} disabled={busy}>
              <Save size={13} /> Store token
            </button>
            <div className="hint" style={{ marginTop: 10 }}>
              Cloudflare Tunnel is not authentication. Every remote call must still pass application-level signature and policy checks. Shell and filesystem endpoints are never exposed directly to the Internet.
            </div>
            <div className="hint" style={{ marginTop: 8 }}>
              Le démarrage/supervision du tunnel Cloudflare et le pavé d’appariement pour arena.ai se trouvent dans la vue <strong>Agents</strong> (section « Tunnel Cloudflare & agents IA externes »).
            </div>
          </div>
        </div>
      ) : null}{section === 'data' ? (
                <div className="panel">
          <div className="panel-head">
            <div className="panel-title">
              <Database size={15} /> Storage & backup
            </div>
          </div>
          <div className="panel-body">
            <div className="field">
              <span className="label">Agent workspace folder</span>
              <div className="row">
                <input className="input mono" value={workspace} onChange={(event) => setWorkspace(event.target.value)} />
                <button className="btn small" onClick={() => void saveSetting('workspace', workspace.trim())}>
                  Save
                </button>
              </div>
              <span className="hint">Filesystem tools cannot leave this folder. Notes and the database live in {settings?.dataHome}.</span>
            </div>
            <div className="setting-row">
              <div>
                <div className="setting-name">Export backup</div>
                <div className="setting-desc">JSON bundle with tasks, projects, notes, workflows and memories. Secrets are never included.</div>
              </div>
              <button
                className="btn small"
                onClick={async () => {
                  try {
                    const result = await api.backupExport();
                    setBackupPath(result.path);
                    onToast('Backup written', result.path);
                  } catch (error) {
                    onToast('Backup failed', errorText(error), 'error');
                  }
                }}
              >
                Export
              </button>
            </div>
            <div className="field" style={{ marginTop: 10 }}>
              <span className="label">Restore from a backup file</span>
              <div className="row">
                <input className="input mono" value={backupPath} onChange={(event) => setBackupPath(event.target.value)} placeholder="C:\\Users\\…\\backup-….json" />
                <button
                  className="btn small"
                  disabled={!backupPath.trim()}
                  onClick={async () => {
                    try {
                      const result = await api.backupRestore(backupPath.trim());
                      onToast('Backup restored', `${result.tasks} tasks · ${result.projects} projects · ${result.notes} notes · ${result.workflows} workflows`);
                    } catch (error) {
                      onToast('Restore failed', errorText(error), 'error');
                    }
                  }}
                >
                  Restore
                </button>
              </div>
              <span className="hint">Restore merges into the current data by id; nothing is deleted.</span>
            </div>
            <div className="row" style={{ marginTop: 8 }}>
              <span className="hint">Jarvis {settings?.version} · timezone {settings?.timezone}</span>
            </div>
          </div>
        </div>
      ) : null}{section === 'data' ? (
                <div className="panel">
          <div className="panel-head">
            <div className="panel-title">
              <ShieldCheck size={15} /> Security posture
            </div>
          </div>
          <div className="panel-body col" style={{ gap: 8 }}>
            <div className="row">
              <span className="dot ok" />
              <span>Rust validates every tool call, the jail and the risk table.</span>
            </div>
            <div className="row">
              <span className="dot ok" />
              <span>High-risk tools (shell, processes) always need your approval.</span>
            </div>
            <div className="row">
              <span className="dot ok" />
              <span>Every tool call, denial and approval is written to the Activity log.</span>
            </div>
            <div className="row">
              <span className="dot ok" />
              <span>Secrets are DPAPI-encrypted per Windows user; they never reach logs or prompts.</span>
            </div>
            <div className="row">
              <span className="dot ok" />
              <span>Workflow runs are bounded, cancellable and end in a terminal state.</span>
            </div>
            <div className="row">
              <span className="dot ok" />
              <span>Tool output and file contents are treated as data, never as instructions.</span>
            </div>
            <div className="row">
              <Bell size={13} style={{ color: 'var(--muted)' }} />
              <span className="hint">Jarvis never runs unattended high-risk automation unless you mark the workflow node as pre-approved.</span>
            </div>
            <div className="row">
              <Timer size={13} style={{ color: 'var(--muted)' }} />
              <span className="hint">Schedule checks run every 20 seconds in America/Guadeloupe.</span>
            </div>
          </div>
        </div>
      ) : null}
      </div>
{section === 'model' ? (
              <div className="panel" style={{ marginTop: 14 }}>
        <div className="panel-head">
          <div className="panel-title"><KeyRound size={12} /> Clés API gratuites (Power Lab & Worker de nuit)</div>
          <span className="hint">Stockées localement pour tests rapides</span>
        </div>
        <div className="panel-body" style={{ display: 'grid', gap: 10 }}>
          {[
            { id: 'openrouter_free', label: 'OpenRouter (:free)', hint: 'openrouter.ai — 20 RPM / 50 RPD sans carte' },
            { id: 'gemini_free', label: 'Google AI Studio (Gemini)', hint: 'aistudio.google.com — free tier Flash/Gemma' },
            { id: 'groq_free', label: 'Groq Free Tier', hint: 'console.groq.com — inférence ultra-rapide' },
            { id: 'cohere_trial', label: 'Cohere Trial', hint: 'dashboard.cohere.com — 1 000 req/mois' },
          ].map((p) => (
            <div key={p.id} style={{ display: 'grid', gap: 4 }}>
              <label style={{ fontSize: 12, fontWeight: 600 }}>{p.label} <span className="hint">({p.hint})</span></label>
              <input
                className="input"
                type="password"
                defaultValue={localStorage.getItem('jarvis_key_' + p.id) ?? ''}
                placeholder={'Coller la clé ' + p.label + '…'}
                onBlur={(e) => {
                  localStorage.setItem('jarvis_key_' + p.id, e.target.value.trim());
                  onToast('Clé enregistrée', p.label);
                }}
              />
            </div>
          ))}
        </div>
      </div>
      ) : null}
    </div>
  );
}
