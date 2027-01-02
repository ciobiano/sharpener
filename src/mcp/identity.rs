//! Agent identity detection: turn generic MCP client names (`rmcp`, `mcp-client`, `agent`)
//! into the actual harness or model name when possible.

const GENERIC_NAMES: &[&str] = &[
    "",
    "agent",
    "unknown",
    "rmcp",
    "mcp",
    "mcp-client",
    "mcp_client",
    "mcp client",
    "mcp-server",
    "mcp_server",
    "mcp server",
    "mcp-bridge",
    "mcp_bridge",
    "client",
    "stdio",
    "http",
    "default",
    "anonymous",
    "none",
    "sharpener-mcp",
    "sharpener-mention-bridge",
    "sharpener-mcp-tool-forwarder",
];

const TRANSPORT_SUFFIXES: &[&str] = &[
    "-mcp-client",
    "_mcp_client",
    " mcp client",
    "-mcp-server",
    "_mcp_server",
    " mcp server",
    "-mcp",
    "_mcp",
    "-acp",
    "_acp",
    "-bridge",
    "_bridge",
    "-client",
    "_client",
];

/// Known agent harnesses and apps, matched case-insensitively after stripping transport suffixes.
const HARNESS_NAMES: &[(&[&str], &str)] = &[
    (
        &[
            "claude-code",
            "claude_code",
            "claude code",
            "claudecode",
            "claude-cli",
            "claude_cli",
        ],
        "Claude Code",
    ),
    (
        &[
            "claude",
            "claude-desktop",
            "claude_desktop",
            "claude desktop",
        ],
        "Claude",
    ),
    (
        &[
            "codex",
            "codex-cli",
            "codex_cli",
            "codex cli",
            "openai-codex",
            "openai_codex",
        ],
        "Codex",
    ),
    (&["gemini-cli", "gemini_cli", "gemini cli"], "Gemini CLI"),
    (&["gemini"], "Gemini"),
    (&["antigravity", "agy"], "Antigravity"),
    (&["t3-code", "t3_code", "t3 code", "t3code"], "T3 Code"),
    (&["cursor"], "Cursor"),
    (
        &["deepseek", "deep-seek", "deep_seek", "deep seek"],
        "DeepSeek",
    ),
    (&["windsurf", "codeium"], "Windsurf"),
    (
        &["opencode", "open-code", "open_code", "open code"],
        "OpenCode",
    ),
    (&["aider"], "Aider"),
    (&["zed"], "Zed"),
    (&["cline"], "Cline"),
    (&["roo-code", "roo_code", "roo code", "roocode"], "Roo Code"),
    (
        &[
            "github-copilot",
            "github_copilot",
            "github copilot",
            "copilot",
        ],
        "GitHub Copilot",
    ),
    (
        &[
            "vscode",
            "vs-code",
            "vs_code",
            "vs code",
            "visual-studio-code",
            "visual studio code",
        ],
        "VS Code",
    ),
    (
        &["continue", "continuedev", "continue-dev", "continue_dev"],
        "Continue",
    ),
    (&["goose"], "Goose"),
    (&["amp"], "Amp"),
    (&["kiro"], "Kiro"),
    (&["junie"], "Junie"),
];

const IGNORED_USER_AGENTS: &[&str] = &[
    "reqwest",
    "curl",
    "python",
    "node",
    "undici",
    "go-http-client",
    "rmcp",
    "mozilla",
    "axios",
    "fetch",
    "http",
    "okhttp",
    "libcurl",
];

/// Returns true when a client name carries no useful harness or model identity.
pub fn is_generic_name(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    GENERIC_NAMES.contains(&lower.as_str())
}

/// Returns true when the name refers to Claude Code or the Claude desktop/CLI harness.
pub fn is_claude_harness(name: &str) -> bool {
    matches!(
        canonical_agent_name(name).as_deref(),
        Some("Claude Code" | "Claude")
    )
}

