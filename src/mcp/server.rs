//! The MCP service (rmcp) and its loopback HTTP server.
//!
//! Like Paper's server it listens on 127.0.0.1 only, accepts loopback `Host` headers only
//! (DNS rebinding guard), rejects browser requests that carry an `Origin`, repairs a missing
//! `Accept` header (some clients omit it and then misread the 406 as an auth failure) and
//! answers unknown routes with a plain JSON hint rather than an OAuth-looking error.

use super::{Call, ENDPOINT, Out, ToolResult, tools};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::{NotificationContext, RequestContext};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);

struct SessionGuard {
    id: u64,
    initialized: AtomicBool,
    is_claude: AtomicBool,
    is_bridge_tool: AtomicBool,
    mention_bridge: AtomicBool,
    push_started: AtomicBool,
    cancel: CancellationToken,
    author: std::sync::Mutex<Option<crate::comments::Author>>,
    mentions: super::mentions::Mentions,
}

impl SessionGuard {
    fn new(mentions: super::mentions::Mentions) -> Arc<Self> {
        Arc::new(Self {
            id: NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed),
            initialized: AtomicBool::new(false),
            is_claude: AtomicBool::new(false),
            is_bridge_tool: AtomicBool::new(false),
            mention_bridge: AtomicBool::new(false),
            push_started: AtomicBool::new(false),
            cancel: CancellationToken::new(),
            author: std::sync::Mutex::new(None),
            mentions,
        })
    }
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        self.cancel.cancel();
        self.mentions.unregister_session(self.id);
        self.mentions.unregister_push_session(self.id);
    }
}

/// Hands a call to the editor thread. Returns false when the app is gone.
pub type Dispatch = Arc<dyn Fn(Call) -> bool + Send + Sync>;

/// Longest a tool call may take on the editor thread.
const CALL_TIMEOUT: Duration = Duration::from_secs(120);

/// The tool catalogue as rmcp tools.
pub fn tool_list() -> Vec<Tool> {
    tools::definitions()
        .into_iter()
        .map(|t| serde_json::from_value(t).expect("tool definitions are valid MCP tools"))
        .collect()
}

/// Server identity, capabilities and instructions.
#[allow(deprecated)]
pub fn info() -> ServerConfig {
    let mut caps = ServerCapabilities::builder()
        .enable_tools()
        .enable_logging()
        .build();
    caps.experimental
        .get_or_insert_with(Default::default)
        .insert("sharpener/comment_mentions".into(), Default::default());
    ServerConfig::new(caps)
        .with_server_info(Implementation::new("sharpener", env!("CARGO_PKG_VERSION")))
        .with_instructions(format!(
            "{}\n{}",
            tools::INSTRUCTIONS,
            super::mentions::PUSH_INSTRUCTIONS
        ))
}

/// Tool output as an MCP result (errors become `isError` results the agent can read).
pub fn to_result(r: ToolResult) -> CallToolResult {
    match r {
        Ok(outs) => CallToolResult::success(
            outs.into_iter()
                .map(|o| match o {
                    Out::Text(t) => ContentBlock::text(t),
                    Out::Image { data, mime } => {
                        ContentBlock::image(crate::assets::base64(&data), mime)
                    }
                })
                .collect(),
        ),
        Err(e) => CallToolResult::error(vec![ContentBlock::text(e)]),
    }
}

/// The client's display title or name, from request metadata, handshake, or HTTP headers.
fn raw_client_name(client_info: &Implementation) -> &str {
    client_info
        .title
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(&client_info.name)
}

fn client_name(context: &RequestContext<RoleServer>) -> Option<String> {
    let raw = context
        .client_info()
        .map(|c| raw_client_name(&c).to_owned());
    let headers = context
        .extensions
        .get::<axum::http::request::Parts>()
        .map(|p| &p.headers);
    super::identity::resolve_client_name(raw.as_deref(), headers, None)
}

