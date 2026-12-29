import { useCallback, useEffect, useState } from 'react';
import Activity from 'lucide-react/dist/esm/icons/activity.js';
import AppWindow from 'lucide-react/dist/esm/icons/app-window.js';
import Camera from 'lucide-react/dist/esm/icons/camera.js';
import Clipboard from 'lucide-react/dist/esm/icons/clipboard.js';
import Cpu from 'lucide-react/dist/esm/icons/cpu.js';
import FolderOpen from 'lucide-react/dist/esm/icons/folder-open.js';
import HardDrive from 'lucide-react/dist/esm/icons/hard-drive.js';
import Monitor from 'lucide-react/dist/esm/icons/monitor.js';
import Play from 'lucide-react/dist/esm/icons/play.js';
import RefreshCw from 'lucide-react/dist/esm/icons/refresh-cw.js';
import Search from 'lucide-react/dist/esm/icons/search.js';
import Terminal from 'lucide-react/dist/esm/icons/terminal.js';
import X from 'lucide-react/dist/esm/icons/x.js';
import { api, errorText } from '../lib/api';
import type { ToastFn } from '../App';

interface Props {
  onToast: ToastFn;
}

const go = (bytes: unknown): string => {
  if (bytes == null) return '—';
  const n = Number(bytes) || 0;
  return n >= 1e9 ? `${(n / 1e9).toFixed(1)} Go` : n >= 1e6 ? `${(n / 1e6).toFixed(0)} Mo` : `${n} o`;
};
const bar = (pct: number) => Math.max(0, Math.min(100, Math.round(pct)));

