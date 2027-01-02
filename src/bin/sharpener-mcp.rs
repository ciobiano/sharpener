//! `sharpener-mcp`: MCP over stdio for clients that can't speak HTTP, relayed to the running
//! Sharpener app (`http://127.0.0.1:29980/mcp`, or `$SHARPENER_MCP_PORT`).
//!
//! The tool list is answered locally, so the agent sees every tool even before the app is
//! started; calls are forwarded to the app and report a clear error while it isn't running.
//! The connection is opened lazily and re-opened after the app restarts.

#[path = "sharpener-mcp/channel.rs"]
mod channel;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ClientConfig, ContentBlock,
    Implementation, ListToolsResult, PaginatedRequestParams, ProtocolVersion, ResultType,
    ServerConfig,
};
use rmcp::service::{NotificationContext, RequestContext, RunningService};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::{ErrorData, RoleClient, RoleServer, ServerHandler, ServiceExt};
use sharpener::mcp::{self, server};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::Mutex;

const USAGE: &str = "\
sharpener-mcp: stdio MCP bridge to the running Sharpener app

USAGE:
  sharpener-mcp           serve MCP on stdin/stdout with auto harness detection and live comment push
  sharpener-mcp --claude-channel   enable Claude Code channel protocol compatibility explicitly
  sharpener-mcp --deliver-mentions NAME -- PROGRAM [ARGS...]
                         send each new mention as JSON to the program on stdin
  sharpener-mcp --url     print the HTTP endpoints it would use, in order
  sharpener-mcp --help

Each open Sharpener app serves MCP on its own port (29980 unless SHARPENER_MCP_PORT says
otherwise) and lists itself for this bridge, so it finds the installed app and dev builds on
other ports without setup. Tool calls go to the newest open app; comments are pushed from all
of them. Set SHARPENER_MCP_PORT in the bridge's environment to use one port only, or
SHARPENER_AGENT_NAME to override the detected agent name.
";

type Client = RunningService<RoleClient, ClientConfig>;

struct Bridge {
    detected_local: Option<String>,
    force_claude_channel: bool,
    claude_channel: AtomicBool,
    agent_name: std::sync::Mutex<Option<String>>,
    /// Starting cursors per open app, established during initialize so nothing is missed.
    channel_cursor: tokio::sync::OnceCell<Vec<channel::Start>>,
    listener_started: std::sync::Once,
    client: std::sync::Arc<Mutex<Option<Client>>>,
}

fn bridge_tool_client_info(agent_name: &str) -> Implementation {
    let mut info = Implementation::new(agent_name, env!("CARGO_PKG_VERSION"));
    info.description = Some(mcp::mentions::BRIDGE_TOOL_MARKER.into());
    info
}

async fn connect_slot(slot: &Mutex<Option<Client>>, client: Implementation) -> Result<(), String> {
    if slot.lock().await.is_some() {
        return Ok(());
    }
    let ports = tokio::task::spawn_blocking(mcp::registry::targets)
        .await
        .unwrap_or_else(|_| vec![mcp::port()]);
    let mut errors = Vec::new();
    for port in ports {
        let url = mcp::url(port);
        let transport = StreamableHttpClientTransport::from_uri(url.clone());
        let mut config = ClientConfig::default();
        config.client_info = client.clone();
        match config.serve(transport).await {
            Ok(c) => {
                let mut guard = slot.lock().await;
                if guard.is_none() {
                    *guard = Some(c);
                } else {
                    drop(guard);
                    let _ = c.cancel().await;
                }
                return Ok(());
            }
            Err(e) => errors.push(format!("{url}: {e}")),
        }
    }
    Err(format!("cannot reach Sharpener ({})", errors.join("; ")))
}

impl Bridge {
    fn resolve_name(&self, raw: Option<&str>) -> String {
        mcp::identity::resolve_client_name(raw, None, self.detected_local.as_deref())
            .unwrap_or_else(|| "MCP Client".into())
    }

    async fn forward(
        &self,
        params: CallToolRequestParams,
        agent_name: &str,
    ) -> Result<CallToolResult, String> {
        let client_info = bridge_tool_client_info(agent_name);
        // One retry with a fresh connection covers an app restart between calls.
        for attempt in 0..2 {
            connect_slot(&self.client, client_info.clone()).await?;
            let res = {
                let guard = self.client.lock().await;
                guard.as_ref().unwrap().call_tool(params.clone()).await
            };
            match res {
                Ok(r) => return Ok(r),
                Err(e) if attempt == 0 => {
                    log::info!("sharpener-mcp: reconnecting after {e}");
                    *self.client.lock().await = None;
                }
                Err(e) => return Err(e.to_string()),
            }
        }
        unreachable!()
    }
}