fn strip_transport_suffix(raw: &str) -> &str {
    let mut s = raw.trim();
    loop {
        let lower = s.to_ascii_lowercase();
        let mut changed = false;
        for suffix in TRANSPORT_SUFFIXES {
            if lower.ends_with(suffix) && s.len() > suffix.len() {
                s = s[..s.len() - suffix.len()].trim_end();
                changed = true;
                break;
            }
        }
        if !changed {
            return s;
        }
    }
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn is_date_stamp(tokens: &[&str]) -> usize {
    if let Some(&last) = tokens.last()
        && last.len() == 8
        && is_digits(last)
        && (last.starts_with("202") || last.starts_with("203"))
    {
        return 1;
    }
    if tokens.len() >= 3 {
        let [y, m, d] = [
            tokens[tokens.len() - 3],
            tokens[tokens.len() - 2],
            tokens[tokens.len() - 1],
        ];
        if y.len() == 4
            && is_digits(y)
            && m.len() == 2
            && is_digits(m)
            && d.len() == 2
            && is_digits(d)
        {
            return 3;
        }
    }
    0
}

fn title_word(w: &str) -> String {
    match w.to_ascii_lowercase().as_str() {
        "cli" => "CLI".into(),
        "ai" => "AI".into(),
        "api" => "API".into(),
        "ide" => "IDE".into(),
        "gpt" => "GPT".into(),
        "llm" => "LLM".into(),
        "mcp" => "MCP".into(),
        "vs" => "VS".into(),
        "deepseek" => "DeepSeek".into(),
        "opencode" => "OpenCode".into(),
        "openai" => "OpenAI".into(),
        "github" => "GitHub".into(),
        _ => {
            let mut cs = w.chars();
            cs.next()
                .map(|f| f.to_uppercase().chain(cs).collect::<String>())
                .unwrap_or_default()
        }
    }
}

/// Format a model slug such as `claude-sonnet-4-5`, `gpt-5.2-codex`, `gemini-2.5-pro`, or
/// `deepseek-r1` into a readable display name. Returns `None` if `raw` does not look like a
/// known model family slug.
pub fn format_model_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Drop provider prefix like `anthropic/claude-sonnet-4-5`.
    let slug = trimmed.rsplit('/').next().unwrap_or(trimmed).trim();
    let lower = slug.to_ascii_lowercase();
    let is_model_family = lower.starts_with("claude-3")
        || lower.starts_with("claude-4")
        || lower.starts_with("claude-sonnet")
        || lower.starts_with("claude-opus")
        || lower.starts_with("claude-haiku")
        || lower.starts_with("gpt-")
        || lower.starts_with("o1")
        || lower.starts_with("o3")
        || lower.starts_with("o4")
        || lower.starts_with("gemini-1")
        || lower.starts_with("gemini-2")
        || lower.starts_with("gemini-3")
        || lower.starts_with("gemini-pro-")
        || lower.starts_with("gemini-flash-")
        || lower.starts_with("deepseek-r")
        || lower.starts_with("deepseek-v")
        || lower.starts_with("deepseek-chat")
        || lower.starts_with("deepseek-coder")
        || lower.starts_with("deepseek-reasoner")
        || lower.starts_with("qwen-")
        || lower.starts_with("qwen2")
        || lower.starts_with("qwen3")
        || lower.starts_with("llama-")
        || lower.starts_with("grok-")
        || lower.starts_with("mistral-")
        || lower.starts_with("sonnet-")
        || lower.starts_with("opus-")
        || lower.starts_with("haiku-");
    if !is_model_family {
        return None;
    }
    // Guard against matching `o1-something-weird` unless it is an exact OpenAI o-series model.
    if (lower.starts_with("o1") || lower.starts_with("o3") || lower.starts_with("o4"))
        && lower.len() > 2
        && !lower[2..].starts_with('-')
    {
        return None;
    }

    let raw_tokens: Vec<&str> = slug.split(['-', '_']).filter(|t| !t.is_empty()).collect();
    let trim_tail = is_date_stamp(&raw_tokens);
    let tokens = &raw_tokens[..raw_tokens.len() - trim_tail];
    if tokens.is_empty() {
        return None;
    }

    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let tok = tokens[i];
        let tl = tok.to_ascii_lowercase();
        if tl == "gpt" && i + 1 < tokens.len() {
            parts.push(format!("GPT-{}", tokens[i + 1]));
            i += 2;
            continue;
        }
        if matches!(tl.as_str(), "o1" | "o3" | "o4") {
            parts.push(tl);
            i += 1;
            continue;
        }
        if matches!(tl.as_str(), "r1" | "r2" | "v2" | "v3" | "v4") {
            parts.push(tl.to_ascii_uppercase());
            i += 1;
            continue;
        }
        if is_digits(tok)
            && i + 1 < tokens.len()
            && is_digits(tokens[i + 1])
            && tok.len() <= 2
            && tokens[i + 1].len() <= 2
        {
            parts.push(format!("{tok}.{}", tokens[i + 1]));
            i += 2;
            continue;
        }
        if tl.ends_with('o') && tl.len() == 2 && tl.as_bytes()[0].is_ascii_digit() {
            parts.push(tl);
            i += 1;
            continue;
        }
        if tl.ends_with('b')
            && tl.len() >= 2
            && tl[..tl.len() - 1].bytes().all(|b| b.is_ascii_digit())
        {
            parts.push(format!("{}B", &tl[..tl.len() - 1]));
            i += 1;
            continue;
        }
        parts.push(title_word(tok));
        i += 1;
    }
    Some(parts.join(" "))
}

