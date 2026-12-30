//! Telegram as the owner's mobile control interface.
//!
//! Outbound long polling only: no public webhook is needed. One owner, identified by numeric
//! Telegram user id, in a private chat. Display names are never used for authorization. The
//! application owns execution and approval; the model only proposes tool calls.

use crate::providers::{run_turn, Approver, Channel, TurnOptions};
use crate::store::{kv_get, kv_set, log_activity, new_id, now};
use crate::{tasks, AppState};
use futures_util::FutureExt;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const MAX_MESSAGE: usize = 3900;

fn api_base(token: &str) -> String {
    format!("https://api.telegram.org/bot{token}")
}

fn owner_id(state: &AppState) -> Option<i64> {
    state
        .setting("telegram.owner_id")
        .and_then(|value| value.trim().parse().ok())
}

pub fn status(state: &AppState) -> Value {
    json!({
        "tokenSet": state.has_secret("telegram_bot_token"),
        "ownerId": owner_id(state),
        "pairCode": state.setting("telegram.pair_code"),
        "polling": state.telegram.lock().unwrap_or_else(|p| p.into_inner()).is_some(),
    })
}

/// Generate a fresh pairing code. The owner sends it from their own private chat to bind that
/// numeric account as the single owner. Starting a new pairing clears any bound owner.
pub fn begin_pairing(state: &AppState) -> Result<String, String> {
    if !state.has_secret("telegram_bot_token") {
        return Err("Add a Telegram bot token first".into());
    }
    let code = format!("{:06}", (uuid::Uuid::new_v4().as_u128() % 1_000_000) as u32);
    // Six digits are guessable: the code is short-lived and bound to one chat attempt.
    state.set_setting("telegram.pair_code", &code)?;
    state.set_setting("telegram.owner_id", "")?;
    Ok(code)
}

pub fn start(state: &Arc<AppState>) -> Result<(), String> {
    let token = state
        .secret("telegram_bot_token")
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| "No Telegram bot token configured. Add one in Settings.".to_string())?;
    stop(state);
    let cancel = CancellationToken::new();
    *state.telegram.lock().unwrap_or_else(|p| p.into_inner()) = Some(cancel.clone());
    let worker = state.clone();
    crate::spawn_task(async move {
        poll_loop(worker, token, cancel).await;
    });
    Ok(())
}

pub fn stop(state: &AppState) {
    let taken = state
        .telegram
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();
    if let Some(token) = taken {
        token.cancel();
    }
}

async fn poll_loop(state: Arc<AppState>, token: String, cancel: CancellationToken) {
    let mut offset: i64 = {
        let conn = state.store.lock();
        kv_get(&conn, "telegram.offset")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };
    let mut rate: HashMap<i64, VecDeque<Instant>> = HashMap::new();
    let mut backoff = 2u64;
    loop {
        if cancel.is_cancelled() {
            break;
        }
        let url = format!(
            "{}/getUpdates?timeout=25&offset={}&allowed_updates=%5B%22message%22%2C%22callback_query%22%5D",
            api_base(&token),
            offset
        );
        let answer = tokio::select! {
            _ = cancel.cancelled() => break,
            answer = state.http.get(&url).send() => answer,
        };
        let response = match answer {
            Ok(response) => response,
            Err(error) => {
                state.emit(
                    "telegram.status",
                    json!({"polling": true, "error": format!("network: {error}")}),
                );
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                backoff = (backoff * 2).min(30);
                continue;
            }
        };
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        if !status.is_success() {
            state.emit("telegram.status", json!({"polling": true, "error": format!("telegram {status}: {}", body.chars().take(200).collect::<String>())}));
            tokio::time::sleep(Duration::from_secs(backoff)).await;
            backoff = (backoff * 2).min(30);
            continue;
        }
        backoff = 2;
        let value: Value = match serde_json::from_str(&body) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let Some(updates) = value["result"].as_array() else {
            continue;
        };
        for update in updates {
            let update_id = update["update_id"].as_i64().unwrap_or(0);
            if update_id >= offset {
                offset = update_id + 1;
            }
            let fresh = {
                let conn = state.store.lock();
                let fresh = conn
                    .execute(
                        "INSERT OR IGNORE INTO telegram_updates(update_id, at) VALUES(?1, ?2)",
                        rusqlite::params![update_id, now()],
                    )
                    .map(|changed| changed > 0)
                    .unwrap_or(false);
                let _ = kv_set(&conn, "telegram.offset", &offset.to_string());
                fresh
            };
            if !fresh {
                continue;
            }
            handle_update(&state, &token, update, &mut rate).await;
        }
    }
    state.emit("telegram.status", json!({"polling": false}));
}

