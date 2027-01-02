//! Live mentions from the local comment composer. Each bridge keeps its own cursor so a
//! second listener or a tool call between notifications cannot consume another client's event.
use crate::comments::{ANY_AGENT, Author};
#[allow(deprecated)]
use rmcp::model::{
    CustomNotification, LoggingLevel, LoggingMessageNotificationParam, ServerNotification,
};
use rmcp::{Peer, RoleServer};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};
use tokio::sync::watch;

pub const WAIT_METHOD: &str = "sketch/waitForCommentMention";
pub const MENTION_BRIDGE_CLIENT: &str = "sharpener-mention-bridge";
pub const BRIDGE_TOOL_MARKER: &str = "sharpener-mcp-tool-forwarder";
pub const COMMENT_NOTIFICATION_METHOD: &str = "notifications/sharpener/comment_mention";
pub const CLAUDE_CHANNEL_METHOD: &str = "notifications/claude/channel";
pub const PUSH_INSTRUCTIONS: &str = "A comment push notification (via \
notifications/sharpener/comment_mention, notifications/message from logger sharpener.comments, \
or notifications/claude/channel) means the person in Sharpener sent you a comment, or several \
at once. The event says what each comment says, who wrote it, and which layer (nodeId) and page \
it is on, so you can start on the design directly; call get_comment_thread only for attachments \
or older replies. Pass the event's fileId to the tools. When a comment is handled, reply in its \
thread with reply_to_comment_thread and resolve: true.";
const MCP_CLIENT_TTL: Duration = Duration::from_secs(600);

pub fn valid_listener_name(s: &str) -> bool {
    s.trim() == s
        && s.len() <= 128
        && s.chars().any(char::is_alphanumeric)
        && !s.chars().any(char::is_control)
        && !s.eq_ignore_ascii_case(ANY_AGENT)
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mention {
    #[serde(skip)]
    pub recipients: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_id: Option<String>,
    #[serde(rename = "commentThreadId")]
    pub thread_id: String,
    pub message_id: String,
    /// Comments the person sent along with this one, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<MentionRef>,
    /// What each comment says and where it is (this one first, then `also`), so an agent can
    /// start without fetching every thread. Apps before 0.1.4 send none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub briefs: Vec<Brief>,
}

/// One comment as the agent first sees it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    #[serde(rename = "commentThreadId")]
    pub thread_id: String,
    pub message_id: String,
    pub author: String,
    pub text: String,
    pub page: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_name: Option<String>,
    /// Up to three messages before this one, oldest first, as "Name: text".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier: Vec<String>,
    /// The thread has messages older than `earlier`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub older: bool,
    /// Names of files attached anywhere in the thread.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,
}

/// Another comment in the same send.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MentionRef {
    #[serde(rename = "commentThreadId")]
    pub thread_id: String,
    pub message_id: String,
}

#[derive(Serialize, Deserialize)]
pub struct Batch {
    #[serde(default)]
    pub recipient: Option<String>,
    pub cursor: String,
    pub mentions: Vec<Mention>,
}

struct Recent {
    initial_cursor: String,
    events: VecDeque<Mention>,
    listeners: BTreeMap<String, (Author, Instant)>,
    push_sessions: BTreeMap<u64, Author>,
    sessions: BTreeMap<u64, Author>,
    recent_clients: BTreeMap<String, (Author, Instant)>,
}

impl Recent {
    fn latest(&self) -> &str {
        self.events
            .back()
            .map_or(&self.initial_cursor, |m| &m.message_id)
    }

    fn after(&self, cursor: Option<&str>, recipient: &str) -> Batch {
        // A new listener starts at the tip. An existing listener that fell behind can
        // still receive every event retained since it lost its cursor.
        let start = match cursor {
            None => self.events.len(),
            Some(id) => self
                .events
                .iter()
                .position(|m| m.message_id == id)
                .map_or(0, |i| i + 1),
        };
        Batch {
            recipient: Some(recipient.to_owned()),
            cursor: self.latest().to_owned(),
            mentions: self
                .events
                .iter()
                .skip(start)
                .filter(|m| {
                    m.recipients
                        .iter()
                        .any(|id| id == ANY_AGENT || id == recipient)
                })
                .cloned()
                .collect(),
        }
    }
}

#[derive(Clone)]
pub struct Mentions(watch::Sender<Recent>);