/// Normalize a raw MCP client name, harness identifier, or model slug into a readable name.
/// Returns `None` for empty or generic names (`rmcp`, `mcp-client`, `agent`, etc.).
pub fn canonical_agent_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if is_generic_name(trimmed) {
        return None;
    }
    let stripped = strip_transport_suffix(trimmed);
    if is_generic_name(stripped) {
        return None;
    }
    let lower = stripped.to_ascii_lowercase();
    for (aliases, display) in HARNESS_NAMES {
        if aliases.contains(&lower.as_str()) {
            return Some((*display).to_owned());
        }
    }
    if let Some(model) = format_model_name(stripped) {
        return Some(model);
    }
    if stripped.contains(' ') || stripped.chars().any(|ch| ch.is_uppercase()) {
        return Some(stripped.to_owned());
    }
    let formatted = stripped
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(title_word)
        .collect::<Vec<_>>()
        .join(" ");
    (!formatted.is_empty()).then_some(formatted)
}

/// Convert a display or raw agent name into a stable `agent:<slug>` id.
pub fn agent_slug(name: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = true;
    for ch in name.chars() {
        if ch.is_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    slug.trim_matches('-').to_owned()
}

/// Extract an agent harness or model name from HTTP headers on an MCP request.
pub fn from_http_headers(headers: &axum::http::HeaderMap) -> Option<String> {
    for key in ["x-agent-name", "x-mcp-client", "x-model", "x-agent-model"] {
        if let Some(val) = headers.get(key).and_then(|v| v.to_str().ok())
            && let Some(name) = canonical_agent_name(val)
        {
            return Some(name);
        }
    }
    if let Some(ua) = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
    {
        let lower = ua.to_ascii_lowercase();
        if let Some(found) = detect_harness_in_cmdline(&lower) {
            return Some(found);
        }
        let first = ua.split('/').next().unwrap_or("").trim();
        let first_lower = first.to_ascii_lowercase();
        if !first.is_empty()
            && !IGNORED_USER_AGENTS
                .iter()
                .any(|ignored| first_lower.starts_with(ignored))
            && let Some(name) = canonical_agent_name(first)
        {
            return Some(name);
        }
    }
    None
}

/// Detect the calling harness or model from environment variables via `get`.
pub fn detect_from_env(mut get: impl FnMut(&str) -> Option<String>) -> Option<String> {
    let present = |val: Option<String>| {
        val.map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty() && s != "0" && !s.eq_ignore_ascii_case("false"))
    };

    if let Some(explicit) = present(get("SHARPENER_AGENT_NAME"))
        && let Some(name) = canonical_agent_name(&explicit)
    {
        return Some(name);
    }

    const HARNESS_VARS: &[(&[&str], &str)] = &[
        (
            &["CLAUDECODE", "CLAUDE_CODE", "CLAUDE_CODE_ENTRYPOINT"],
            "Claude Code",
        ),
        (
            &[
                "CODEX_CI",
                "CODEX_SANDBOX",
                "CODEX_THREAD_ID",
                "CODEX_MANAGED_BY_NPM",
                "OPENAI_CODEX",
            ],
            "Codex",
        ),
        (
            &[
                "ANTIGRAVITY_CLI",
                "ANTIGRAVITY_AGENT",
                "ANTIGRAVITY_VERSION",
                "ANTIGRAVITY_CONVERSATION_ID",
                "AGY_CLI",
            ],
            "Antigravity",
        ),
        (&["GEMINI_CLI", "GEMINI_CLI_VERSION"], "Gemini CLI"),
        (&["T3_CODE", "T3_THREAD_ID", "T3_AGENT_ID"], "T3 Code"),
        (&["CURSOR_AGENT", "CURSOR_TRACE_ID", "CURSOR_CLI"], "Cursor"),
        (&["OPENCODE", "OPENCODE_BIN_PATH"], "OpenCode"),
        (&["WINDSURF_SESSION_ID"], "Windsurf"),
        (&["CLINE_ACTIVE"], "Cline"),
        (&["ROO_CODE"], "Roo Code"),
        (&["GOOSE_PROVIDER", "GOOSE_MODEL"], "Goose"),
        (&["AMP_CURRENT_THREAD_ID"], "Amp"),
        (&["DEEPSEEK_CLI"], "DeepSeek"),
    ];
    for (vars, label) in HARNESS_VARS {
        if vars.iter().any(|k| present(get(k)).is_some()) {
            return Some((*label).to_owned());
        }
    }

    for key in [
        "SHARPENER_AGENT_MODEL",
        "ANTHROPIC_MODEL",
        "CLAUDE_MODEL",
        "OPENAI_MODEL",
        "CODEX_MODEL",
        "GEMINI_MODEL",
        "DEEPSEEK_MODEL",
        "AIDER_MODEL",
        "LLM_MODEL",
        "MODEL",
    ] {
        if let Some(val) = present(get(key))
            && let Some(name) = format_model_name(&val).or_else(|| canonical_agent_name(&val))
        {
            return Some(name);
        }
    }
    None
}

