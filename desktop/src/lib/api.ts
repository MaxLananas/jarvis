import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type Json = Record<string, any>;

export interface JarvisEvent {
  type: string;
  at: number;
  [key: string]: any;
}

export const api = {
  bootstrap: () => invoke<Json>('bootstrap'),
  dashboard: () => invoke<Json>('dashboard'),

  listTasks: (includeDone = false, projectId?: string, tag?: string) =>
    invoke<Json[]>('list_tasks', { includeDone, projectId: projectId ?? null, tag: tag ?? null }),
  createTask: (input: Json) => invoke<Json>('create_task', { input }),
  quickAddTask: (text: string, projectId?: string) =>
    invoke<Json>('quick_add_task', { text, projectId: projectId ?? null }),
  updateTask: (id: string, patch: Json) => invoke<Json>('update_task', { id, patch }),
  completeTask: (id: string) => invoke<Json>('complete_task', { id }),
  deleteTask: (id: string) => invoke<void>('delete_task', { id }),
  addTime: (taskId: string | null, minutes: number) => invoke<void>('add_time', { taskId, minutes }),
  taskStats: (days = 14) => invoke<Json>('task_stats', { days }),
  focusStart: (mode: string, minutes: number, taskId?: string | null) =>
    invoke<Json>('focus_start', { mode, minutes, taskId: taskId ?? null }),
  focusStop: (id: string) => invoke<Json>('focus_stop', { id }),

  listProjects: () => invoke<Json[]>('list_projects'),
  createProject: (name: string, color?: string, description?: string) =>
    invoke<Json>('create_project', { name, color: color ?? null, description: description ?? null }),
  updateProject: (id: string, patch: Json) => invoke<Json>('update_project', { id, patch }),
  deleteProject: (id: string) => invoke<void>('delete_project', { id }),

  listNotes: () => invoke<Json[]>('list_notes'),
  readNote: (id: string) => invoke<Json>('read_note', { id }),
  saveNote: (payload: Json) => invoke<Json>('save_note', payload),
  deleteNote: (id: string) => invoke<void>('delete_note', { id }),
  searchNotes: (query: string) => invoke<Json[]>('search_notes', { query }),
  noteBacklinks: (id: string) => invoke<Json[]>('note_backlinks', { id }),
  dailyNote: () => invoke<Json>('daily_note'),
  noteTags: () => invoke<Json[]>('note_tags'),

  listMemory: (query?: string) => invoke<Json[]>('list_memory', { query: query ?? null }),
  saveMemory: (text: string, kind?: string) => invoke<Json>('save_memory', { text, kind: kind ?? null }),
  deleteMemory: (id: string) => invoke<void>('delete_memory', { id }),

  listSessions: () => invoke<Json[]>('list_sessions'),
  newSession: () => invoke<Json>('new_session'),
  deleteSession: (id: string) => invoke<void>('delete_session', { id }),
  listMessages: (sessionId: string) => invoke<Json[]>('list_messages', { sessionId }),
  sendMessage: (sessionId: string, text: string, model?: string | null) =>
    invoke<Json>('send_message', { sessionId, text, model: model ?? null }),
  sendMessageMulti: (sessionId: string, text: string, targets: { preset: string; model?: string | null }[]) =>
    invoke<Json>('send_message_multi', { sessionId, text, targets }),
  organizeNotes: (text: string, preset?: string | null, model?: string | null) =>
    invoke<Json>('organize_notes', { text, preset: preset ?? null, model: model ?? null }),
  cancelChat: (sessionId: string) => invoke<boolean>('cancel_chat', { sessionId }),
  resolveApproval: (id: string, allow: boolean) => invoke<boolean>('resolve_approval', { id, allow }),
  harnessStartRun: (goal: string, root?: string) => invoke<Json>('harness_start_run', { goal, root: root ?? null }),
  harnessCancelRun: (runId: string) => invoke<boolean>('harness_cancel_run', { runId }),
  harnessResumeRun: (runId: string) => invoke<Json>('harness_resume_run', { runId }),
  harnessListRuns: () => invoke<Json>('harness_list_runs', { limit: null }),
  harnessRunDetail: (runId: string) => invoke<Json>('harness_run_detail', { runId }),
  agentStatus: () => invoke<Json>('agent_status'),

  systemInfo: () => invoke<Json>('system_info'),
  listProcesses: (contains?: string) => invoke<Json[]>('list_processes', { contains: contains ?? null }),
  listApps: (contains?: string) => invoke<Json[]>('list_apps', { contains: contains ?? null }),
  launchApp: (name: string) => invoke<Json>('launch_app', { name }),
  listWindows: () => invoke<Json[]>('list_windows'),
  captureScreen: () => invoke<Json>('capture_screen'),
  copyClipboard: (text: string) => invoke<boolean>('copy_clipboard', { text }),
  workspaceList: (path: string) => invoke<Json>('workspace_list', { path }),
  workspaceRead: (path: string) => invoke<Json>('workspace_read', { path }),

  listWorkflows: () => invoke<Json[]>('list_workflows'),
  workflowTemplates: () => invoke<Json[]>('workflow_templates'),
  saveWorkflow: (payload: Json) => invoke<Json>('save_workflow', payload),
  deleteWorkflow: (id: string) => invoke<void>('delete_workflow', { id }),
  runWorkflow: (id: string) => invoke<Json>('run_workflow', { id }),
  cancelWorkflowRun: (runId: string) => invoke<boolean>('cancel_workflow_run', { runId }),
  listWorkflowRuns: (workflowId?: string | null, limit = 40) =>
    invoke<Json[]>('list_workflow_runs', { workflowId: workflowId ?? null, limit }),

  listActivity: (query?: string, limit = 200, kind?: string) =>
    invoke<Json[]>('list_activity', { query: query ?? null, limit, kind: kind ?? null }),
  universalSearch: (query: string) => invoke<Json>('universal_search', { query }),

  getSettings: () => invoke<Json>('get_settings'),
  setSetting: (key: string, value: string) => invoke<void>('set_setting', { key, value }),
  setSecret: (name: string, value: string) => invoke<void>('set_secret', { name, value }),
  applyHotkey: (hotkey: string) => invoke<void>('apply_hotkey', { hotkey }),
  telegramStatus: () => invoke<Json>('telegram_status').catch(() => null),
  telegramPairStart: () => invoke<string>('telegram_pair_start'),
  telegramStart: () => invoke<void>('telegram_start'),
  telegramStop: () => invoke<void>('telegram_stop'),
  quickCapture: (text: string) => invoke<Json>('quick_capture', { text }),
  backupExport: () => invoke<Json>('backup_export'),
  backupRestore: (path: string) => invoke<Json>('backup_restore', { path }),

  gatewayStatus: () => invoke<Json>('gateway_status'),
  gatewayStart: () => invoke<Json>('gateway_start'),
  gatewayStop: () => invoke<Json>('gateway_stop'),
  gatewayRevoke: () => invoke<Json>('gateway_revoke'),

  providerPresets: () => invoke<Json[]>('provider_presets'),
  providerModels: () => invoke<Json>('provider_models'),
  tmList: (limit = 50) => invoke<Json[]>('tm_list', { limit }),
  tmCreate: (label: string, source = 'manual') => invoke<Json>('tm_create', { label, source }),
  tmRollback: (snapshotId: string) => invoke<number>('tm_rollback', { snapshotId }),
  memoryRemember: (layer: string, title: string, content: string, tags: string[] = [], importance = 5) =>
    invoke<Json>('memory_remember', { layer, title, content, tags, importance }),
  memoryRecall: (query: string, layer?: string, limit = 20) =>
    invoke<Json[]>('memory_recall', { query, layer: layer ?? null, limit }),
  memoryMetrics: () => invoke<Json>('memory_metrics'),
  nightUsageToday: () => invoke<Json>('night_usage_today'),
  graphAddAlias: (entityName: string, alias: string) =>
    invoke<Json>('graph_add_alias', { entityName, alias }),
  graphListAliases: () => invoke<[string, string][]>('graph_list_aliases'),
  nightProviders: () => invoke<Json[]>('night_providers'),
  nightEnqueue: (taskPrompt: string) => invoke<Json>('night_enqueue', { taskPrompt }),
  nightList: (limit = 50) => invoke<Json[]>('night_list', { limit }),
  freeApisCatalog: (category?: string, onlyKeyless = false) =>
    invoke<Json[]>('free_apis_catalog', { category: category ?? null, onlyKeyless }),
  mcpRegister: (name: string, transport: string, endpointOrCmd: string) =>
    invoke<Json>('mcp_register', { name, transport, endpointOrCmd }),
  mcpList: () => invoke<Json[]>('mcp_list'),
  proactiveSuggestions: (pendingTasks = 0) => invoke<Json[]>('proactive_suggestions', { pendingTasks }),
  worktreesList: (repoDir: string) => invoke<Json[]>('worktrees_list', { repoDir }),
  providerTest: (model?: string | null) => invoke<Json>('provider_test', { model: model ?? null }),
  controls: () => invoke<Json>('controls'),
  setControl: (key: 'relaunch' | 'tunnel' | 'gateway', value: boolean) =>
    invoke<Json>('set_control', { key, value }),

  skillsList: () => invoke<Json>('skills_list'),
  skillRead: (name: string) => invoke<Json>('skill_read', { name }),
  skillSave: (payload: Json) => invoke<Json>('skill_save', payload),
  skillDelete: (name: string) => invoke<void>('skill_delete', { name }),
  skillSearch: (query: string) => invoke<Json[]>('skill_search', { query }),
  subagentsHistory: (limit = 20) => invoke<Json[]>('subagents_history', { limit }),

  // Cerveau : cortex, graphe, routines, sens, rêve, boucle agent
  cortexBriefing: (kind: string, title: string) => invoke<Json>('cortex_briefing', { kind, title }),
  cortexLatest: (kind: string) => invoke<Json[]>('cortex_latest', { kind }),
  cortexCounts: () => invoke<Json>('cortex_counts'),
  graphEntities: () => invoke<Json[]>('graph_entities'),
  graphAddEntity: (name: string, kind: string, description: string) =>
    invoke<Json>('graph_add_entity', { name, kind, description }),
  graphAddRelation: (fromName: string, toName: string, relation: string) =>
    invoke<Json>('graph_add_relation', { fromName, toName, relation }),
  graphNeighbors: (entityName: string) => invoke<Json[]>('graph_neighbors', { entityName }),
  graphExtract: (text: string) => invoke<Json>('graph_extract', { text }),
  routinesList: (includeDone = false) => invoke<Json[]>('routines_list', { includeDone }),
  routinesCreate: (title: string, description: string, milestones: string[] = []) =>
    invoke<Json>('routines_create', { title, description, milestones }),
  routinesCheckin: (id: string, signal: string, progress?: number) =>
    invoke<Json>('routines_checkin', { id, signal, progress: progress ?? null }),
  routinesSetStatus: (id: string, status: string) => invoke<Json>('routines_set_status', { id, status }),
  senseRecord: (kind: string, value: number, unit: string) =>
    invoke<Json>('sense_record', { kind, value, unit }),
  senseLatest: () => invoke<Json[]>('sense_latest'),
  senseAddTrigger: (name: string, condition: string, action: string) =>
    invoke<Json>('sense_add_trigger', { name, condition, action }),
  senseTriggers: () => invoke<Json[]>('sense_triggers'),
  senseEvaluate: () => invoke<Json[]>('sense_evaluate'),
  dreamRun: (day: string) => invoke<Json>('dream_run', { day }),
  dreamJournal: () => invoke<Json[]>('dream_journal'),
  agentloopRun: (perception: string) => invoke<Json>('agentloop_run', { perception }),
  agentloopHistory: () => invoke<Json[]>('agentloop_history'),
  nightEngineStatus: () => invoke<Json>('night_engine_status'),
  // PowerLab équipe + ops (v2)
  teamPresets: () => invoke<Json>('team_presets'),
  teamRunStart: (goal: string, preset?: string | null, maxCalls?: number | null, sessionId?: string | null) =>
    invoke<Json>('team_run_start', { goal, preset: preset ?? null, maxCalls: maxCalls ?? null, sessionId: sessionId ?? null }),
  teamRunStatus: (runId: string) => invoke<Json>('team_run_status', { runId }),
  teamRunsList: (limit?: number) => invoke<Json[]>('team_runs_list', { limit: limit ?? null }),
  teamCancel: (runId: string) => invoke<boolean>('team_cancel', { runId }),
  verifierRun: (patch: string, full?: boolean) => invoke<Json>('verifier_run', { patch, full: full ?? null }),
  fanoutCompare: (prompt: string, presets?: string[] | null) => invoke<Json>('fanout_compare', { prompt, presets: presets ?? null }),
  dbIntegrity: () => invoke<Json>('db_integrity'),
  dbBackup: () => invoke<Json>('db_backup'),
  dbRepair: () => invoke<Json>('db_repair'),
  perfReport: () => invoke<Json>('perf_report'),
  memoryConsolidate: () => invoke<Json>('memory_consolidate'),
  memoryStats: () => invoke<Json>('memory_stats'),
  skillSeedStarters: () => invoke<Json>('skill_seed_starters'),
  skillTest: (name: string) => invoke<Json>('skill_test', { name }),
  nightSetWorkers: (workers: number) => invoke<Json>('night_set_workers', { workers }),
  nightCancelJob: (id: string) => invoke<Json>('night_cancel_job', { id }),
  nightSpawnChildren: (parentId: string, children: Json[]) => invoke<Json>('night_spawn_children', { parentId, children }),
  nightEngineStart: () => invoke<Json>('night_engine_start'),
  nightEngineStop: () => invoke<Json>('night_engine_stop'),
  nightQueue: (limit?: number) => invoke<Json[]>('night_queue', { limit: limit ?? null }),
  nightEnqueueV2: (title: string, kind: string, objective: string, priority?: number) =>
    invoke<Json>('night_enqueue_v2', { title, kind, objective, priority: priority ?? null }),
  nightCycle: () => invoke<Json>('night_cycle'),
  nightDecisions: (limit?: number) => invoke<Json[]>('night_decisions', { limit: limit ?? null }),
  nightReport: () => invoke<Json>('night_report'),
  nightSeed: () => invoke<Json>('night_seed'),
  nightRoles: () => invoke<Json>('night_roles'),
  nightRecover: () => invoke<Json>('night_recover'),
  nightIntegrate: (id: string) => invoke<Json>('night_integrate', { id }),
  nightConsolidate: () => invoke<Json>('night_consolidate'),
  nightSkillscan: (threshold?: number) => invoke<Json>('night_skillscan', { threshold: threshold ?? null }),
  nightDeleteJob: (id: string) => invoke<Json>('night_delete_job', { id }),
  nightProviderPool: () => invoke<Json>('night_provider_pool'),
  profileSeed: () => invoke<Json>('profile_seed'),
  profileList: () => invoke<Json[]>('profile_list'),
  profileDelete: (id: string) => invoke<Json>('profile_delete', { id }),
  computerDetails: () => invoke<Json>('computer_details'),
  forgeOverview: () => invoke<Json>('forge_overview'),
  forgeTree: (path: string) => invoke<Json>('forge_tree', { path }),
  forgeFile: (path: string) => invoke<Json>('forge_file', { path }),
  forgeCommits: (opts?: { q?: string; author?: string; branch?: string; limit?: number }) => invoke<Json>('forge_commits', { q: opts?.q ?? null, author: opts?.author ?? null, branch: opts?.branch ?? null, limit: opts?.limit ?? null }),
  forgeIssues: (state?: string) => invoke<Json[]>('forge_issues', { stateFilter: state ?? null }),
  forgeIssueCreate: (title: string, body: string, labels: string[] = [], criteria: string[] = []) => invoke<Json>('forge_issue_create', { title, body, labels, criteria }),
  forgeIssueClose: (id: string) => invoke<Json>('forge_issue_close', { id }),
  forgeIssueReopen: (id: string) => invoke<Json>('forge_issue_reopen', { id }),
  forgeIssueToJob: (id: string) => invoke<Json>('forge_issue_to_job', { id }),
  forgePrs: () => invoke<Json[]>('forge_prs'),
  forgePrsPage: (cursorNumber?: number | null, cursorId?: string | null, limit?: number) => invoke<Json>('forge_prs_page', { cursorNumber: cursorNumber ?? null, cursorId: cursorId ?? null, limit: limit ?? null }),
  globalSearch: (query: string) => invoke<Json>('global_search', { query }),
  exportMemory: () => invoke<Json>('export_memory'),
  exportGraph: () => invoke<Json>('export_graph'),
  forgePrMerge: (id: string) => invoke<Json>('forge_pr_merge', { id }),
  forgePrClose: (id: string) => invoke<Json>('forge_pr_close', { id }),
  forgeIssueCriterion: (id: string, index: number, done: boolean) => invoke<Json>('forge_issue_criterion', { id, index, done }),
  forgePrCi: (id: string) => invoke<Json>('forge_pr_ci', { id }),
  forgePrReject: (id: string, reason?: string) => invoke<Json>('forge_pr_reject', { id, reason: reason ?? null }),
  forgeCommitDetail: (hash: string) => invoke<Json>('forge_commit_detail', { hash }),
  forgeTags: () => invoke<Json[]>('forge_tags'),
  forgeTagCreate: (name: string, target?: string) => invoke<Json>('forge_tag_create', { name, target: target ?? null }),
  forgeTagDelete: (name: string) => invoke<Json>('forge_tag_delete', { name }),
  forgeBranches: () => invoke<Json[]>('forge_branches'),
  forgePrDiff: (id: string) => invoke<Json>('forge_pr_diff', { id }),
  forgePrRevert: (id: string) => invoke<Json>('forge_pr_revert', { id }),
  forgeWorktree: () => invoke<Json>('forge_worktree'),
  forgeWorktreeFileDiff: (path: string) => invoke<Json>('forge_worktree_file_diff', { path }),
  forgeFileBlame: (path: string) => invoke<Json>('forge_file_blame', { path }),
  forgeComments: (kind: string, id: string) => invoke<Json>('forge_comments', { kind, id }),
  forgeCommentAdd: (kind: string, id: string, body: string) => invoke<Json>('forge_comment_add', { kind, id, body }),
  forgePrReviews: (id: string) => invoke<Json>('forge_pr_reviews', { id }),
  forgeReviewAdd: (id: string, reviewState: string, body: string) => invoke<Json>('forge_review_add', { id, reviewState, body }),
  forgeQueue: () => invoke<Json>('forge_queue', {}),
  forgeQueueEnqueue: (id: string) => invoke<Json>('forge_queue_enqueue', { id }),
  forgeQueueRemove: (id: string) => invoke<Json>('forge_queue_remove', { id }),
  forgeQueueProcess: () => invoke<Json>('forge_queue_process', {}),
  forgeChangelog: (from?: string, to?: string) => invoke<Json>('forge_changelog', { from: from ?? null, to: to ?? null }),
  forgeBisect: (good: string, bad: string, command: string) => invoke<Json>('forge_bisect', { good, bad, command }),
  forgeRepoGraph: (limit?: number) => invoke<Json>('forge_repo_graph', { limit: limit ?? null }),
  graphExpand: (entityName: string, depth?: number) => invoke<Json>('graph_expand', { entityName, depth: depth ?? null }),
  graphPath: (a: string, b: string) => invoke<Json>('graph_path', { a, b }),

};

export function errorText(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error && typeof error === 'object' && 'message' in error) return String((error as { message: unknown }).message);
  return String(error);
}

export function onJarvisEvent(handler: (event: JarvisEvent) => void): Promise<UnlistenFn> {
  return listen<JarvisEvent>('jarvis://event', (event) => handler(event.payload));
}