export default function Computer({ onToast }: Props) {
  const [info, setInfo] = useState<any>(null);
  const [processes, setProcesses] = useState<any[]>([]);
  const [procQuery, setProcQuery] = useState('');
  const [windows, setWindows] = useState<any[]>([]);
  const [apps, setApps] = useState<any[]>([]);
  const [appQuery, setAppQuery] = useState('');
  const [shot, setShot] = useState<any>(null);
  const [workspacePath, setWorkspacePath] = useState('.');
  const [entries, setEntries] = useState<any[]>([]);
  const [filePreview, setFilePreview] = useState<any>(null);
  const [tab, setTab] = useState<'system' | 'processes' | 'apps' | 'windows' | 'files'>('system');
  const [busy, setBusy] = useState(false);
  const [details, setDetails] = useState<any>(null);
  const [detailsLoading, setDetailsLoading] = useState(false);

  const loadDetails = useCallback(async () => {
    setDetailsLoading(true);
    try {
      setDetails(await api.computerDetails());
    } catch (error) {
      onToast('Could not read the full system dossier', errorText(error), 'error');
    } finally {
      setDetailsLoading(false);
    }
  }, [onToast]);

  const loadProcesses = useCallback(async () => {
    try {
      setProcesses(await api.listProcesses(procQuery || undefined));
    } catch (error) {
      onToast('Could not list processes', errorText(error), 'error');
    }
  }, [onToast, procQuery]);

  const loadWindows = useCallback(async () => {
    try {
      setWindows(await api.listWindows());
    } catch (error) {
      onToast('Could not list windows', errorText(error), 'error');
    }
  }, [onToast]);

  const loadApps = useCallback(async () => {
    try {
      setApps(await api.listApps(appQuery || undefined));
    } catch (error) {
      onToast('Could not list applications', errorText(error), 'error');
    }
  }, [appQuery, onToast]);

  const loadFolder = useCallback(
    async (path: string) => {
      try {
        const listing = await api.workspaceList(path);
        setEntries(listing.entries ?? []);
        setWorkspacePath(path);
        setFilePreview(null);
      } catch (error) {
        onToast('Could not open that folder', errorText(error), 'error');
      }
    },
    [onToast],
  );

  useEffect(() => {
    (async () => {
      try {
        setInfo(await api.systemInfo());
        await loadFolder('.');
      } catch (error) {
        onToast('Could not read the machine information', errorText(error), 'error');
      }
    })();
  }, [loadFolder, onToast]);

  useEffect(() => {
    if (tab === 'system') void loadDetails();
    if (tab === 'processes') void loadProcesses();
    if (tab === 'windows') void loadWindows();
    if (tab === 'apps') void loadApps();
  }, [tab, loadDetails, loadProcesses, loadWindows, loadApps]);

  const screenshot = async () => {
    setBusy(true);
    try {
      const capture = await api.captureScreen();
      setShot(capture);
      onToast('Screenshot captured', capture.path);
    } catch (error) {
      onToast('Could not capture the screen', errorText(error), 'error');
    } finally {
      setBusy(false);
    }
  };

  const openEntry = async (entry: any) => {
    const path = workspacePath === '.' ? entry.name : `${workspacePath}/${entry.name}`;
    if (entry.dir) {
      await loadFolder(path);
    } else {
      try {
        const file = await api.workspaceRead(path);
        setFilePreview({ path, ...file });
      } catch (error) {
        onToast('Could not read the file', errorText(error), 'error');
      }
    }
  };

  return (
    <div className="view cb-page">
      <div className="cb-pagehead">
        <div>
          <h1 className="cb-pagetitle">Computer</h1>
          <div className="cb-pagesub">The machine Jarvis can inspect and control. Tools run through the risk table and the approval dialog.</div>
        </div>
        <div className="cb-pageactions">
          <button className="btn" onClick={() => void screenshot()} disabled={busy}>
            <Camera size={14} /> {busy ? 'Capturing…' : 'Capture screen'}
          </button>
          {info ? (
            <button className="btn" onClick={() => void api.copyClipboard(info.workspace).then(() => onToast('Copied', 'Workspace path copied to the clipboard.'))}>
              <Clipboard size={14} /> Copy workspace path
            </button>
          ) : null}
        </div>
      </div>

      {info ? (
        <div className="stat-strip">
          <div className="stat">
            <span className="stat-value">{info.hostname || 'Windows'}</span>
            <span className="stat-label">Machine</span>
          </div>
          <div className="stat">
            <span className="stat-value">{info.cpus}</span>
            <span className="stat-label">Logical CPUs</span>
          </div>
          <div className="stat">
            <span className="stat-value">{info.version}</span>
            <span className="stat-label">Jarvis version</span>
          </div>
          <div className="stat" style={{ minWidth: 260 }}>
            <span className="stat-value mono truncate" style={{ fontSize: 12.5 }}>{info.workspace}</span>
            <span className="stat-label">Workspace folder</span>
          </div>
        </div>
      ) : null}

      {shot ? (
        <div className="panel" style={{ marginBottom: 16 }}>
          <div className="panel-head">
            <div className="panel-title">
              <Monitor size={15} /> Screenshot · {shot.width}×{shot.height}
            </div>
            <div className="row">
              <span className="hint mono truncate" style={{ maxWidth: 320 }}>{shot.path}</span>
              <button className="icon-btn" onClick={() => setShot(null)} aria-label="Close screenshot">
                <X size={14} />
              </button>
            </div>
          </div>
          <div className="panel-body">
            <div className="screenshot-box">
              <img src={shot.dataUrl} alt="Desktop screenshot captured by Jarvis" />
            </div>
          </div>
        </div>
      ) : null}

      <div className="tabs">
        {(
          [
            ['system', 'Système complet'],
            ['processes', 'Processes'],
            ['apps', 'Applications'],
            ['windows', 'Windows'],
            ['files', 'Workspace files'],
          ] as [typeof tab, string][]
        ).map(([id, label]) => (
          <button key={id} className={`tab ${tab === id ? 'active' : ''}`} onClick={() => setTab(id)}>
            {label}
          </button>
        ))}
      </div>

      {tab === 'system' ? (
        <div style={{ display: 'grid', gap: 14 }}>
          <div className="panel">
            <div className="panel-head">
              <div className="panel-title"><Activity size={15} /> Dossier système complet <span className="hint" style={{ fontWeight: 400 }}>collecté en direct sur cette machine</span></div>
              <button className="btn small" onClick={() => void loadDetails()} disabled={detailsLoading}><RefreshCw size={12} /> {detailsLoading ? 'Collecte…' : 'Actualiser'}</button>
            </div>
            <div className="panel-body">
              {!details ? (
                <p className="hint">{detailsLoading ? 'Collecte du dossier système…' : 'Aucune donnée pour le moment — cliquez sur Actualiser.'}</p>
              ) : (
                <div style={{ display: 'grid', gap: 14 }}>
                  <div className="grid-2" style={{ alignItems: 'start' }}>
                    <div>
                      <b>Système</b>
                      <p className="hint" style={{ marginTop: 6 }}>OS : <b>{details.os?.caption}</b></p>
                      <p className="hint">Version {details.os?.version} · build {details.os?.build} · {details.os?.arch}</p>
                      <p className="hint">Démarré le {details.os?.boot ? new Date(details.os.boot).toLocaleString('fr-FR') : '—'} · en marche depuis <b>{details.os?.uptime_hours} h</b></p>
                      <p className="hint" style={{ marginTop: 6 }}>RAM totale : <b>{details.os?.total_ram_mb} Mo</b> · libre : {details.os?.free_ram_mb} Mo</p>
                      <div style={{ height: 7, borderRadius: 4, background: 'rgba(255,255,255,0.08)', marginTop: 4 }}>
                        <div style={{ width: `${bar(100 - (Number(details.os?.free_ram_mb || 0) / Math.max(1, Number(details.os?.total_ram_mb || 1))) * 100)}%`, height: '100%', borderRadius: 4, background: '#6fd3b0' }} />
                      </div>
                    </div>
                    <div>
                      <b><Cpu size={13} /> Processeur</b>
                      <p className="hint" style={{ marginTop: 6 }}>{details.cpu?.name}</p>
                      <p className="hint">Cœurs physiques : <b>{details.cpu?.cores}</b> · processeurs logiques : {details.cpu?.logical} · horloge max : {details.cpu?.max_clock_mhz} MHz</p>
                      <p className="hint" style={{ marginTop: 8 }}><b>Graphique</b></p>
                      {(details.gpus ?? []).length === 0 ? <p className="hint">Aucun GPU rapporté.</p> : (details.gpus ?? []).map((g: any, i: number) => (
                        <p key={i} className="hint">{g.Name} · VRAM {go(g.AdapterRAM)} · pilote {g.DriverVersion}</p>
                      ))}
                    </div>
                  </div>
                  <div>
                    <b><HardDrive size={13} /> Disques</b>
                    <div style={{ display: 'grid', gap: 8, marginTop: 6 }}>
                      {(details.disks ?? []).map((d: any) => {
                        const size = Number(d.Size) || 0; const free = Number(d.FreeSpace) || 0;
                        const usedPct = size > 0 ? ((size - free) / size) * 100 : 0;
                        return (
                          <div key={d.DeviceID}>
                            <p className="hint"><b>{d.DeviceID}</b> {d.VolumeName ? `· ${d.VolumeName}` : ''} · {d.FileSystem} · {go(free)} libre / {go(size)} ({bar(usedPct)}% utilisé)</p>
                            <div style={{ height: 6, borderRadius: 3, background: 'rgba(255,255,255,0.08)' }}>
                              <div style={{ width: `${bar(usedPct)}%`, height: '100%', borderRadius: 3, background: usedPct > 90 ? '#f2937c' : usedPct > 75 ? '#e8bd62' : '#6fd3b0' }} />
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                  <div className="grid-2" style={{ alignItems: 'start' }}>
                    <div>
                      <b>Réseau</b>
                      {(details.networks ?? []).length === 0 ? <p className="hint" style={{ marginTop: 6 }}>Aucune carte réseau active rapportée.</p> : (details.networks ?? []).map((n: any, i: number) => (
                        <div key={i} style={{ marginTop: 6 }}>
                          <p className="hint">{n.Description}</p>
                          <p className="hint mono" style={{ fontSize: 11 }}>{n.IPs}</p>
                          <p className="hint mono" style={{ fontSize: 11 }}>passerelle : {n.Gateway || '—'} · MAC : {n.MACAddress}</p>
                        </div>
                      ))}
                    </div>
                    <div>
                      <b>Batterie</b>
                      {details.battery?.EstimatedChargeRemaining != null ? (
                        <div style={{ marginTop: 6 }}>
                          <p className="hint">Charge : <b>{details.battery.EstimatedChargeRemaining}%</b> · état {details.battery.BatteryStatus}</p>
                          <div style={{ height: 7, borderRadius: 4, background: 'rgba(255,255,255,0.08)', marginTop: 4 }}>
                            <div style={{ width: `${bar(Number(details.battery.EstimatedChargeRemaining) || 0)}%`, height: '100%', borderRadius: 4, background: '#6fd3b0' }} />
                          </div>
                        </div>
                      ) : (
                        <p className="hint" style={{ marginTop: 6 }}>Aucune batterie détectée (machine sur secteur).</p>
                      )}
                    </div>
                  </div>
                  <div>
                    <b>Top processus (temps CPU cumulé)</b>
                    <table className="proc-table" style={{ marginTop: 6 }}>
                      <thead><tr><th>Processus</th><th style={{ width: 90 }}>PID</th><th style={{ width: 140 }}>CPU cumulé</th><th style={{ width: 110 }}>Mémoire</th></tr></thead>
                      <tbody>
                        {(details.top_processes ?? []).map((p: any) => (
                          <tr key={p.Id}><td>{p.Name}</td><td>{p.Id}</td><td>{Math.round(Number(p.CPU) || 0)} s</td><td>{p.MemMB} Mo</td></tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>
      ) : null}

      {tab === 'processes' ? (
        <div className="panel">
          <div className="panel-head">
            <div className="panel-title">
              <Terminal size={15} /> Running processes <span className="hint" style={{ fontWeight: 400 }}>{processes.length}</span>
            </div>
            <div className="row">
              <div className="row" style={{ gap: 5 }}>
                <Search size={13} style={{ color: 'var(--muted)' }} />
                <input className="input" style={{ width: 190, height: 28 }} placeholder="Filter by name…" value={procQuery} onChange={(event) => setProcQuery(event.target.value)} onKeyDown={(event) => event.key === 'Enter' && void loadProcesses()} aria-label="Filter processes" />
              </div>
              <button className="btn small" onClick={() => void loadProcesses()}>
                <RefreshCw size={12} /> Refresh
              </button>
            </div>
          </div>
          <div className="scroll-box">
            <table className="proc-table">
              <thead>
                <tr>
                  <th style={{ width: 90 }}>PID</th>
                  <th style={{ width: 90 }}>Parent</th>
                  <th>Name</th>
                </tr>
              </thead>
              <tbody>
                {processes.map((process) => (
                  <tr key={process.pid}>
                    <td>{process.pid}</td>
                    <td>{process.parent}</td>
                    <td>{process.name}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      ) : null}

      {tab === 'apps' ? (
        <div className="panel">
          <div className="panel-head">
            <div className="panel-title">
              <AppWindow size={15} /> Start Menu applications <span className="hint" style={{ fontWeight: 400 }}>{apps.length}</span>
            </div>
            <div className="row">
              <div className="row" style={{ gap: 5 }}>
                <Search size={13} style={{ color: 'var(--muted)' }} />
                <input className="input" style={{ width: 190, height: 28 }} placeholder="Find an application…" value={appQuery} onChange={(event) => setAppQuery(event.target.value)} onKeyDown={(event) => event.key === 'Enter' && void loadApps()} aria-label="Filter applications" />
              </div>
              <button className="btn small" onClick={() => void loadApps()}>
                <RefreshCw size={12} /> Refresh
              </button>
            </div>
          </div>
          <div className="scroll-box">
            {apps.length === 0 ? (
              <div className="empty">No application matches.</div>
            ) : (
              apps.map((app) => (
                <div className="list-row" key={app.path}>
                  <div className="grow" style={{ minWidth: 0 }}>
                    <div className="truncate" style={{ fontWeight: 550 }}>{app.name}</div>
                    <div className="hint truncate mono" style={{ fontSize: 10.5 }}>{app.path}</div>
                  </div>
                  <button
                    className="btn small"
                    onClick={async () => {
                      try {
                        const result = await api.launchApp(app.name);
                        onToast('Launched', result.launched);
                      } catch (error) {
                        onToast('Could not launch', errorText(error), 'error');
                      }
                    }}
                  >
                    <Play size={12} /> Launch
                  </button>
                </div>
              ))
            )}
          </div>
        </div>
      ) : null}

      {tab === 'windows' ? (
        <div className="panel">
          <div className="panel-head">
            <div className="panel-title">
              <Monitor size={15} /> Visible windows <span className="hint" style={{ fontWeight: 400 }}>{windows.length}</span>
            </div>
            <button className="btn small" onClick={() => void loadWindows()}>
              <RefreshCw size={12} /> Refresh
            </button>
          </div>
          <div className="panel-body flush">
            {windows.length === 0 ? (
              <div className="empty">No visible window was reported.</div>
            ) : (
              windows.map((window) => (
                <div className="list-row" key={window.id}>
                  <span className={`dot ${window.active ? 'ok' : ''}`} />
                  <span className="grow truncate">{window.title}</span>
                  <span className="hint mono">pid {window.pid}</span>
                  <span className="hint mono">
                    {window.bounds?.[2]}×{window.bounds?.[3]}
                  </span>
                </div>
              ))
            )}
          </div>
        </div>
      ) : null}

      {tab === 'files' ? (
        <div className="grid-2" style={{ alignItems: 'start' }}>
          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">
                <FolderOpen size={15} /> <span className="mono" style={{ fontSize: 12 }}>{workspacePath}</span>
              </div>
              <div className="row">
                {workspacePath !== '.' ? (
                  <button className="btn small" onClick={() => void loadFolder(workspacePath.includes('/') ? workspacePath.slice(0, workspacePath.lastIndexOf('/')) : '.')}>
                    Up
                  </button>
                ) : null}
                <button className="btn small" onClick={() => void loadFolder(workspacePath)}>
                  <RefreshCw size={12} />
                </button>
              </div>
            </div>
            <div className="panel-body flush">
              {entries.length === 0 ? (
                <div className="empty">
                  <strong>Empty folder</strong>
                  The workspace is where agents may read and write files.
                </div>
              ) : (
                entries.map((entry) => (
                  <div key={entry.name} className="list-row clickable" onClick={() => void openEntry(entry)}>
                    <FolderOpen size={13} style={{ color: entry.dir ? 'var(--accent)' : 'var(--muted)' }} />
                    <span className="grow truncate">{entry.name}</span>
                    <span className="hint">{entry.dir ? 'folder' : `${entry.size} B`}</span>
                  </div>
                ))
              )}
            </div>
          </div>
          <div className="panel">
            <div className="panel-head">
              <div className="panel-title">{filePreview ? filePreview.path : 'File preview'}</div>
            </div>
            <div className="panel-body">
              {!filePreview ? (
                <div className="empty">Select a file to read it. Binary files are shown as base64.</div>
              ) : filePreview.binary ? (
                <pre className="mono" style={{ fontSize: 11, whiteSpace: 'pre-wrap', wordBreak: 'break-all', userSelect: 'text' }}>{filePreview.base64}</pre>
              ) : (
                <pre className="mono" style={{ fontSize: 12, whiteSpace: 'pre-wrap', wordBreak: 'break-word', maxHeight: 460, overflow: 'auto', userSelect: 'text' }}>{filePreview.text}</pre>
              )}
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