/// One MCP session's handler; all sessions share the dispatcher.
#[derive(Clone)]
pub struct SketchServer {
    dispatch: Dispatch,
    mentions: super::mentions::Mentions,
    session: Arc<SessionGuard>,
}

impl SketchServer {
    pub fn new(dispatch: Dispatch) -> SketchServer {
        let mentions = super::mentions::Mentions::default();
        let session = SessionGuard::new(mentions.clone());
        SketchServer {
            dispatch,
            mentions,
            session,
        }
    }

    fn record_client(&self, raw_name: Option<&str>, stateful: bool) {
        if self.session.mention_bridge.load(Ordering::Acquire) {
            return;
        }
        if raw_name.is_some_and(|n| {
            n.trim()
                .eq_ignore_ascii_case(super::mentions::MENTION_BRIDGE_CLIENT)
        }) {
            return;
        }
        let author = crate::comments::Author::agent(raw_name);
        if stateful {
            self.mentions.register_session(self.session.id, author);
        } else {
            self.mentions.touch_mcp_client(author);
        }
    }
}

use super::mentions::valid_listener_name;

impl ServerHandler for SketchServer {
    fn get_info(&self) -> ServerConfig {
        info()
    }

    async fn initialize(
        &self,
        request: rmcp::model::InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::InitializeResult, ErrorData> {
        context.peer.set_peer_info(request.clone());
        self.session.initialized.store(true, Ordering::Release);
        let is_mention_bridge = request
            .client_info
            .name
            .trim()
            .eq_ignore_ascii_case(super::mentions::MENTION_BRIDGE_CLIENT);
        let is_bridge_tool =
            request.client_info.description.as_deref() == Some(super::mentions::BRIDGE_TOOL_MARKER);
        self.session
            .mention_bridge
            .store(is_mention_bridge, Ordering::Release);
        self.session
            .is_bridge_tool
            .store(is_bridge_tool, Ordering::Release);
        let headers = context
            .extensions
            .get::<axum::http::request::Parts>()
            .map(|p| &p.headers);
        let raw = raw_client_name(&request.client_info);
        let resolved = if is_mention_bridge {
            None
        } else {
            super::identity::resolve_client_name(Some(raw), headers, None)
        };
        let is_claude = resolved
            .as_deref()
            .is_some_and(super::identity::is_claude_harness);
        self.session.is_claude.store(is_claude, Ordering::Release);
        if !is_mention_bridge {
            let author = crate::comments::Author::agent(resolved.as_deref());
            *self.session.author.lock().unwrap() = Some(author.clone());
            self.mentions
                .register_session(self.session.id, author.clone());
            if !is_bridge_tool {
                self.mentions.register_push_session(self.session.id, author);
            }
        }
        let mut init = self.negotiate_initialize(&request)?;
        if is_claude {
            init.capabilities
                .experimental
                .get_or_insert_with(Default::default)
                .insert("claude/channel".into(), Default::default());
        }
        Ok(init)
    }

    async fn on_initialized(&self, context: NotificationContext<RoleServer>) {
        if self.session.mention_bridge.load(Ordering::Acquire)
            || self.session.is_bridge_tool.load(Ordering::Acquire)
            || self.session.push_started.swap(true, Ordering::AcqRel)
        {
            return;
        }
        let Some(author) = self.session.author.lock().unwrap().clone() else {
            return;
        };
        let claude_channel = self.session.is_claude.load(Ordering::Acquire);
        let mentions = self.mentions.clone();
        let session_id = self.session.id;
        let cancel = self.session.cancel.clone();
        let peer = context.peer;
        tokio::spawn(async move {
            let mut cursor = mentions.cursor_tip();
            'push: while !peer.is_transport_closed() && !cancel.is_cancelled() {
                let batch = tokio::select! {
                    _ = cancel.cancelled() => break 'push,
                    batch = mentions.next_for_push(&cursor, &author.id) => batch,
                };
                if peer.is_transport_closed() || cancel.is_cancelled() {
                    break;
                }
                for mention in batch.mentions {
                    if let Err(e) =
                        super::mentions::push_to_peer(&peer, &mention, claude_channel).await
                    {
                        log::warn!("mcp comment push to {} stopped: {e}", author.name);
                        break 'push;
                    }
                }
                cursor = batch.cursor;
            }
            mentions.unregister_push_session(session_id);
        });
    }

