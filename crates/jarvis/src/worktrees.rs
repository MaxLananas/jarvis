//! #5 Multi-Agent Git Worktree Swarm manager.
//! Runs parallel agents in isolated git worktrees so they never step on each other's files.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeInfo {
    pub path: String,
    pub head: String,
    pub branch: String,
}

pub fn list_worktrees(repo_dir: &Path) -> Result<Vec<WorktreeInfo>, String> {
    let out = Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(repo_dir)
        .output()
        .map_err(|e| format!("git worktree list failed: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut items = Vec::new();
    let mut cur_path = String::new();
    let mut cur_head = String::new();
    let mut cur_branch = String::new();
    for line in text.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            if !cur_path.is_empty() {
                items.push(WorktreeInfo {
                    path: cur_path.clone(),
                    head: cur_head.clone(),
                    branch: cur_branch.clone(),
                });
            }
            cur_path = p.to_string();
            cur_head.clear();
            cur_branch.clear();
        } else if let Some(h) = line.strip_prefix("HEAD ") {
            cur_head = h.to_string();
        } else if let Some(b) = line.strip_prefix("branch ") {
            cur_branch = b.to_string();
        }
    }
    if !cur_path.is_empty() {
        items.push(WorktreeInfo {
            path: cur_path,
            head: cur_head,
            branch: cur_branch,
        });
    }
    Ok(items)
}

pub fn add_worktree(repo_dir: &Path, target_dir: &Path, branch: &str) -> Result<(), String> {
    let out = Command::new("git")
        .args(["worktree", "add", "-b", branch, &target_dir.to_string_lossy()])
        .current_dir(repo_dir)
        .output()
        .map_err(|e| format!("git worktree add failed: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }
    Ok(())
}

pub fn remove_worktree(repo_dir: &Path, target_dir: &Path) -> Result<(), String> {
    let out = Command::new("git")
        .args(["worktree", "remove", "--force", &target_dir.to_string_lossy()])
        .current_dir(repo_dir)
        .output()
        .map_err(|e| format!("git worktree remove failed: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }
    Ok(())
}