impl Default for Mentions {
    fn default() -> Self {
        Self(
            watch::channel(Recent {
                initial_cursor: crate::project::new_id(),
                events: VecDeque::new(),
                listeners: BTreeMap::new(),
                push_sessions: BTreeMap::new(),
                sessions: BTreeMap::new(),
                recent_clients: BTreeMap::new(),
            })
            .0,
        )
    }
}

impl Mentions {
    pub fn publish(&self, mention: Mention) {
        self.0.send_modify(|recent| {
            if recent.events.len() == 64 {
                recent.events.pop_front();
            }
            recent.events.push_back(mention);
        });
    }

    pub fn connected_agents(&self) -> Vec<Author> {
        let now = Instant::now();
        let mut by_id: BTreeMap<String, Author> = BTreeMap::new();
        let r = self.0.borrow();
        for a in r
            .listeners
            .values()
            .filter(|(_, until)| *until > now)
            .map(|(a, _)| a)
        {
            by_id.entry(a.id.clone()).or_insert_with(|| a.clone());
        }
        for a in r.push_sessions.values() {
            by_id.entry(a.id.clone()).or_insert_with(|| a.clone());
        }
        let mut out: Vec<Author> = by_id.into_values().collect();
        out.sort_by_key(|a| a.name.to_lowercase());
        out
    }

    pub fn register_push_session(&self, session_id: u64, author: Author) {
        if author.id == "agent:sharpener-mention-bridge" {
            return;
        }
        self.0.send_if_modified(|r| {
            r.push_sessions.insert(session_id, author);
            false
        });
    }

    pub fn unregister_push_session(&self, session_id: u64) {
        self.0.send_if_modified(|r| {
            r.push_sessions.remove(&session_id);
            false
        });
    }

    pub fn cursor_tip(&self) -> String {
        self.0.borrow().latest().to_owned()
    }

    pub async fn next_for_push(&self, cursor: &str, recipient: &str) -> Batch {
        let mut rx = self.0.subscribe();
        let _ = tokio::time::timeout(
            Duration::from_secs(2),
            rx.wait_for(|s| s.latest() != cursor),
        )
        .await;
        rx.borrow().after(Some(cursor), recipient)
    }

    pub fn register_session(&self, session_id: u64, author: Author) {
        if author.id == "agent:sharpener-mention-bridge" {
            return;
        }
        self.0.send_if_modified(|r| {
            r.sessions.insert(session_id, author);
            false
        });
    }

    pub fn unregister_session(&self, session_id: u64) {
        self.0.send_if_modified(|r| {
            r.sessions.remove(&session_id);
            false
        });
    }

    pub fn touch_mcp_client(&self, author: Author) {
        if author.id == "agent:sharpener-mention-bridge" {
            return;
        }
        let now = Instant::now();
        self.0.send_if_modified(|r| {
            r.recent_clients.retain(|_, (_, until)| *until > now);
            r.recent_clients
                .insert(author.id.clone(), (author, now + MCP_CLIENT_TTL));
            false
        });
    }

    pub fn mcp_agents(&self) -> Vec<Author> {
        let now = Instant::now();
        let mut by_id: BTreeMap<String, Author> = BTreeMap::new();
        let r = self.0.borrow();
        for a in r.sessions.values() {
            by_id.entry(a.id.clone()).or_insert_with(|| a.clone());
        }
        for (id, (a, until)) in &r.recent_clients {
            if *until > now {
                by_id.entry(id.clone()).or_insert_with(|| a.clone());
            }
        }
        let mut out: Vec<Author> = by_id.into_values().collect();
        out.sort_by_key(|a| a.name.to_lowercase());
        out
    }

    pub(super) async fn wait(&self, cursor: Option<&str>, agent: Author) -> Batch {
        let id = agent.id.clone();
        let now = Instant::now();
        // The bridge renews its name with each 20-second poll. Crashed listeners expire.
        // Presence changes do not advance the comment cursor.
        let mut baseline = None;
        self.0.send_if_modified(|r| {
            r.listeners.retain(|_, (_, until)| *until > now);
            r.listeners
                .insert(id.clone(), (agent, now + Duration::from_secs(60)));
            if cursor.is_none() {
                baseline = Some(r.after(None, &id));
            }
            false
        });
        if let Some(batch) = baseline {
            return batch;
        }
        let mut rx = self.0.subscribe();
        let _ = tokio::time::timeout(
            Duration::from_secs(20),
            rx.wait_for(|s| Some(s.latest()) != cursor),
        )
        .await;
        rx.borrow().after(cursor, &id)
    }
}