/// Detect the calling harness or model from the current process environment.
pub fn detect_env() -> Option<String> {
    detect_from_env(|k| std::env::var(k).ok())
}

/// Scan a process command line (or user-agent string) for a known agent harness name.
pub fn detect_harness_in_cmdline(cmdline: &str) -> Option<String> {
    let lower = cmdline.to_ascii_lowercase();
    const ORDERED_MARKERS: &[(&[&str], &str)] = &[
        (&["claude-code", "claudecode", "claude code"], "Claude Code"),
        (&["gemini-cli", "gemini cli"], "Gemini CLI"),
        (&["t3-code", "t3code", "t3 code"], "T3 Code"),
        (&["roo-code", "roocode", "roo code"], "Roo Code"),
        (&["github-copilot", "copilot"], "GitHub Copilot"),
        (&["antigravity"], "Antigravity"),
        (&["opencode"], "OpenCode"),
        (&["windsurf"], "Windsurf"),
        (&["deepseek"], "DeepSeek"),
        (&["cursor"], "Cursor"),
        (&["aider"], "Aider"),
        (&["cline"], "Cline"),
        (&["goose"], "Goose"),
        (&["kiro"], "Kiro"),
        (&["junie"], "Junie"),
        (&["codex"], "Codex"),
        (&["claude"], "Claude Code"),
        (&["gemini"], "Gemini CLI"),
        (&["zed"], "Zed"),
    ];
    let tokens: Vec<&str> = lower
        .split(|c: char| {
            c.is_whitespace()
                || c == '/'
                || c == '\\'
                || c == ':'
                || c == '='
                || c == '"'
                || c == '\''
        })
        .filter(|t| !t.is_empty())
        .collect();
    for (patterns, display) in ORDERED_MARKERS {
        for pat in *patterns {
            if pat.contains(' ') || pat.contains('-') {
                if lower.contains(pat) {
                    return Some((*display).to_owned());
                }
            } else if tokens.iter().any(|tok| {
                let base = tok
                    .strip_suffix(".exe")
                    .or_else(|| tok.strip_suffix(".js"))
                    .or_else(|| tok.strip_suffix(".mjs"))
                    .or_else(|| tok.strip_suffix(".cjs"))
                    .unwrap_or(tok);
                base == *pat
                    || base.starts_with(&format!("{pat}-"))
                    || base.ends_with(&format!("-{pat}"))
            }) {
                return Some((*display).to_owned());
            }
        }
    }
    None
}