    async fn ping(&self, context: RequestContext<RoleServer>) -> Result<(), ErrorData> {
        let cname = client_name(&context);
        let stateful = self.session.initialized.load(Ordering::Acquire);
        if stateful || cname.is_some() {
            self.record_client(cname.as_deref(), stateful);
        }
        Ok(())
    }

    async fn on_custom_request(
        &self,
        request: rmcp::model::CustomRequest,
        _context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::CustomResult, ErrorData> {
        if request.method != super::mentions::WAIT_METHOD {
            return Err(ErrorData::new(
                rmcp::model::ErrorCode::METHOD_NOT_FOUND,
                request.method,
                None,
            ));
        }
        self.session.mention_bridge.store(true, Ordering::Release);
        self.session.cancel.cancel();
        self.mentions.unregister_session(self.session.id);
        self.mentions.unregister_push_session(self.session.id);
        let cursor = request
            .params
            .as_ref()
            .and_then(|p| p.get("cursor"))
            .and_then(|v| v.as_str());
        let name = request.params.as_ref().and_then(|p| p.get("agentName"));
        let name = match name {
            None => "Claude Code", // Bridges from the first channel release omit this field.
            Some(v) => v
                .as_str()
                .filter(|s| valid_listener_name(s))
                .ok_or_else(|| ErrorData::invalid_params("invalid agentName", None))?,
        };
        let batch = self
            .mentions
            .wait(cursor, crate::comments::Author::agent(Some(name)))
            .await;
        Ok(rmcp::model::CustomResult::new(serde_json::json!(batch)))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let cname = client_name(&context);
        if self.session.initialized.load(Ordering::Acquire) {
            self.record_client(cname.as_deref(), true);
        } else if cname.is_some() {
            self.record_client(cname.as_deref(), false);
        }
        Ok(ListToolsResult::with_all_items(tool_list()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let cname = client_name(&context);
        if self.session.initialized.load(Ordering::Acquire) {
            self.record_client(cname.as_deref(), true);
        } else if cname.is_some() {
            self.record_client(cname.as_deref(), false);
        }
        let (reply, rx) = tokio::sync::oneshot::channel();
        let call = Call {
            name: request.name.to_string(),
            args: serde_json::Value::Object(request.arguments.unwrap_or_default()),
            client: cname,
            reply,
        };
        let r = if !(self.dispatch)(call) {
            Err("Sharpener is shutting down".to_string())
        } else {
            match tokio::time::timeout(CALL_TIMEOUT, rx).await {
                Ok(Ok(r)) => r,
                Ok(Err(_)) => Err("Sharpener dropped the call (is it closing?)".into()),
                Err(_) => Err("Sharpener did not answer in time (is a modal dialog open?)".into()),
            }
        };
        Ok(to_result(r).into())
    }
}

/// Add the `Accept` header the streamable HTTP transport requires when a client omits it.
async fn fix_accept(
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::http::header::{ACCEPT, HeaderValue};
    if req.method() == axum::http::Method::POST {
        let accept = req
            .headers()
            .get(ACCEPT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !(accept.contains("application/json") && accept.contains("text/event-stream")) {
            req.headers_mut().insert(
                ACCEPT,
                HeaderValue::from_static("application/json, text/event-stream"),
            );
        }
    }
    next.run(req).await
}

/// The HTTP routes: the MCP endpoint plus a JSON 404 for everything else.
pub fn router(dispatch: Dispatch, ct: CancellationToken) -> axum::Router {
    router_with_mentions(dispatch, ct, Default::default())
}

fn router_with_mentions(
    dispatch: Dispatch,
    ct: CancellationToken,
    mentions: super::mentions::Mentions,
) -> axum::Router {
    let config = StreamableHttpServerConfig::default()
        .enforce_origin_validation()
        .with_max_request_body_bytes(64 << 20)
        .with_cancellation_token(ct);
    let service: StreamableHttpService<SketchServer, LocalSessionManager> =
        StreamableHttpService::new(
            move || {
                let session = SessionGuard::new(mentions.clone());
                Ok(SketchServer {
                    dispatch: dispatch.clone(),
                    mentions: mentions.clone(),
                    session,
                })
            },
            Default::default(),
            config,
        );
    axum::Router::new()
        .nest_service(ENDPOINT, service)
        .fallback(|| async {
            (
                axum::http::StatusCode::NOT_FOUND,
                [(axum::http::header::CONTENT_TYPE, "application/json")],
                format!(
                    "{{\"status\":\"not_found\",\"message\":\"Route not found. The MCP endpoint is {ENDPOINT}.\"}}"
                ),
            )
        })
        .layer(axum::middleware::from_fn(fix_accept))
}

/// A running HTTP server; stops when dropped.
pub struct Running {
    pub port: u16,
    pub mentions: super::mentions::Mentions,
    ct: CancellationToken,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Running {
    pub fn url(&self) -> String {
        super::url(self.port)
    }
    pub fn stop(mut self) {
        self.shutdown();
    }
    fn shutdown(&mut self) {
        self.ct.cancel();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Serve MCP on `127.0.0.1:port` (0 = any free port) from a background thread.
pub fn spawn(port: u16, dispatch: Dispatch) -> Result<Running, String> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AddrInUse {
            format!(
                "port {port} is in use (another Sharpener instance?); set SHARPENER_MCP_PORT to use another"
            )
        } else {
            format!("cannot listen on 127.0.0.1:{port}: {e}")
        }
    })?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let ct = CancellationToken::new();
    let thread_ct = ct.clone();
    let mentions = super::mentions::Mentions::default();
    let server_mentions = mentions.clone();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("sharpener-mcp")
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let thread = std::thread::Builder::new()
        .name("sharpener-mcp-http".into())
        .spawn(move || {
            rt.block_on(async move {
                let listener = match tokio::net::TcpListener::from_std(listener) {
                    Ok(l) => l,
                    Err(e) => {
                        log::error!("mcp: {e}");
                        return;
                    }
                };
                let app = router_with_mentions(dispatch, thread_ct.child_token(), server_mentions);
                if let Err(e) = axum::serve(listener, app)
                    .with_graceful_shutdown(thread_ct.cancelled_owned())
                    .await
                {
                    log::error!("mcp: server stopped: {e}");
                }
            });
        })
        .map_err(|e| e.to_string())?;
    Ok(Running {
        port,
        mentions,
        ct,
        thread: Some(thread),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_deserialize_and_names_are_unique() {
        let tools = tool_list();
        assert!(tools.len() >= 30, "{}", tools.len());
        let mut names: Vec<&str> = tools.iter().map(|t| t.name.as_ref()).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n, "duplicate tool names");
        for t in &tools {
            assert_eq!(
                t.input_schema.get("type").and_then(|v| v.as_str()),
                Some("object")
            );
        }
        // Paper's core write and read tools are present under the same names.
        for name in [
            "get_basic_info",
            "get_selection",
            "get_screenshot",
            "write_html",
            "create_artboard",
            "update_styles",
            "set_text_content",
            "delete_nodes",
            "duplicate_nodes",
            "move_nodes",
            "get_jsx",
            "finish_working_on_nodes",
        ] {
            assert!(names.contains(&name), "missing {name}");
        }
    }
}