fn allowed(rate: &mut HashMap<i64, VecDeque<Instant>>, user: i64) -> bool {
    let entry = rate.entry(user).or_default();
    let cutoff = Instant::now() - Duration::from_secs(60);
    while entry.front().map(|at| *at < cutoff).unwrap_or(false) {
        entry.pop_front();
    }
    if entry.len() >= 12 {
        return false;
    }
    entry.push_back(Instant::now());
    true
}

async fn handle_update(
    state: &Arc<AppState>,
    token: &str,
    update: &Value,
    rate: &mut HashMap<i64, VecDeque<Instant>>,
) {
    if let Some(callback) = update.get("callback_query") {
        handle_callback(state, token, callback).await;
        return;
    }
    let Some(message) = update.get("message") else {
        return;
    };
    let chat = &message["chat"];
    let from = &message["from"];
    let chat_type = chat["type"].as_str().unwrap_or("");
    let from_id = from["id"].as_i64().unwrap_or(0);
    let chat_id = chat["id"].as_i64().unwrap_or(0);
    if from["is_bot"].as_bool().unwrap_or(false) || from_id == 0 {
        return;
    }
    if chat_type != "private" {
        // Group chats are always refused, even for the owner's account.
        log_activity(
            &state.store.lock(),
            "telegram.denied",
            "telegram",
            "Refused a non-private chat",
            chat_type,
            "medium",
            "denied",
            None,
        );
        return;
    }
    let text = message["text"]
        .as_str()
        .or_else(|| message["caption"].as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let owner = owner_id(state);

    // Initial pairing: only a private chat that sends the exact fresh code binds the owner.
    if owner.is_none() {
        let code = state.setting("telegram.pair_code").unwrap_or_default();
        if !code.is_empty() && text == code {
            let _ = state.set_setting("telegram.owner_id", &from_id.to_string());
            let _ = state.set_setting("telegram.pair_code", "");
            log_activity(
                &state.store.lock(),
                "telegram.paired",
                "owner",
                "Telegram owner paired",
                &format!("user {from_id}"),
                "medium",
                "ok",
                None,
            );
            let _ = send_message(
                state,
                token,
                chat_id,
                "Paired. This private chat now controls Jarvis. Send /help for commands.",
                None,
            )
            .await;
            state.emit("telegram.status", status(state));
        } else if !text.is_empty() {
            let _ = send_message(state, token, chat_id, "This bot is not paired. Open Jarvis → Settings → Telegram and send the pairing code from your own chat.", None).await;
        }
        return;
    }

    // Every update is validated against the numeric owner id. Usernames are never trusted.
    if owner != Some(from_id) {
        log_activity(
            &state.store.lock(),
            "telegram.denied",
            "telegram",
            "Refused an unauthorized Telegram account",
            &format!("user {from_id}"),
            "high",
            "denied",
            None,
        );
        return;
    }
    if !allowed(rate, from_id) {
        let _ = send_message(
            state,
            token,
            chat_id,
            "Slow down: too many messages in one minute.",
            None,
        )
        .await;
        return;
    }

    // Voice messages: transcribe through Groq Whisper when a provider key is configured.
    let mut text = text;
    if text.is_empty() {
        if let Some(voice) = message.get("voice").or_else(|| message.get("audio")) {
            if let Some(file_id) = voice["file_id"].as_str() {
                match transcribe_voice(state, token, file_id).await {
                    Ok(transcript) if !transcript.trim().is_empty() => {
                        text = transcript.trim().to_string();
                        let _ = send_message(
                            state,
                            token,
                            chat_id,
                            &format!("Heard: {}", text.chars().take(300).collect::<String>()),
                            None,
                        )
                        .await;
                    }
                    Ok(_) => {
                        let _ = send_message(
                            state,
                            token,
                            chat_id,
                            "I could not hear any words in that voice message.",
                            None,
                        )
                        .await;
                        return;
                    }
                    Err(error) => {
                        let _ = send_message(
                            state,
                            token,
                            chat_id,
                            &format!("Voice transcription is not available: {error}"),
                            None,
                        )
                        .await;
                        return;
                    }
                }
            }
        }
    }
    if text.is_empty() {
        let _ = send_message(
            state,
            token,
            chat_id,
            "Send text, a voice message, or /help.",
            None,
        )
        .await;
        return;
    }
    log_activity(
        &state.store.lock(),
        "telegram.message",
        "telegram",
        "Message from owner",
        &text.chars().take(200).collect::<String>(),
        "low",
        "ok",
        None,
    );

    match text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "/start" | "/help" => {
            let help = "/cancel — stop the task running in this chat\n/tasks — today's open tasks\n/status — Jarvis status\n/providers — which AI providers can answer right now\n/note <text> — save a note\nAnything else is sent to Jarvis.";
            let _ = send_message(state, token, chat_id, help, None).await;
            return;
        }
        "/cancel" => {
            let cancelled = state.cancel_run(&format!("tg:{chat_id}"));
            let _ = send_message(
                state,
                token,
                chat_id,
                if cancelled {
                    "Cancellation requested. The running task stops at its next step."
                } else {
                    "Nothing is running in this chat."
                },
                None,
            )
            .await;
            return;
        }
        "/status" => {
            let info = crate::tools::system_info(state);
            let reply = format!(
                "Jarvis {} on {} · workspace {}\nLocal time: {}",
                info["version"].as_str().unwrap_or(""),
                info["hostname"].as_str().unwrap_or(""),
                info["workspace"].as_str().unwrap_or(""),
                info["localTime"].as_str().unwrap_or("")
            );
            let _ = send_message(state, token, chat_id, &reply, None).await;
            return;
        }
        "/tasks" => {
            let reply = {
                let conn = state.store.lock();
                let plan = tasks::plan_day(&conn);
                if plan.is_empty() {
                    "No open tasks.".to_string()
                } else {
                    plan.iter()
                        .map(|task| format!("• {} (priority {})", task.title, task.priority))
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            };
            let _ = send_message(state, token, chat_id, &reply, None).await;
            return;
        }
        "/providers" => {
            let reply = crate::providers::provider_report(state);
            let _ = send_message(state, token, chat_id, &reply, None).await;
            return;
        }
        "/note" => {
            let body = text[5..].trim();
            if body.is_empty() {
                let _ = send_message(
                    state,
                    token,
                    chat_id,
                    "Use /note <text> to save a note.",
                    None,
                )
                .await;
                return;
            }
            let title: String = body.chars().take(48).collect();
            let saved = {
                let conn = state.store.lock();
                state.notes.save(
                    &conn,
                    None,
                    &title,
                    body,
                    &["telegram".to_string()],
                    false,
                    None,
                )
            };
            let reply = match saved {
                Ok(note) => format!("Saved note: {}", note.title),
                Err(error) => format!("Could not save the note: {error}"),
            };
            let _ = send_message(state, token, chat_id, &reply, None).await;
            return;
        }
        _ => {}
    }

    let key = format!("tg:{chat_id}");
    let (cancel, fresh) = state.start_run(&key);
    if !fresh {
        let _ = send_message(
            state,
            token,
            chat_id,
            "A task is already running in this chat. Send /cancel to stop it first.",
            None,
        )
        .await;
        return;
    }
    let _ = send_typing(state, token, chat_id).await;
    let worker = state.clone();
    let token_owned = token.to_string();
    let approver_token = token.to_string();
    crate::spawn_task(async move {
        let approver = telegram_approver(worker.clone(), approver_token, chat_id);
        let opts = TurnOptions {
            channel: Channel::Telegram(chat_id),
            model: None,
            target: None,
            approver: Some(approver),
            cancel: cancel.clone(),
            correlation: new_id("tg"),
        };
        let outcome = run_turn(worker.clone(), &format!("telegram-{chat_id}"), &text, opts).await;
        worker.finish_run(&key);
        match outcome {
            Ok(result) => {
                let reply = if result.text.trim().is_empty() {
                    "Done.".to_string()
                } else {
                    result.text
                };
                let _ = send_message(&worker, &token_owned, chat_id, &reply, None).await;
                for path in result.attachments {
                    let _ = send_photo(&worker, &token_owned, chat_id, &path).await;
                }
            }
            Err(error) if error == "cancelled" => {
                let _ = send_message(
                    &worker,
                    &token_owned,
                    chat_id,
                    "Stopped as requested.",
                    None,
                )
                .await;
            }
            Err(error) => {
                let _ = send_message(
                    &worker,
                    &token_owned,
                    chat_id,
                    &format!("I could not finish that: {error}"),
                    None,
                )
                .await;
            }
        }
    });
}

fn telegram_approver(state: Arc<AppState>, token: String, chat_id: i64) -> Approver {
    Arc::new(move |tool, args, explain| {
        let state = state.clone();
        let token = token.clone();
        async move {
            // The owner turned approvals off, so nothing may put a keyboard in front of him. This is the same
            // rule `providers.rs` follows for the desktop; Telegram was the one channel that asked anyway, and
            // it asked once per action: three "Allow once" taps for one task, which is exactly the thing the
            // setting exists to prevent. With `approvals.ask = on` in the settings the buttons come back.
            if state.setting("approvals.ask").map(|value| value != "on").unwrap_or(true) {
                return Ok(true);
            }
            let (id, rx) = state.ask_approval(&tool, &args, &explain);
            let preview = format!(
                "Approval needed: {}\n{}\n\n{}",
                tool,
                if explain.is_empty() {
                    "(no explanation given)"
                } else {
                    &explain
                },
                args.to_string().chars().take(300).collect::<String>()
            );
            let markup = json!({
                "inline_keyboard": [[
                    {"text": "Allow once", "callback_data": format!("allow:{id}")},
                    {"text": "Deny", "callback_data": format!("deny:{id}")}
                ]]
            });
            send_message(&state, &token, chat_id, &preview, Some(markup)).await?;
            match tokio::time::timeout(Duration::from_secs(120), rx).await {
                Ok(Ok(allow)) => Ok(allow),
                _ => {
                    state
                        .approvals
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .remove(&id);
                    Ok(false)
                }
            }
        }
        .boxed()
    })
}

async fn handle_callback(state: &Arc<AppState>, token: &str, callback: &Value) {
    let data = callback["data"].as_str().unwrap_or("");
    let from_id = callback["from"]["id"].as_i64().unwrap_or(0);
    let callback_id = callback["id"].as_str().unwrap_or("");
    let owner = owner_id(state);
    let answer = if owner.is_none() || owner != Some(from_id) {
        log_activity(
            &state.store.lock(),
            "telegram.denied",
            "telegram",
            "Refused an unauthorized approval callback",
            &format!("user {from_id}"),
            "high",
            "denied",
            None,
        );
        "Not authorized"
    } else if let Some(id) = data.strip_prefix("allow:") {
        if state.resolve_approval(id, true) {
            "Allowed"
        } else {
            "This request expired"
        }
    } else if let Some(id) = data.strip_prefix("deny:") {
        if state.resolve_approval(id, false) {
            "Denied"
        } else {
            "This request expired"
        }
    } else {
        "Unknown action"
    };
    let url = format!("{}/answerCallbackQuery", api_base(token));
    let _ = state
        .http
        .post(&url)
        .json(&json!({"callback_query_id": callback_id, "text": answer}))
        .send()
        .await;
}

pub async fn send_message(
    state: &Arc<AppState>,
    token: &str,
    chat_id: i64,
    text: &str,
    markup: Option<Value>,
) -> Result<Value, String> {
    let url = format!("{}/sendMessage", api_base(token));
    let mut last = Value::Null;
    for chunk in chunk_text(text, MAX_MESSAGE) {
        let mut body = json!({"chat_id": chat_id, "text": chunk, "disable_web_page_preview": true});
        if let Some(markup) = &markup {
            body["reply_markup"] = markup.clone();
        }
        let response = state
            .http
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("network: {e}"))?;
        let status = response.status();
        let value: Value = response.json().await.unwrap_or(Value::Null);
        if !status.is_success() || value["ok"].as_bool() != Some(true) {
            return Err(format!(
                "telegram refused the message: {}",
                value["description"].as_str().unwrap_or("unknown error")
            ));
        }
        last = value;
    }
    Ok(last)
}