impl ServerHandler for Bridge {
    fn get_info(&self) -> ServerConfig {
        let mut info = server::info();
        if self.force_claude_channel || self.claude_channel.load(Ordering::Acquire) {
            info.capabilities
                .experimental
                .get_or_insert_with(Default::default)
                .insert("claude/channel".into(), Default::default());
        }
        info
    }

    fn supported_protocol_versions(&self) -> std::borrow::Cow<'static, [ProtocolVersion]> {
        std::borrow::Cow::Borrowed(if self.force_claude_channel {
            ProtocolVersion::known_up_to(&ProtocolVersion::V_2025_11_25)
        } else {
            ProtocolVersion::KNOWN_VERSIONS
        })
    }

    async fn initialize(
        &self,
        request: rmcp::model::InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::InitializeResult, ErrorData> {
        context.peer.set_peer_info(request.clone());
        let raw = request
            .client_info
            .title
            .as_deref()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or(&request.client_info.name);
        let mut agent_name = self.resolve_name(Some(raw));
        if self.force_claude_channel && agent_name == "MCP Client" {
            agent_name = "Claude Code".into();
        }
        let is_claude = self.force_claude_channel || mcp::identity::is_claude_harness(&agent_name);
        *self.agent_name.lock().unwrap() = Some(agent_name.clone());
        self.claude_channel.store(is_claude, Ordering::Release);
        let mut info = self.negotiate_initialize(&request)?;
        if is_claude {
            info.capabilities
                .experimental
                .get_or_insert_with(Default::default)
                .insert("claude/channel".into(), Default::default());
        }
        let timeout = if self.force_claude_channel {
            Duration::from_secs(2)
        } else {
            Duration::from_millis(300)
        };
        let _ = self
            .channel_cursor
            .get_or_init(|| channel::initial_cursors(&agent_name, timeout))
            .await;
        Ok(info)
    }

    async fn on_initialized(&self, context: NotificationContext<RoleServer>) {
        let agent = self
            .agent_name
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| self.resolve_name(None));
        let claude_channel = self.claude_channel.load(Ordering::Acquire);
        let initial = self.channel_cursor.get().cloned().unwrap_or_default();
        self.listener_started.call_once(|| {
            tokio::spawn(channel::watch(
                std::sync::Arc::new(channel::Destination::McpPeer {
                    peer: context.peer,
                    agent,
                    claude_channel,
                }),
                initial,
            ));
        });
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(server::tool_list()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let raw = context
            .client_info()
            .map(|c| c.title.filter(|t| !t.trim().is_empty()).unwrap_or(c.name));
        let agent_name = self.resolve_name(raw.as_deref());
        let r = match self.forward(request, &agent_name).await {
            Ok(mut r) => {
                // The app may have answered over an older protocol revision (no resultType);
                // 2026-07-28 clients require it. rmcp drops it again for older-revision peers.
                if r.result_type.is_none() {
                    r.result_type = Some(ResultType::COMPLETE);
                }
                r
            }
            Err(e) => CallToolResult::error(vec![ContentBlock::text(format!(
                "{e}\nThe Sharpener app is not running or its MCP server is off. Ask the user to \
                 start Sharpener (it serves MCP while open), then try again."
            ))]),
        };
        Ok(r.into())
    }
}

fn main() -> std::process::ExitCode {
    // Logs go to stderr: stdout carries the protocol.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
        .target(env_logger::Target::Stderr)
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        print!("{USAGE}");
        return std::process::ExitCode::SUCCESS;
    }
    if args.first().is_some_and(|a| a == "--url") {
        for port in mcp::registry::targets() {
            println!("{}", mcp::url(port));
        }
        return std::process::ExitCode::SUCCESS;
    }
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("sharpener-mcp: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let r = rt.block_on(async move {
        if args.first().is_some_and(|a| a == "--deliver-mentions") {
            let [_, name, separator, program, rest @ ..] = args.as_slice() else {
                return Err(USAGE.to_owned());
            };
            if separator != "--" || program.is_empty() || !mcp::mentions::valid_listener_name(name)
            {
                return Err(USAGE.to_owned());
            }
            let mut argv = vec![program.clone()];
            argv.extend_from_slice(rest);
            channel::watch(
                std::sync::Arc::new(channel::Destination::Command {
                    agent: name.clone(),
                    argv,
                }),
                Vec::new(),
            )
            .await;
            return Ok(());
        }
        let force_claude_channel = args.iter().any(|a| a == "--claude-channel");
        let bridge = Bridge {
            detected_local: mcp::identity::detect_local_harness(),
            force_claude_channel,
            claude_channel: AtomicBool::new(force_claude_channel),
            agent_name: std::sync::Mutex::new(None),
            channel_cursor: Default::default(),
            listener_started: Default::default(),
            client: std::sync::Arc::new(Mutex::new(None)),
        };
        let service = bridge
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|e| e.to_string())?;
        service.waiting().await.map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    });
    match r {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("sharpener-mcp: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
