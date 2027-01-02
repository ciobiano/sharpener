//! Deliver each addressed comment to the listener's chosen host.
use rmcp::model::{ClientConfig, ClientRequest, CustomRequest, ServerResult};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::{Peer, RoleServer, ServiceExt};
use serde_json::json;
use sharpener::comments::Author;
use sharpener::mcp::mentions::{Batch, Mention, WAIT_METHOD, format_mention_content, push_to_peer};
use std::{process::Stdio, time::Duration};
use tokio::io::AsyncWriteExt;

type Error = Box<dyn std::error::Error + Send + Sync>;

pub enum Destination {
    McpPeer {
        peer: Peer<RoleServer>,
        agent: String,
        claude_channel: bool,
    },
    Command {
        agent: String,
        argv: Vec<String>,
    },
}

impl Destination {
    fn name(&self) -> &str {
        match self {
            Self::McpPeer { agent, .. } | Self::Command { agent, .. } => agent,
        }
    }

    fn open(&self) -> bool {
        match self {
            Self::McpPeer { peer, .. } => !peer.is_transport_closed(),
            Self::Command { .. } => true,
        }
    }

    async fn deliver(&self, mention: &Mention, url: &str) -> Result<(), Error> {
        match self {
            Self::McpPeer {
                peer,
                claude_channel,
                ..
            } => {
                push_to_peer(peer, mention, *claude_channel).await?;
            }
            Self::Command { argv, .. } => {
                let mut child = tokio::process::Command::new(&argv[0])
                    .args(&argv[1..])
                    .stdin(Stdio::piped())
                    .kill_on_drop(true)
                    .spawn()?;
                let event = json!({"event":"sketch.comment_mention", "mcpUrl":url,
                    "message":command_message(mention), "mention":mention});
                let mut input = child.stdin.take().expect("piped stdin");
                input.write_all(format!("{event}\n").as_bytes()).await?;
                drop(input);
                if !child.wait().await?.success() {
                    return Err("mention delivery command failed".into());
                }
            }
        }
        Ok(())
    }
}

/// What a command listener reads in the event's `message`: the same text as MCP peer pushes,
/// so a batch names every comment and not only the first. Only an app that sends ids for
/// a single comment gets the short pointer.
fn command_message(m: &Mention) -> String {
    if m.also.is_empty() && m.briefs.is_empty() {
        "Read the indicated message with get_comment_thread and reply in that Sharpener thread."
            .into()
    } else {
        format_mention_content(m)
    }
}

fn bridge_client_config() -> ClientConfig {
    let mut config = ClientConfig::default();
    config.client_info = rmcp::model::Implementation::new(
        sharpener::mcp::mentions::MENTION_BRIDGE_CLIENT,
        env!("CARGO_PKG_VERSION"),
    );
    config
}

// Establish the cursor before the stdio handshake completes.
async fn initial_cursor(url: &str, agent_name: &str, timeout: Duration) -> Option<String> {
    let connect = async {
        let transport = StreamableHttpClientTransport::from_uri(url.to_owned());
        let client = bridge_client_config().serve(transport).await.ok()?;
        Some(next_batch(&client, None, agent_name).await.ok()?.cursor)
    };
    tokio::time::timeout(timeout, connect).await.ok().flatten()
}

/// An open app's MCP endpoint and the cursor to start listening from.
pub type Start = (String, Option<String>);