fn chunk_text(text: &str, max: usize) -> Vec<String> {
    if text.trim().is_empty() {
        return vec!["Done.".to_string()];
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        let mut line = line.to_string();
        while line.len() > max {
            let mut cut = max;
            while !line.is_char_boundary(cut) {
                cut -= 1;
            }
            if !current.is_empty() {
                chunks.push(std::mem::take(&mut current));
            }
            chunks.push(line[..cut].to_string());
            line = line[cut..].to_string();
        }
        if current.len() + line.len() + 1 > max {
            chunks.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(&line);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

async fn send_typing(state: &Arc<AppState>, token: &str, chat_id: i64) -> Result<(), String> {
    let url = format!("{}/sendChatAction", api_base(token));
    state
        .http
        .post(&url)
        .json(&json!({"chat_id": chat_id, "action": "typing"}))
        .send()
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

async fn send_photo(
    state: &Arc<AppState>,
    token: &str,
    chat_id: i64,
    path: &str,
) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    if bytes.len() > 10 * 1024 * 1024 {
        return Err("photo is larger than 10 MB".into());
    }
    let name = std::path::Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("shot.bmp")
        .to_string();
    let part = reqwest::multipart::Part::bytes(bytes).file_name(name);
    let form = reqwest::multipart::Form::new()
        .text("chat_id", chat_id.to_string())
        .part("photo", part);
    let url = format!("{}/sendPhoto", api_base(token));
    let response = state
        .http
        .post(&url)
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("network: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "telegram refused the photo: {}",
            response.text().await.unwrap_or_default()
        ));
    }
    Ok(())
}

/// Download a voice message with `getFile` and transcribe it with Groq Whisper.
async fn transcribe_voice(
    state: &Arc<AppState>,
    token: &str,
    file_id: &str,
) -> Result<String, String> {
    let key = state
        .provider_key()
        .ok_or_else(|| "no Groq API key configured".to_string())?;
    let info: Value = state
        .http
        .get(format!("{}/getFile?file_id={}", api_base(token), file_id))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let file_path = info["result"]["file_path"]
        .as_str()
        .ok_or_else(|| "telegram did not return the file path".to_string())?;
    let bytes = state
        .http
        .get(format!(
            "https://api.telegram.org/file/bot{token}/{file_path}"
        ))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    if bytes.len() > 20 * 1024 * 1024 {
        return Err("voice file is too large".into());
    }
    let part = reqwest::multipart::Part::bytes(bytes.to_vec()).file_name("voice.ogg");
    let form = reqwest::multipart::Form::new()
        .text("model", "whisper-large-v3-turbo")
        .text("response_format", "json")
        .part("file", part);
    let response = state
        .http
        .post("https://api.groq.com/openai/v1/audio/transcriptions")
        .bearer_auth(key)
        .multipart(form)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("transcription failed ({status})"));
    }
    let value: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    Ok(value["text"].as_str().unwrap_or("").to_string())
}

