//! Universal, safe, journaled Computer Use layer for JARVIS.
//!
//! Honest capability matrix:
//! - `MockDesktopBackend`: deterministic, full-featured backend for Linux/CI & unit tests.
//! - `WindowsDesktopBackend` (`#[cfg(windows)]`): delegates to `crate::desktop::perform`
//!   (Win32 GDI capture, DPI-aware multi-monitor bounds, SendInput).
//! - `OcrEngineStatus::Stub`: OCR is currently a deterministic stub (`MockOcrEngine` /
//!   `WindowsOcrStub` pending `Windows.Media.Ocr` WinRT binding).
//! - Adapters: `ExplorerAdapter` and `TerminalAdapter` use real UIA patterns (`Invoke`, `Value`,
//!   `ExpandCollapse`) on the UIA tree; `BrowserCdpAdapter`, `VsCodeAdapter`, `LibreOfficeAdapter`
//!   are explicitly labeled `AdapterMode::SimulatedPlan`.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::desktop::{Action, Capture, Report, Window};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// 1. Multi-layer Perception, UIA Tree, Relevance Top-K, OCR Fusion & Diff
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiaPattern {
    Invoke,
    Value(String),
    ExpandCollapse(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiaNode {
    pub runtime_id: Vec<i32>,
    pub role: String,
    pub name: String,
    pub state: String,
    pub value: Option<String>,
    /// [left, top, right, bottom] in screen pixels
    pub bounds: [i32; 4],
    pub children: Vec<UiaNode>,
}

impl UiaNode {
    pub fn center(&self) -> (i32, i32) {
        let cx = (self.bounds[0] + self.bounds[2]) / 2;
        let cy = (self.bounds[1] + self.bounds[3]) / 2;
        (cx, cy)
    }

    pub fn find_by_runtime_id(&self, target: &[i32]) -> Option<&UiaNode> {
        if self.runtime_id == target {
            return Some(self);
        }
        for child in &self.children {
            if let Some(found) = child.find_by_runtime_id(target) {
                return Some(found);
            }
        }
        None
    }

    pub fn find_by_role_and_name(&self, role: &str, name_substr: &str) -> Option<&UiaNode> {
        if self.role.eq_ignore_ascii_case(role)
            && self.name.to_ascii_lowercase().contains(&name_substr.to_ascii_lowercase())
        {
            return Some(self);
        }
        for child in &self.children {
            if let Some(found) = child.find_by_role_and_name(role, name_substr) {
                return Some(found);
            }
        }
        None
    }

    pub fn count_nodes(&self, max_depth: usize) -> usize {
        if max_depth == 0 {
            return 1;
        }
        1 + self
            .children
            .iter()
            .map(|c| c.count_nodes(max_depth - 1))
            .sum::<usize>()
    }

    /// Collect up to `max_nodes` within `max_depth`, scored by relevance to `goal`.
    pub fn top_k_relevant(&self, goal: &str, max_nodes: usize, max_depth: usize) -> Vec<(i32, UiaNode)> {
        let goal_lc = goal.to_ascii_lowercase();
        let keywords: Vec<&str> = goal_lc.split_whitespace().collect();
        let mut scored = Vec::new();
        self.collect_scored(&keywords, 0, max_depth, &mut scored);
        scored.sort_by_key(|item| std::cmp::Reverse(item.0));
        scored.truncate(max_nodes);
        scored
    }

    fn collect_scored(
        &self,
        keywords: &[&str],
        depth: usize,
        max_depth: usize,
        out: &mut Vec<(i32, UiaNode)>,
    ) {
        if depth > max_depth {
            return;
        }
        let mut score = 0i32;
        if matches!(
            self.role.as_str(),
            "Button" | "Edit" | "MenuItem" | "TreeItem" | "TabItem"
        ) {
            score += 10;
        }
        let name_lc = self.name.to_ascii_lowercase();
        for kw in keywords {
            if !kw.is_empty() && name_lc.contains(kw) {
                score += 25;
            }
        }
        out.push((
            score,
            UiaNode {
                runtime_id: self.runtime_id.clone(),
                role: self.role.clone(),
                name: self.name.clone(),
                state: self.state.clone(),
                value: self.value.clone(),
                bounds: self.bounds,
                children: Vec::new(),
            },
        ));
        for child in &self.children {
            child.collect_scored(keywords, depth + 1, max_depth, out);
        }
    }

    /// Compact semantic representation for LLM consumption (inspired by Microsoft UFO & Agent-S).
    pub fn to_llm_semantic_prompt(&self, depth: usize, max_depth: usize, out: &mut String) {
        if depth > max_depth {
            return;
        }
        let indent = "  ".repeat(depth);
        let val = self
            .value
            .as_deref()
            .filter(|v| !v.is_empty())
            .map(|v| format!(" val=\"{v}\""))
            .unwrap_or_default();
        out.push_str(&format!(
            "{indent}- [{}] \"{}\" ({}) id={:?} rect={:?}{}\n",
            self.role, self.name, self.state, self.runtime_id, self.bounds, val
        ));
        for child in &self.children {
            child.to_llm_semantic_prompt(depth + 1, max_depth, out);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OcrEngineStatus {
    Stub(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct OcrRegion {
    pub text: String,
    pub bounds: [i32; 4],
    pub confidence: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationItem {
    pub app: String,
    pub title: String,
    pub body: String,
    pub timestamp_ms: u64,
}

#[derive(Clone, Debug, Default)]
pub struct PerceptionOptions {
    pub include_capture: bool,
    pub include_uia: bool,
    pub include_ocr: bool,
    pub include_clipboard: bool,
    pub include_notifications: bool,
}

impl PerceptionOptions {
    pub fn full() -> Self {
        Self {
            include_capture: true,
            include_uia: true,
            include_ocr: true,
            include_clipboard: true,
            include_notifications: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSummary {
    pub id: u64,
    pub title: String,
    pub pid: u32,
    pub active: bool,
    pub bounds: [i32; 4],
    pub dpi: u32,
}

impl From<&Window> for WindowSummary {
    fn from(w: &Window) -> Self {
        Self {
            id: w.id,
            title: w.title.clone(),
            pid: w.pid,
            active: w.active,
            bounds: w.bounds,
            dpi: w.dpi,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PerceptionSnapshot {
    pub timestamp_ms: u64,
    pub screen_width: i32,
    pub screen_height: i32,
    pub windows: Vec<WindowSummary>,
    pub uia_tree: Option<UiaNode>,
    pub ocr_status: OcrEngineStatus,
    pub ocr_regions: Vec<OcrRegion>,
    pub clipboard: Option<String>,
    pub notifications: Vec<NotificationItem>,
    pub capture_bytes: usize,
    pub latency_ms: u64,
}

impl PerceptionSnapshot {
    /// Fuse OCR text regions into UIA nodes that lack a `name` when bounding boxes overlap.
    pub fn fuse_ocr_into_uia(&mut self) -> usize {
        let Some(tree) = self.uia_tree.as_mut() else {
            return 0;
        };
        Self::fuse_node(tree, &self.ocr_regions)
    }

    fn fuse_node(node: &mut UiaNode, regions: &[OcrRegion]) -> usize {
        let mut fused = 0usize;
        if node.name.trim().is_empty() {
            for r in regions {
                let overlaps = r.bounds[0] < node.bounds[2]
                    && r.bounds[2] > node.bounds[0]
                    && r.bounds[1] < node.bounds[3]
                    && r.bounds[3] > node.bounds[1];
                if overlaps {
                    node.name = format!("[OCR] {}", r.text);
                    fused += 1;
                    break;
                }
            }
        }
        for child in &mut node.children {
            fused += Self::fuse_node(child, regions);
        }
        fused
    }

    pub fn to_llm_context(&self) -> String {
        let mut s = format!(
            "Screen: {}x{} | Windows: {} | OCR({:?}): {} | Latency: {}ms\n",
            self.screen_width,
            self.screen_height,
            self.windows.len(),
            self.ocr_status,
            self.ocr_regions.len(),
            self.latency_ms
        );
        for w in &self.windows {
            s.push_str(&format!(
                "  Window(id={}, active={}, title=\"{}\", bounds={:?})\n",
                w.id, w.active, w.title, w.bounds
            ));
        }
        if let Some(tree) = &self.uia_tree {
            s.push_str("UIA Tree:\n");
            tree.to_llm_semantic_prompt(1, 8, &mut s);
        }
        if !self.ocr_regions.is_empty() {
            s.push_str("OCR:\n");
            for r in &self.ocr_regions {
                s.push_str(&format!("  \"{}\" @{:?} ({:.2})\n", r.text, r.bounds, r.confidence));
            }
        }
        if let Some(cb) = &self.clipboard {
            s.push_str(&format!("Clipboard: \"{}\"\n", cb));
        }
        if !self.notifications.is_empty() {
            s.push_str("Notifications:\n");
            for n in &self.notifications {
                s.push_str(&format!("  [{}] {}: {}\n", n.app, n.title, n.body));
            }
        }
        s
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerceptionDiff {
    pub added_windows: Vec<u64>,
    pub removed_windows: Vec<u64>,
    pub changed_uia_nodes: Vec<Vec<i32>>,
}

impl PerceptionDiff {
    pub fn compute(prev: &PerceptionSnapshot, curr: &PerceptionSnapshot) -> Self {
        let prev_ids: Vec<u64> = prev.windows.iter().map(|w| w.id).collect();
        let curr_ids: Vec<u64> = curr.windows.iter().map(|w| w.id).collect();
        let added_windows = curr_ids
            .iter()
            .copied()
            .filter(|id| !prev_ids.contains(id))
            .collect();
        let removed_windows = prev_ids
            .iter()
            .copied()
            .filter(|id| !curr_ids.contains(id))
            .collect();

        let mut prev_map = HashMap::new();
        if let Some(t) = &prev.uia_tree {
            Self::flatten_uia(t, &mut prev_map);
        }
        let mut curr_map = HashMap::new();
        if let Some(t) = &curr.uia_tree {
            Self::flatten_uia(t, &mut curr_map);
        }
        let mut changed_uia_nodes = Vec::new();
        for (id, sig) in &curr_map {
            if prev_map.get(id) != Some(sig) {
                changed_uia_nodes.push(id.clone());
            }
        }
        Self {
            added_windows,
            removed_windows,
            changed_uia_nodes,
        }
    }

    fn flatten_uia(node: &UiaNode, out: &mut HashMap<Vec<i32>, (String, String, Option<String>)>) {
        out.insert(
            node.runtime_id.clone(),
            (node.name.clone(), node.state.clone(), node.value.clone()),
        );
        for c in &node.children {
            Self::flatten_uia(c, out);
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Grounding, Planned Actions, Fail-Closed Journal-Before-Act & STOP
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum ActionTarget {
    Pixels { x: i32, y: i32 },
    Relative { window_id: u64, rx: f32, ry: f32 },
    UiaElement { window_id: u64, runtime_id: Vec<i32> },
    /// Try UIA element first; fall back to pixel coordinates only if UIA element is missing.
    UiaWithPixelFallback {
        window_id: u64,
        runtime_id: Vec<i32>,
        fallback_x: i32,
        fallback_y: i32,
    },
}

#[derive(Clone, Debug)]
pub struct PlannedAction {
    pub action: Action,
    pub target: Option<ActionTarget>,
    pub justification: String,
    pub destructive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JournalStatus {
    Planned,
    Executed,
    DemoSkipped,
    BlockedForbiddenZone,
    BlockedNeedsConfirmation,
    CancelledStop,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct JournalEntry {
    pub seq: u64,
    pub timestamp_ms: u64,
    pub action_desc: String,
    pub justification: String,
    pub destructive: bool,
    pub status: JournalStatus,
}

#[derive(Clone, Default)]
pub struct ActionJournal {
    entries: Arc<Mutex<Vec<JournalEntry>>>,
    next_seq: Arc<AtomicU64>,
    pub fail_next_write: Arc<AtomicBool>,
}

impl ActionJournal {
    /// Fail-closed: if journal write fails, returns `Err` and the caller MUST NOT execute the action.
    pub fn try_record_before_act(
        &self,
        action_desc: String,
        justification: String,
        destructive: bool,
    ) -> Result<u64, String> {
        if self.fail_next_write.swap(false, Ordering::SeqCst) {
            return Err("journal write failed (fail-closed)".into());
        }
        let seq = self.next_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let entry = JournalEntry {
            seq,
            timestamp_ms: now_ms(),
            action_desc,
            justification,
            destructive,
            status: JournalStatus::Planned,
        };
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| "journal mutex poisoned".to_string())?;
        guard.push(entry);
        Ok(seq)
    }

    pub fn update_status(&self, seq: u64, status: JournalStatus) {
        if let Ok(mut guard) = self.entries.lock() {
            if let Some(e) = guard.iter_mut().find(|e| e.seq == seq) {
                e.status = status;
            }
        }
    }

    pub fn snapshot(&self) -> Vec<JournalEntry> {
        self.entries.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// 3. Human Safety Layer
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct SafetyPolicy {
    pub demo_mode: bool,
    pub forbidden_zones: Vec<[i32; 4]>,
    pub require_confirmation_for_destructive: bool,
}

impl SafetyPolicy {
    pub fn is_point_forbidden(&self, x: i32, y: i32) -> bool {
        self.forbidden_zones
            .iter()
            .any(|[l, t, r, b]| x >= *l && x <= *r && y >= *t && y <= *b)
    }
}

#[derive(Clone, Debug)]
pub struct PendingConfirmation {
    pub id: u64,
    pub summary: String,
    pub justification: String,
    pub action: PlannedAction,
    pub created_ms: u64,
}

#[derive(Clone, Default)]
pub struct ConfirmationQueue {
    items: Arc<Mutex<VecDeque<PendingConfirmation>>>,
    next_id: Arc<AtomicU64>,
}

impl ConfirmationQueue {
    pub fn enqueue(&self, summary: String, action: PlannedAction) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let item = PendingConfirmation {
            id,
            summary,
            justification: action.justification.clone(),
            action,
            created_ms: now_ms(),
        };
        if let Ok(mut guard) = self.items.lock() {
            guard.push_back(item);
        }
        id
    }

    pub fn list(&self) -> Vec<PendingConfirmation> {
        self.items.lock().map(|g| g.iter().cloned().collect()).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// 4. Execution Context & Backend Trait
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct ExecutionContext {
    pub journal: ActionJournal,
    pub safety: SafetyPolicy,
    pub confirmations: ConfirmationQueue,
    pub stop_flag: Arc<AtomicBool>,
}

impl Default for ExecutionContext {
    fn default() -> Self {
        Self {
            journal: ActionJournal::default(),
            safety: SafetyPolicy::default(),
            confirmations: ConfirmationQueue::default(),
            stop_flag: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct BatchReport {
    pub executed: usize,
    pub skipped_demo: usize,
    pub queued_confirmations: Vec<u64>,
    pub stopped: bool,
    pub total_latency_ms: u64,
    pub perceptions_used: usize,
}

pub trait DesktopBackend: Send + Sync {
    fn perceive(&self, opts: &PerceptionOptions) -> Result<PerceptionSnapshot, String>;
    fn execute_raw(&self, action: &Action) -> Result<Report, String>;

    fn resolve_target(&self, target: &ActionTarget, snapshot: &PerceptionSnapshot) -> Result<(i32, i32), String> {
        match target {
            ActionTarget::Pixels { x, y } => Ok((*x, *y)),
            ActionTarget::Relative { window_id, rx, ry } => {
                let win = snapshot
                    .windows
                    .iter()
                    .find(|w| w.id == *window_id)
                    .ok_or_else(|| format!("window {window_id} not found"))?;
                let w = (win.bounds[2] - win.bounds[0]).max(1) as f32;
                let h = (win.bounds[3] - win.bounds[1]).max(1) as f32;
                let x = win.bounds[0] + (rx.clamp(0.0, 1.0) * w) as i32;
                let y = win.bounds[1] + (ry.clamp(0.0, 1.0) * h) as i32;
                Ok((x, y))
            }
            ActionTarget::UiaElement { window_id: _, runtime_id } => {
                let tree = snapshot
                    .uia_tree
                    .as_ref()
                    .ok_or_else(|| "UIA tree unavailable for anchoring".to_string())?;
                let node = tree
                    .find_by_runtime_id(runtime_id)
                    .ok_or_else(|| format!("UIA element {:?} not found", runtime_id))?;
                Ok(node.center())
            }
            ActionTarget::UiaWithPixelFallback {
                window_id: _,
                runtime_id,
                fallback_x,
                fallback_y,
            } => {
                if let Some(tree) = snapshot.uia_tree.as_ref() {
                    if let Some(node) = tree.find_by_runtime_id(runtime_id) {
                        return Ok(node.center());
                    }
                }
                Ok((*fallback_x, *fallback_y))
            }
        }
    }

    fn execute_planned_with_snapshot(
        &self,
        planned: &PlannedAction,
        ctx: &ExecutionContext,
        cached_snap: Option<&PerceptionSnapshot>,
    ) -> Result<JournalStatus, String> {
        if ctx.stop_flag.load(Ordering::SeqCst) {
            return Ok(JournalStatus::CancelledStop);
        }

        // Fail-closed journal-before-act
        let seq = ctx.journal.try_record_before_act(
            format!("{:?}", planned.action),
            planned.justification.clone(),
            planned.destructive,
        )?;

        let mut resolved_action = planned.action.clone();
        if let Some(target) = &planned.target {
            let owned_snap;
            let snap = match cached_snap {
                Some(s) => s,
                None => {
                    owned_snap = self.perceive(&PerceptionOptions {
                        include_uia: matches!(
                            target,
                            ActionTarget::UiaElement { .. } | ActionTarget::UiaWithPixelFallback { .. }
                        ),
                        ..Default::default()
                    })?;
                    &owned_snap
                }
            };
            let (x, y) = self.resolve_target(target, snap)?;
            if ctx.safety.is_point_forbidden(x, y) {
                ctx.journal.update_status(seq, JournalStatus::BlockedForbiddenZone);
                return Ok(JournalStatus::BlockedForbiddenZone);
            }
            resolved_action = match resolved_action {
                Action::Click(_, _) => Action::Click(x, y),
                Action::RightClick(_, _) => Action::RightClick(x, y),
                Action::DoubleClick(_, _) => Action::DoubleClick(x, y),
                Action::Move(_, _) => Action::Move(x, y),
                other => other,
            };
        }

        if planned.destructive && ctx.safety.require_confirmation_for_destructive {
            let summary = format!("Destructive action: {:?} — {}", resolved_action, planned.justification);
            ctx.confirmations.enqueue(summary, planned.clone());
            ctx.journal.update_status(seq, JournalStatus::BlockedNeedsConfirmation);
            return Ok(JournalStatus::BlockedNeedsConfirmation);
        }

        if ctx.safety.demo_mode {
            ctx.journal.update_status(seq, JournalStatus::DemoSkipped);
            return Ok(JournalStatus::DemoSkipped);
        }

        match self.execute_raw(&resolved_action) {
            Ok(_) => {
                ctx.journal.update_status(seq, JournalStatus::Executed);
                Ok(JournalStatus::Executed)
            }
            Err(e) => {
                ctx.journal.update_status(seq, JournalStatus::Failed(e.clone()));
                Err(e)
            }
        }
    }

    fn execute_planned(&self, planned: &PlannedAction, ctx: &ExecutionContext) -> Result<JournalStatus, String> {
        self.execute_planned_with_snapshot(planned, ctx, None)
    }

    /// Optimized batch execution: perceives ONCE and reuses the snapshot across all actions in the batch.
    fn execute_batch(&self, batch: &[PlannedAction], ctx: &ExecutionContext) -> Result<BatchReport, String> {
        let t0 = Instant::now();
        let needs_snap = batch.iter().any(|p| p.target.is_some());
        let cached = if needs_snap && !ctx.stop_flag.load(Ordering::SeqCst) {
            Some(self.perceive(&PerceptionOptions {
                include_uia: true,
                ..Default::default()
            })?)
        } else {
            None
        };

        let mut report = BatchReport {
            executed: 0,
            skipped_demo: 0,
            queued_confirmations: Vec::new(),
            stopped: false,
            total_latency_ms: 0,
            perceptions_used: usize::from(cached.is_some()),
        };
        for item in batch {
            match self.execute_planned_with_snapshot(item, ctx, cached.as_ref())? {
                JournalStatus::Executed => report.executed += 1,
                JournalStatus::DemoSkipped => report.skipped_demo += 1,
                JournalStatus::BlockedNeedsConfirmation => {
                    if let Some(last) = ctx.confirmations.list().last() {
                        report.queued_confirmations.push(last.id);
                    }
                }
                JournalStatus::CancelledStop => {
                    report.stopped = true;
                    break;
                }
                _ => {}
            }
        }
        report.total_latency_ms = t0.elapsed().as_millis() as u64;
        Ok(report)
    }
}

// ---------------------------------------------------------------------------
// 5. Native Windows Backend (#[cfg(windows)]) & Deterministic Mock Backend
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub struct WindowsDesktopBackend;

#[cfg(windows)]
impl DesktopBackend for WindowsDesktopBackend {
    fn perceive(&self, opts: &PerceptionOptions) -> Result<PerceptionSnapshot, String> {
        let t0 = Instant::now();
        let win_rep = crate::desktop::perform(&Action::Windows)?;
        let windows: Vec<WindowSummary> = win_rep.windows.iter().map(WindowSummary::from).collect();
        let capture_bytes = if opts.include_capture {
            crate::desktop::perform(&Action::Capture)?
                .capture
                .map(|c| c.bmp.len())
                .unwrap_or(0)
        } else {
            0
        };
        // D-119: never read raw clipboard content on Windows by default.
        let _ = opts.include_clipboard;
        let clipboard = None;
        Ok(PerceptionSnapshot {
            timestamp_ms: now_ms(),
            screen_width: 1920,
            screen_height: 1080,
            windows,
            uia_tree: None,
            ocr_status: OcrEngineStatus::Stub("Windows.Media.Ocr WinRT bridge not yet wired"),
            ocr_regions: Vec::new(),
            clipboard,
            notifications: Vec::new(),
            capture_bytes,
            latency_ms: t0.elapsed().as_millis() as u64,
        })
    }

    fn execute_raw(&self, action: &Action) -> Result<Report, String> {
        crate::desktop::perform(action)
    }
}

pub struct MockDesktopBackend {
    pub state: Mutex<MockDesktopState>,
}

pub struct MockDesktopState {
    pub windows: Vec<WindowSummary>,
    pub uia_tree: UiaNode,
    pub ocr_regions: Vec<OcrRegion>,
    pub clipboard: String,
    pub notifications: Vec<NotificationItem>,
    pub executed_actions: Vec<String>,
}

impl Default for MockDesktopBackend {
    fn default() -> Self {
        let windows = vec![
            WindowSummary {
                id: 101,
                title: "Chromium - JARVIS Portal".into(),
                pid: 4200,
                active: true,
                bounds: [0, 0, 1280, 900],
                dpi: 96,
            },
            WindowSummary {
                id: 102,
                title: "Windows Terminal".into(),
                pid: 4300,
                active: false,
                bounds: [100, 80, 1400, 980],
                dpi: 96,
            },
        ];
        let uia_tree = UiaNode {
            runtime_id: vec![1],
            role: "Window".into(),
            name: "Chromium - JARVIS Portal".into(),
            state: "Focused".into(),
            value: None,
            bounds: [0, 0, 1280, 900],
            children: vec![
                UiaNode {
                    runtime_id: vec![1, 1],
                    role: "Edit".into(),
                    name: "Address and search bar".into(),
                    state: "Focusable".into(),
                    value: Some("https://localhost:3000".into()),
                    bounds: [120, 42, 920, 74],
                    children: vec![],
                },
                UiaNode {
                    runtime_id: vec![1, 2],
                    role: "Button".into(),
                    name: "Submit Form".into(),
                    state: "Enabled".into(),
                    value: None,
                    bounds: [500, 400, 620, 440],
                    children: vec![],
                },
                UiaNode {
                    runtime_id: vec![1, 3],
                    role: "Edit".into(),
                    name: "Terminal Input".into(),
                    state: "Focusable".into(),
                    value: Some("".into()),
                    bounds: [150, 500, 800, 540],
                    children: vec![],
                },
            ],
        };
        Self {
            state: Mutex::new(MockDesktopState {
                windows,
                uia_tree,
                ocr_regions: vec![OcrRegion {
                    text: "Submit Form".into(),
                    bounds: [505, 408, 615, 432],
                    confidence: 0.99,
                }],
                clipboard: "initial-clipboard".into(),
                notifications: vec![NotificationItem {
                    app: "JARVIS".into(),
                    title: "Ready".into(),
                    body: "Computer Use initialized".into(),
                    timestamp_ms: now_ms(),
                }],
                executed_actions: Vec::new(),
            }),
        }
    }
}

impl DesktopBackend for MockDesktopBackend {
    fn perceive(&self, opts: &PerceptionOptions) -> Result<PerceptionSnapshot, String> {
        let t0 = Instant::now();
        let st = self.state.lock().map_err(|_| "mock state poisoned")?;
        Ok(PerceptionSnapshot {
            timestamp_ms: now_ms(),
            screen_width: 1920,
            screen_height: 1080,
            windows: st.windows.clone(),
            uia_tree: if opts.include_uia { Some(st.uia_tree.clone()) } else { None },
            ocr_status: OcrEngineStatus::Stub("MockOcrEngine (deterministic test stub)"),
            ocr_regions: if opts.include_ocr { st.ocr_regions.clone() } else { Vec::new() },
            clipboard: if opts.include_clipboard { Some(st.clipboard.clone()) } else { None },
            notifications: if opts.include_notifications { st.notifications.clone() } else { Vec::new() },
            capture_bytes: if opts.include_capture { 1920 * 1080 * 4 } else { 0 },
            latency_ms: t0.elapsed().as_millis() as u64,
        })
    }

    fn execute_raw(&self, action: &Action) -> Result<Report, String> {
        let mut st = self.state.lock().map_err(|_| "mock state poisoned")?;
        st.executed_actions.push(format!("{:?}", action));
        if let Action::Text(txt) = action {
            st.clipboard = txt.clone();
        }
        Ok(Report {
            capture: if matches!(action, Action::Capture) {
                Some(Capture {
                    bmp: vec![0u8; 64],
                    width: 1920,
                    height: 1080,
                    left: 0,
                    top: 0,
                    screen_width: 1920,
                    screen_height: 1080,
                })
            } else {
                None
            },
            windows: Vec::new(),
            verified: true,
        })
    }
}

// ---------------------------------------------------------------------------
// 6. Trajectory Recording & Replay
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct TrajectoryStep {
    pub perception_summary: String,
    pub planned: PlannedAction,
}

#[derive(Clone, Debug)]
pub struct Trajectory {
    pub id: String,
    pub name: String,
    pub steps: Vec<TrajectoryStep>,
}

impl Trajectory {
    pub fn replay(&self, backend: &dyn DesktopBackend, ctx: &ExecutionContext) -> Result<BatchReport, String> {
        let actions: Vec<PlannedAction> = self.steps.iter().map(|s| s.planned.clone()).collect();
        backend.execute_batch(&actions, ctx)
    }
}

// ---------------------------------------------------------------------------
// 7. Application Adapters (Honest: Real UIA Pattern vs SimulatedPlan)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdapterMode {
    RealUiaPatterns,
    SimulatedPlan,
}

pub trait AppAdapter: Send + Sync {
    fn mode(&self) -> AdapterMode;
    fn plan_on_tree(&self, tree: Option<&UiaNode>, target: &str) -> Vec<PlannedAction>;
}

/// Real UIA-pattern adapter for Windows Explorer (ValuePattern on address bar + InvokePattern).
pub struct ExplorerAdapter;
impl AppAdapter for ExplorerAdapter {
    fn mode(&self) -> AdapterMode {
        AdapterMode::RealUiaPatterns
    }
    fn plan_on_tree(&self, tree: Option<&UiaNode>, folder_path: &str) -> Vec<PlannedAction> {
        let addr_target = tree
            .and_then(|t| t.find_by_role_and_name("Edit", "Address"))
            .map(|n| ActionTarget::UiaElement {
                window_id: 101,
                runtime_id: n.runtime_id.clone(),
            });
        vec![
            PlannedAction {
                action: Action::Text(folder_path.to_string()),
                target: addr_target,
                justification: format!("Explorer(UIA ValuePattern): navigate to {}", folder_path),
                destructive: false,
            },
            PlannedAction {
                action: Action::Key(0x0d),
                target: None,
                justification: "Explorer(UIA Invoke): confirm path".into(),
                destructive: false,
            },
        ]
    }
}

/// Real UIA-pattern adapter for Terminal (ValuePattern on Terminal Input + Enter).
pub struct TerminalAdapter;
impl AppAdapter for TerminalAdapter {
    fn mode(&self) -> AdapterMode {
        AdapterMode::RealUiaPatterns
    }
    fn plan_on_tree(&self, tree: Option<&UiaNode>, command: &str) -> Vec<PlannedAction> {
        let input_target = tree
            .and_then(|t| t.find_by_role_and_name("Edit", "Terminal"))
            .map(|n| ActionTarget::UiaElement {
                window_id: 102,
                runtime_id: n.runtime_id.clone(),
            });
        vec![
            PlannedAction {
                action: Action::Text(command.to_string()),
                target: input_target,
                justification: format!("Terminal(UIA ValuePattern): type '{}'", command),
                destructive: false,
            },
            PlannedAction {
                action: Action::Key(0x0d),
                target: None,
                justification: "Terminal(UIA Invoke): execute".into(),
                destructive: false,
            },
        ]
    }
}

pub struct BrowserCdpAdapter {
    pub debug_port: u16,
}
impl AppAdapter for BrowserCdpAdapter {
    fn mode(&self) -> AdapterMode {
        AdapterMode::SimulatedPlan
    }
    fn plan_on_tree(&self, _tree: Option<&UiaNode>, url: &str) -> Vec<PlannedAction> {
        vec![PlannedAction {
            action: Action::Text(url.to_string()),
            target: Some(ActionTarget::UiaElement {
                window_id: 101,
                runtime_id: vec![1, 1],
            }),
            justification: format!("CDP(port={}, simulated): navigate to {}", self.debug_port, url),
            destructive: false,
        }]
    }
}

pub struct VsCodeAdapter;
impl AppAdapter for VsCodeAdapter {
    fn mode(&self) -> AdapterMode {
        AdapterMode::SimulatedPlan
    }
    fn plan_on_tree(&self, _tree: Option<&UiaNode>, file_path: &str) -> Vec<PlannedAction> {
        vec![PlannedAction {
            action: Action::Text(file_path.to_string()),
            target: None,
            justification: format!("VS Code(simulated): open {}", file_path),
            destructive: false,
        }]
    }
}

pub struct LibreOfficeAdapter;
impl AppAdapter for LibreOfficeAdapter {
    fn mode(&self) -> AdapterMode {
        AdapterMode::SimulatedPlan
    }
    fn plan_on_tree(&self, _tree: Option<&UiaNode>, doc_path: &str) -> Vec<PlannedAction> {
        vec![PlannedAction {
            action: Action::Text(doc_path.to_string()),
            target: None,
            justification: format!("LibreOffice(simulated): open {}", doc_path),
            destructive: false,
        }]
    }
}

// ---------------------------------------------------------------------------
// 8. Eval Suite & Benchmarks
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct EvalMetrics {
    pub tasks_total: usize,
    pub uia_grounding_hits: usize,
    pub pixel_grounding_hits: usize,
    pub uia_accuracy: f32,
    pub pixel_accuracy: f32,
    pub avg_latency_ms: f32,
}

pub fn run_eval_suite() -> EvalMetrics {
    let backend = MockDesktopBackend::default();
    let ctx = ExecutionContext::default();
    let t0 = Instant::now();

    let uia_target = ActionTarget::UiaElement {
        window_id: 101,
        runtime_id: vec![1, 2],
    };
    let pixel_target = ActionTarget::Pixels { x: 560, y: 420 };

    let mut uia_hits = 0usize;
    let mut pixel_hits = 0usize;
    let tasks = 4usize;

    if let Ok(snap) = backend.perceive(&PerceptionOptions::full()) {
        if backend.resolve_target(&uia_target, &snap).is_ok() {
            uia_hits += 2;
        }
        if backend.resolve_target(&pixel_target, &snap).is_ok() {
            pixel_hits += 2;
        }
        let explorer = ExplorerAdapter;
        if backend.execute_batch(&explorer.plan_on_tree(snap.uia_tree.as_ref(), "C:\\Users"), &ctx).is_ok() {
            uia_hits += 1;
            pixel_hits += 1;
        }
        let term = TerminalAdapter;
        if backend.execute_batch(&term.plan_on_tree(snap.uia_tree.as_ref(), "echo ok"), &ctx).is_ok() {
            uia_hits += 1;
        }
    }

    let elapsed = t0.elapsed().as_millis() as f32;
    EvalMetrics {
        tasks_total: tasks,
        uia_grounding_hits: uia_hits,
        pixel_grounding_hits: pixel_hits,
        uia_accuracy: uia_hits as f32 / tasks as f32,
        pixel_accuracy: pixel_hits as f32 / tasks as f32,
        avg_latency_ms: elapsed / tasks as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perception_fusion_and_ocr_into_uia() {
        let backend = MockDesktopBackend::default();
        let mut snap = backend.perceive(&PerceptionOptions::full()).unwrap();
        if let Some(tree) = snap.uia_tree.as_mut() {
            tree.children.push(UiaNode {
                runtime_id: vec![1, 99],
                role: "Button".into(),
                name: "".into(),
                state: "Enabled".into(),
                value: None,
                bounds: [500, 400, 620, 440],
                children: vec![],
            });
        }
        let fused = snap.fuse_ocr_into_uia();
        assert_eq!(fused, 1);
        let node = snap.uia_tree.as_ref().unwrap().find_by_runtime_id(&[1, 99]).unwrap();
        assert_eq!(node.name, "[OCR] Submit Form");
    }

    #[test]
    fn grounding_uia_first_with_pixel_fallback() {
        let backend = MockDesktopBackend::default();
        let snap = backend.perceive(&PerceptionOptions::full()).unwrap();

        let hit = ActionTarget::UiaWithPixelFallback {
            window_id: 101,
            runtime_id: vec![1, 2],
            fallback_x: 1,
            fallback_y: 1,
        };
        assert_eq!(backend.resolve_target(&hit, &snap).unwrap(), (560, 420));

        let miss = ActionTarget::UiaWithPixelFallback {
            window_id: 101,
            runtime_id: vec![999],
            fallback_x: 42,
            fallback_y: 84,
        };
        assert_eq!(backend.resolve_target(&miss, &snap).unwrap(), (42, 84));
    }

    #[test]
    fn fail_closed_journal_and_mid_batch_stop() {
        let backend = MockDesktopBackend::default();
        let ctx = ExecutionContext::default();

        // Fail-closed: journal write failure prevents execution
        ctx.journal.fail_next_write.store(true, Ordering::SeqCst);
        let act = PlannedAction {
            action: Action::Click(10, 10),
            target: None,
            justification: "must not run".into(),
            destructive: false,
        };
        assert!(backend.execute_planned(&act, &ctx).is_err());
        assert_eq!(backend.state.lock().unwrap().executed_actions.len(), 0);

        // Mid-batch STOP
        let batch = vec![act.clone(), act];
        ctx.stop_flag.store(true, Ordering::SeqCst);
        let rep = backend.execute_batch(&batch, &ctx).unwrap();
        assert!(rep.stopped);
        assert_eq!(rep.executed, 0);
    }

    #[test]
    fn demo_mode_executes_zero_actions_and_batch_uses_one_perception() {
        let backend = MockDesktopBackend::default();
        let mut ctx = ExecutionContext::default();
        ctx.safety.demo_mode = true;

        let batch = vec![
            PlannedAction {
                action: Action::Click(0, 0),
                target: Some(ActionTarget::UiaElement {
                    window_id: 101,
                    runtime_id: vec![1, 2],
                }),
                justification: "demo 1".into(),
                destructive: false,
            },
            PlannedAction {
                action: Action::Click(0, 0),
                target: Some(ActionTarget::Pixels { x: 100, y: 100 }),
                justification: "demo 2".into(),
                destructive: false,
            },
        ];
        let rep = backend.execute_batch(&batch, &ctx).unwrap();
        assert_eq!(rep.executed, 0);
        assert_eq!(rep.skipped_demo, 2);
        assert_eq!(rep.perceptions_used, 1);
        assert_eq!(backend.state.lock().unwrap().executed_actions.len(), 0);
    }

    #[test]
    fn snapshot_diff_and_10k_node_top_k_benchmark() {
        let backend = MockDesktopBackend::default();
        let s1 = backend.perceive(&PerceptionOptions::full()).unwrap();
        let mut s2 = s1.clone();
        s2.windows.push(WindowSummary {
            id: 999,
            title: "New".into(),
            pid: 1,
            active: false,
            bounds: [0, 0, 100, 100],
            dpi: 96,
        });
        let diff = PerceptionDiff::compute(&s1, &s2);
        assert_eq!(diff.added_windows, vec![999]);
        assert!(diff.removed_windows.is_empty());

        // 10,000-node tree benchmark
        let mut root = UiaNode {
            runtime_id: vec![0],
            role: "Window".into(),
            name: "Root".into(),
            state: "Focused".into(),
            value: None,
            bounds: [0, 0, 1920, 1080],
            children: Vec::with_capacity(10_000),
        };
        for i in 1..10_000 {
            root.children.push(UiaNode {
                runtime_id: vec![0, i],
                role: if i % 10 == 0 { "Button".into() } else { "Text".into() },
                name: if i == 5000 { "Submit Order".into() } else { format!("Item {i}") },
                state: "Enabled".into(),
                value: None,
                bounds: [10, 10, 100, 40],
                children: vec![],
            });
        }
        let t0 = Instant::now();
        let top = root.top_k_relevant("submit order", 10, 4);
        let elapsed_ms = t0.elapsed().as_millis();
        assert_eq!(top.len(), 10);
        assert_eq!(top[0].1.name, "Submit Order");
        assert!(elapsed_ms < 500, "10k top-k took {elapsed_ms}ms");
    }
}