/// Format a comment mention (or batch) as readable instructions for an agent.
pub fn format_mention_content(m: &Mention) -> String {
    if m.briefs.is_empty() {
        return ids_only(m);
    }
    let n = m.briefs.len();
    let mut s = if n == 1 {
        "New Sharpener comment for you.".to_string()
    } else {
        format!("{n} Sharpener comments for you, sent together. Work through each one.")
    };
    s.push_str(
        " What they say and where they are is below, so start on the design; call \
         get_comment_thread only to see attachments or older replies. When a comment is \
         handled, say what you changed with reply_to_comment_thread and resolve: true.",
    );
    if let Some(f) = &m.file_id {
        s.push_str(&format!(" Pass fileId {f} to the tools."));
    }
    for (i, b) in m.briefs.iter().enumerate() {
        let place = match (&b.node_name, &b.node_id) {
            (Some(name), Some(id)) => format!("on \"{name}\" (nodeId {id}) in {}", b.page),
            (None, Some(id)) => format!("on a deleted layer ({id}) in {}", b.page),
            _ => format!("on the canvas in {}", b.page),
        };
        s.push_str(&format!(
            "\n\n{}. {place}; commentThreadId {}",
            i + 1,
            b.thread_id
        ));
        if b.older {
            s.push_str("\n   (older replies not shown)");
        }
        for e in &b.earlier {
            s.push_str(&format!("\n   {e}"));
        }
        s.push_str(&format!("\n   {}: {}", b.author, b.text));
        if !b.attachments.is_empty() {
            s.push_str(&format!(
                "\n   Attached: {} (get_comment_thread shows them)",
                b.attachments.join(", ")
            ));
        }
    }
    s
}

/// For apps that send ids only: point at each thread to read.
fn ids_only(m: &Mention) -> String {
    if m.also.is_empty() {
        return "The person in Sharpener sent you a Sharpener comment.".into();
    }
    let mut s = format!(
        "The person in Sharpener sent you {} comments together. Work through each one: read it \
         with get_comment_thread, make the change, then reply in its thread.",
        m.also.len() + 1
    );
    let all = std::iter::once((&m.thread_id, &m.message_id))
        .chain(m.also.iter().map(|r| (&r.thread_id, &r.message_id)));
    for (i, (t, msg)) in all.enumerate() {
        s.push_str(&format!(
            "\n{}. commentThreadId {t}, messageId {msg}",
            i + 1
        ));
    }
    s
}

/// Notification metadata with string values (Claude Code channels accept string values only).
pub fn mention_meta(m: &Mention) -> serde_json::Value {
    let mut v = json!({ "commentThreadId": m.thread_id, "messageId": m.message_id });
    if let Some(f) = &m.file_id {
        v["fileId"] = json!(f);
    }
    if !m.also.is_empty() {
        v["count"] = json!((m.also.len() + 1).to_string());
    }
    v
}

/// Push a comment mention to any connected MCP peer. Sends `notifications/claude/channel` only
/// when `claude_channel` is enabled; otherwise sends the standard logging notice and
/// `notifications/sharpener/comment_mention`.
#[allow(deprecated)]
pub async fn push_to_peer(
    peer: &Peer<RoleServer>,
    mention: &Mention,
    claude_channel: bool,
) -> Result<(), String> {
    let text = format_mention_content(mention);
    let meta = mention_meta(mention);
    if claude_channel {
        let event = CustomNotification::new(
            CLAUDE_CHANNEL_METHOD,
            Some(json!({ "content": text, "meta": meta })),
        );
        return peer
            .send_notification(ServerNotification::CustomNotification(event))
            .await
            .map_err(|e| e.to_string());
    }
    let log_param = LoggingMessageNotificationParam::new(
        LoggingLevel::Notice,
        json!({
            "event": "sharpener.comment_mention",
            "message": text,
            "mention": mention,
        }),
    )
    .with_logger("sharpener.comments");
    peer.notify_logging_message(log_param)
        .await
        .map_err(|e| e.to_string())?;
    let event = CustomNotification::new(
        COMMENT_NOTIFICATION_METHOD,
        Some(json!({ "content": text, "meta": meta, "mention": mention })),
    );
    peer.send_notification(ServerNotification::CustomNotification(event))
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}