/// Listen to every open Sharpener app: the ones in `initial` (url and starting cursor) at once,
/// then any app that opens later, checked every few seconds. Runs until the destination
/// closes.
pub async fn watch(sink: std::sync::Arc<Destination>, initial: Vec<Start>) {
    let mut started: Vec<String> = Vec::new();
    for (url, cursor) in initial {
        started.push(url.clone());
        tokio::spawn(listen(url, sink.clone(), cursor));
    }
    while sink.open() {
        let ports = tokio::task::spawn_blocking(sharpener::mcp::registry::targets)
            .await
            .unwrap_or_default();
        for port in ports {
            let url = sharpener::mcp::url(port);
            if !started.contains(&url) && sharpener::mcp::registry::answers(port) {
                started.push(url.clone());
                tokio::spawn(listen(url, sink.clone(), None));
            }
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

/// The starting cursor of every open app, so nothing sent while the client connects is missed.
pub async fn initial_cursors(agent_name: &str, timeout: Duration) -> Vec<Start> {
    let ports = tokio::task::spawn_blocking(sharpener::mcp::registry::targets)
        .await
        .unwrap_or_default();
    let mut v = Vec::new();
    for port in ports {
        if sharpener::mcp::registry::answers(port) {
            let url = sharpener::mcp::url(port);
            let cursor = initial_cursor(&url, agent_name, timeout).await;
            v.push((url, cursor));
        }
    }
    v
}

pub async fn listen(url: String, sink: std::sync::Arc<Destination>, mut cursor: Option<String>) {
    let mut last_error = String::new();
    while sink.open() {
        let transport = StreamableHttpClientTransport::from_uri(url.clone());
        let result = async {
            let client = bridge_client_config().serve(transport).await?;
            while sink.open() {
                let batch = next_batch(&client, cursor.as_deref(), sink.name()).await?;
                if cursor.is_none() || !last_error.is_empty() {
                    log::info!("listening for @{} at {url}", sink.name());
                    last_error.clear();
                }
                for mention in batch.mentions {
                    tokio::time::timeout(Duration::from_secs(60), sink.deliver(&mention, &url))
                        .await??;
                    cursor = Some(mention.message_id);
                }
                cursor = Some(batch.cursor);
            }
            let _ = client.cancel().await;
            Ok::<(), Error>(())
        }
        .await;
        if let Err(e) = result {
            let error = e.to_string();
            if error != last_error {
                log::warn!("{} mention delivery: {error}; retrying", sink.name());
                last_error = error;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
}

async fn next_batch(
    client: &super::Client,
    cursor: Option<&str>,
    name: &str,
) -> Result<Batch, Error> {
    let request = CustomRequest::new(
        WAIT_METHOD,
        Some(json!({ "cursor": cursor, "agentName": name })),
    );
    let result = tokio::time::timeout(
        Duration::from_secs(30),
        client.send_request(ClientRequest::CustomRequest(request)),
    )
    .await??;
    let ServerResult::CustomResult(result) = result else {
        return Err("unexpected response to mention request".into());
    };
    let batch: Batch = serde_json::from_value(result.0)?;
    let id = Author::agent(Some(name)).id;
    // Older apps only publish mentions for Claude Code.
    if batch.recipient.as_ref() != Some(&id)
        && !(batch.recipient.is_none() && id == sharpener::comments::CLAUDE_CODE)
    {
        return Err(
            "Sharpener does not support delivery to this agent. Start a matching build.".into(),
        );
    }
    Ok(batch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sharpener::mcp::mentions::{Brief, MentionRef};

    #[test]
    fn a_batch_reads_as_one_message_with_everything_to_start() {
        let brief = |t: &str, text: &str, node: Option<(&str, &str)>| Brief {
            thread_id: t.into(),
            message_id: format!("{t}-m"),
            author: "Ann".into(),
            text: text.into(),
            page: "Page 1".into(),
            node_id: node.map(|(id, _)| id.into()),
            node_name: node.map(|(_, n)| n.into()),
            ..Default::default()
        };
        let mut second = brief("t2", "add a forgot password link", None);
        second.earlier = vec!["Claude Code: Done, 48px now".into()];
        second.older = true;
        second.attachments = vec!["ref.png".into()];
        let m = Mention {
            recipients: vec![],
            file_id: Some("f1".into()),
            thread_id: "t1".into(),
            message_id: "t1-m".into(),
            also: vec![MentionRef {
                thread_id: "t2".into(),
                message_id: "t2-m".into(),
            }],
            briefs: vec![
                brief("t1", "make this field taller", Some(("1:23", "Email"))),
                second,
            ],
        };
        let s = format_mention_content(&m);
        for line in [
            "2 Sharpener comments for you",
            "resolve: true",
            "fileId f1",
            "1. on \"Email\" (nodeId 1:23) in Page 1; commentThreadId t1",
            "   Ann: make this field taller",
            "2. on the canvas in Page 1; commentThreadId t2",
            "   (older replies not shown)\n   Claude Code: Done, 48px now\n   Ann: add a forgot",
            "Attached: ref.png",
        ] {
            assert!(s.contains(line), "{line:?} in:\n{s}");
        }
        // An app that sends ids only still gets a usable message.
        let bare = Mention {
            briefs: vec![],
            ..m
        };
        assert!(format_mention_content(&bare).contains("1. commentThreadId t1, messageId t1-m"));
    }

    fn mention(also: usize) -> Mention {
        Mention {
            recipients: Vec::new(),
            file_id: None,
            thread_id: "t0".into(),
            message_id: "m0".into(),
            also: (1..=also)
                .map(|i| MentionRef {
                    thread_id: format!("t{i}"),
                    message_id: format!("m{i}"),
                })
                .collect(),
            briefs: Vec::new(),
        }
    }

    #[test]
    fn a_single_comment_does_not_claim_a_mention() {
        let s = format_mention_content(&mention(0));
        assert!(!s.contains("mentioned"), "{s}");
        assert!(s.contains("Sharpener comment"), "{s}");
    }

    #[test]
    fn command_listeners_get_every_comment_in_the_message() {
        let single = command_message(&mention(0));
        assert!(single.contains("get_comment_thread"), "{single}");
        let batch = command_message(&mention(2));
        for id in ["t0", "m0", "t1", "m1", "t2", "m2"] {
            assert!(batch.contains(id), "{id} missing from {batch}");
        }
    }
}