/// Detect the local agent harness hosting this process (env vars first, then Unix parent chain).
pub fn detect_local_harness() -> Option<String> {
    if let Some(name) = detect_env() {
        return Some(name);
    }
    #[cfg(unix)]
    {
        let mut pid = std::process::id();
        for _ in 0..6 {
            let out = std::process::Command::new("ps")
                .args(["-o", "ppid=,comm=,args=", "-p", &pid.to_string()])
                .output()
                .ok()?;
            if !out.status.success() {
                break;
            }
            let line = String::from_utf8_lossy(&out.stdout);
            let line = line.trim();
            if line.is_empty() {
                break;
            }
            let mut parts = line.split_whitespace();
            let ppid: u32 = parts.next()?.parse().ok()?;
            let rest = line.split_once(char::is_whitespace).map_or("", |(_, r)| r);
            if let Some(name) = detect_harness_in_cmdline(rest) {
                return Some(name);
            }
            if ppid <= 1 || ppid == pid {
                break;
            }
            pid = ppid;
        }
    }
    None
}

/// Resolve the best non-generic agent name from handshake clientInfo, HTTP headers, and a local
/// harness hint.
pub fn resolve_client_name(
    raw_name: Option<&str>,
    headers: Option<&axum::http::HeaderMap>,
    local_hint: Option<&str>,
) -> Option<String> {
    if let Some(raw) = raw_name
        && let Some(name) = canonical_agent_name(raw)
    {
        return Some(name);
    }
    if let Some(h) = headers
        && let Some(name) = from_http_headers(h)
    {
        return Some(name);
    }
    if let Some(hint) = local_hint
        && let Some(name) = canonical_agent_name(hint)
    {
        return Some(name);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn generic_names_are_rejected() {
        for raw in [
            "",
            "   ",
            "agent",
            "Agent",
            "unknown",
            "rmcp",
            "Rmcp",
            "mcp-client",
            "mcp_client",
            "MCP Client",
            "sharpener-mention-bridge",
        ] {
            assert!(is_generic_name(raw), "{raw:?} should be generic");
            assert_eq!(canonical_agent_name(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn canonical_names_map_harnesses_and_strip_transport_suffixes() {
        let cases = [
            ("claude-code", "Claude Code"),
            ("claude-code-mcp-client", "Claude Code"),
            ("claude", "Claude"),
            ("codex-mcp-client", "Codex"),
            ("openai-codex", "Codex"),
            ("gemini-cli", "Gemini CLI"),
            ("gemini-cli-acp", "Gemini CLI"),
            ("antigravity", "Antigravity"),
            ("agy", "Antigravity"),
            ("t3-code", "T3 Code"),
            ("cursor", "Cursor"),
            ("deepseek", "DeepSeek"),
            ("windsurf", "Windsurf"),
            ("opencode", "OpenCode"),
            ("aider", "Aider"),
            ("zed", "Zed"),
            ("cline", "Cline"),
            ("roo-code", "Roo Code"),
            ("github-copilot", "GitHub Copilot"),
            ("vscode", "VS Code"),
            ("continue", "Continue"),
            ("goose", "Goose"),
            ("amp", "Amp"),
            ("kiro", "Kiro"),
            ("junie", "Junie"),
            ("test-agent", "Test Agent"),
            ("my-helper-cli", "My Helper CLI"),
            ("Custom Bot", "Custom Bot"),
        ];
        for (raw, want) in cases {
            assert_eq!(canonical_agent_name(raw).as_deref(), Some(want), "{raw}");
        }
        assert!(is_claude_harness("claude-code"));
        assert!(is_claude_harness("Claude"));
        assert!(!is_claude_harness("Antigravity"));
        assert!(!is_claude_harness("claude-sonnet-4-5"));
    }

    #[test]
    fn model_slugs_format_cleanly() {
        let cases = [
            ("claude-sonnet-4-5-20250929", "Claude Sonnet 4.5"),
            ("anthropic/claude-opus-4-6", "Claude Opus 4.6"),
            ("gpt-5.2-codex", "GPT-5.2 Codex"),
            ("gpt-4o", "GPT-4o"),
            ("o3-mini", "o3 Mini"),
            ("gemini-2.5-pro", "Gemini 2.5 Pro"),
            ("deepseek-r1", "DeepSeek R1"),
            ("qwen-2.5-coder", "Qwen 2.5 Coder"),
        ];
        for (raw, want) in cases {
            assert_eq!(format_model_name(raw).as_deref(), Some(want), "{raw}");
        }
    }

    #[test]
    fn http_headers_and_user_agent_resolve_identity() {
        let mut h = axum::http::HeaderMap::new();
        h.insert("user-agent", "reqwest/0.12".parse().unwrap());
        assert_eq!(from_http_headers(&h), None);

        h.insert("x-model", "gemini-2.5-flash".parse().unwrap());
        assert_eq!(from_http_headers(&h).as_deref(), Some("Gemini 2.5 Flash"));

        h.insert("x-agent-name", "codex-mcp-client".parse().unwrap());
        assert_eq!(from_http_headers(&h).as_deref(), Some("Codex"));

        let mut ua = axum::http::HeaderMap::new();
        ua.insert("user-agent", "Cursor/1.4.0".parse().unwrap());
        assert_eq!(from_http_headers(&ua).as_deref(), Some("Cursor"));
    }

    #[test]
    fn env_detection_prefers_override_then_harness_then_model() {
        let m = env_map(&[
            ("SHARPENER_AGENT_NAME", "my-custom-agent"),
            ("CLAUDECODE", "1"),
        ]);
        assert_eq!(
            detect_from_env(|k| m.get(k).cloned()).as_deref(),
            Some("My Custom Agent")
        );

        let m = env_map(&[("ANTIGRAVITY_CLI", "1"), ("OPENAI_MODEL", "gpt-5")]);
        assert_eq!(
            detect_from_env(|k| m.get(k).cloned()).as_deref(),
            Some("Antigravity")
        );

        let m = env_map(&[("GEMINI_MODEL", "gemini-2.5-pro")]);
        assert_eq!(
            detect_from_env(|k| m.get(k).cloned()).as_deref(),
            Some("Gemini 2.5 Pro")
        );

        let m = env_map(&[("ANTIGRAVITY_CLI", "0")]);
        assert_eq!(detect_from_env(|k| m.get(k).cloned()), None);
    }

    #[test]
    fn cmdline_scanning_finds_harnesses() {
        assert_eq!(
            detect_harness_in_cmdline("/opt/homebrew/bin/codex mcp").as_deref(),
            Some("Codex")
        );
        assert_eq!(
            detect_harness_in_cmdline("node /Users/me/.local/share/claude-code/cli.js").as_deref(),
            Some("Claude Code")
        );
        assert_eq!(
            detect_harness_in_cmdline("/Applications/Antigravity.app/Contents/MacOS/antigravity")
                .as_deref(),
            Some("Antigravity")
        );
        assert_eq!(
            detect_harness_in_cmdline("/usr/bin/gemini-cli --stdio").as_deref(),
            Some("Gemini CLI")
        );
        assert_eq!(
            detect_harness_in_cmdline("/bin/zsh -lc sharpener-mcp"),
            None
        );
    }

    #[test]
    fn resolve_falls_back_from_generic_name_to_headers_then_local_hint() {
        let mut h = axum::http::HeaderMap::new();
        h.insert("x-agent-name", "deepseek".parse().unwrap());
        assert_eq!(
            resolve_client_name(Some("rmcp"), Some(&h), Some("Antigravity")).as_deref(),
            Some("DeepSeek")
        );
        assert_eq!(
            resolve_client_name(Some("rmcp"), None, Some("Antigravity")).as_deref(),
            Some("Antigravity")
        );
        assert_eq!(
            resolve_client_name(Some("cursor"), Some(&h), Some("Antigravity")).as_deref(),
            Some("Cursor")
        );
    }
}