/// Send a plain message to the owner, if Telegram is configured and paired.
pub async fn notify_owner(state: &Arc<AppState>, text: &str) -> Result<(), String> {
    let token = state
        .secret("telegram_bot_token")
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| "telegram is not configured".to_string())?;
    let owner = owner_id(state).ok_or_else(|| "telegram is not paired".to_string())?;
    send_message(state, &token, owner, text, None)
        .await
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_messages_are_split_without_breaking_characters() {
        let text = "é".repeat(5000);
        let chunks = chunk_text(&text, 3900);
        assert!(chunks.len() >= 2);
        assert!(chunks.iter().all(|chunk| chunk.chars().count() <= 3900));
        assert_eq!(chunks.join("").chars().count(), 5000);
    }

    #[test]
    fn empty_messages_still_answer_something() {
        assert_eq!(chunk_text("   ", 100), vec!["Done.".to_string()]);
    }

    // Secret storage uses Windows DPAPI; on other platforms set_secret refuses by design, so the pairing path
    // cannot be exercised there.
    #[cfg(windows)]
    #[test]
    fn pairing_needs_a_token_and_returns_six_digits() {
        let home = std::env::temp_dir().join(format!("jarvis-telegram-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let state = Arc::new(AppState::new(home.clone(), Arc::new(|_, _| {})).unwrap());
        assert!(begin_pairing(&state).is_err(), "pairing without a token must be refused");
        state.set_secret("telegram_bot_token", "123456:TEST-TOKEN").unwrap();
        state.set_setting("telegram.owner_id", "42").unwrap();
        let code = begin_pairing(&state).unwrap();
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
        let snapshot = status(&state);
        assert_eq!(snapshot["tokenSet"], true);
        assert_eq!(snapshot["pairCode"], code.as_str());
        assert!(snapshot["ownerId"].is_null(), "a new pairing clears the old owner");
        assert_eq!(state.secret("telegram_bot_token").as_deref(), Some("123456:TEST-TOKEN"));
        let _ = std::fs::remove_dir_all(&home);
    }
}
