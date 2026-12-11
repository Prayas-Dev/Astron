use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const DEFAULT_RULES_PATH: &str = "config/rules.toml";
pub const DEFAULT_ALIASES_PATH: &str = "config/aliases.toml";

const FILLER_PREFIXES: &[&str] = &["hey astra", "could you", "can you", "i want to", "please"];

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct RulesFile {
    pub synonyms: BTreeMap<String, String>,
    pub rules: Vec<RuleConfig>,
}

impl Default for RulesFile {
    fn default() -> Self {
        let mut synonyms = BTreeMap::new();
        synonyms.insert("launch".to_string(), "open".to_string());
        synonyms.insert("start".to_string(), "open".to_string());
        synonyms.insert("run".to_string(), "open".to_string());

        Self {
            synonyms,
            rules: vec![
                RuleConfig {
                    name: "open_app".to_string(),
                    tool: "app.open".to_string(),
                    patterns: vec!["open {app}".to_string()],
                    synonyms: BTreeMap::new(),
                },
                RuleConfig {
                    name: "close_app".to_string(),
                    tool: "app.close".to_string(),
                    patterns: vec!["close {app}".to_string(), "quit {app}".to_string()],
                    synonyms: BTreeMap::new(),
                },
                RuleConfig {
                    name: "list_windows".to_string(),
                    tool: "window.list".to_string(),
                    patterns: vec!["list windows".to_string(), "show windows".to_string()],
                    synonyms: BTreeMap::new(),
                },
                RuleConfig {
                    name: "switch_workspace".to_string(),
                    tool: "workspace.switch".to_string(),
                    patterns: vec![
                        "go to workspace {n:int}".to_string(),
                        "switch to workspace {n:int}".to_string(),
                        "workspace {n:int}".to_string(),
                    ],
                    synonyms: BTreeMap::new(),
                },
                RuleConfig {
                    name: "set_volume".to_string(),
                    tool: "volume.set".to_string(),
                    patterns: vec![
                        "set volume to {percent:int}".to_string(),
                        "volume {percent:int}".to_string(),
                    ],
                    synonyms: BTreeMap::new(),
                },
                RuleConfig {
                    name: "take_screenshot".to_string(),
                    tool: "screenshot.take".to_string(),
                    patterns: vec!["take screenshot".to_string(), "screenshot".to_string()],
                    synonyms: BTreeMap::new(),
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuleConfig {
    pub name: String,
    pub tool: String,
    pub patterns: Vec<String>,
    #[serde(default)]
    pub synonyms: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RouteCandidate {
    pub tool: String,
    pub args: serde_json::Value,
    pub confidence: f32,
    pub rule: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RouteResult {
    Matched {
        tool: String,
        args: serde_json::Value,
        confidence: f32,
        rule: String,
    },
    Ambiguous(Vec<RouteCandidate>),
    NoMatch,
}

#[derive(Debug, Clone)]
enum PatternToken {
    Literal(String),
    TextSlot(String),
    IntSlot(String),
}

#[derive(Debug, Clone)]
struct CompiledRule {
    name: String,
    tool: String,
    patterns: Vec<Vec<PatternToken>>,
    synonyms: BTreeMap<String, String>,
}

pub struct Router {
    rules: Vec<CompiledRule>,
    global_synonyms: BTreeMap<String, String>,
    aliases: BTreeMap<String, String>,
}

impl Router {
    pub fn load_default() -> Self {
        Self::load_from_paths(
            Path::new(DEFAULT_RULES_PATH),
            Path::new(DEFAULT_ALIASES_PATH),
        )
    }

    pub fn load_from_paths(rules_path: &Path, aliases_path: &Path) -> Self {
        let rules_file = fs::read_to_string(rules_path)
            .ok()
            .and_then(|s| toml::from_str::<RulesFile>(&s).ok())
            .unwrap_or_default();

        let aliases = fs::read_to_string(aliases_path)
            .ok()
            .and_then(|s| toml::from_str::<BTreeMap<String, String>>(&s).ok())
            .unwrap_or_else(default_aliases);

        Self::from_config(rules_file, aliases)
    }

    pub fn from_config(rules_file: RulesFile, aliases: BTreeMap<String, String>) -> Self {
        let global_synonyms = rules_file
            .synonyms
            .into_iter()
            .map(|(k, v)| (k.to_ascii_lowercase(), v.to_ascii_lowercase()))
            .collect();

        let rules = rules_file
            .rules
            .into_iter()
            .map(|r| CompiledRule {
                name: r.name,
                tool: r.tool,
                patterns: r
                    .patterns
                    .iter()
                    .map(|p| compile_pattern(p))
                    .filter(|p| !p.is_empty())
                    .collect(),
                synonyms: r
                    .synonyms
                    .into_iter()
                    .map(|(k, v)| (k.to_ascii_lowercase(), v.to_ascii_lowercase()))
                    .collect(),
            })
            .collect();

        let normalized_aliases = aliases
            .into_iter()
            .map(|(k, v)| (k.to_ascii_lowercase(), v))
            .collect();

        Self {
            rules,
            global_synonyms,
            aliases: normalized_aliases,
        }
    }

    /// Routes trusted user input text to a proposed tool action.
    ///
    /// SECURITY: Router input MUST be user text only — never file, web, or screen content.
    /// The router only proposes an action; it never executes tools or touches permissions.
    pub fn route(&self, input: &str) -> RouteResult {
        let tokens = normalize_to_tokens(input);
        if tokens.is_empty() {
            return RouteResult::NoMatch;
        }

        let mut by_tool: BTreeMap<String, RouteCandidate> = BTreeMap::new();

        for rule in &self.rules {
            let rewritten = apply_synonyms(&tokens, &self.global_synonyms, &rule.synonyms);
            for pattern in &rule.patterns {
                if let Some(mut args) = match_pattern(pattern, &rewritten) {
                    self.apply_app_alias(&mut args);
                    by_tool.entry(rule.tool.clone()).or_insert(RouteCandidate {
                        tool: rule.tool.clone(),
                        args,
                        confidence: 1.0,
                        rule: rule.name.clone(),
                    });
                    break;
                }
            }
        }

        match by_tool.len() {
            0 => RouteResult::NoMatch,
            1 => {
                let c = by_tool.into_values().next().expect("one candidate");
                RouteResult::Matched {
                    tool: c.tool,
                    args: c.args,
                    confidence: c.confidence,
                    rule: c.rule,
                }
            }
            _ => RouteResult::Ambiguous(by_tool.into_values().collect()),
        }
    }

    fn apply_app_alias(&self, args: &mut serde_json::Value) {
        if let Some(obj) = args.as_object_mut() {
            if let Some(app_val) = obj.get_mut("app") {
                if let Some(app_str) = app_val.as_str() {
                    if let Some(mapped) = self.aliases.get(&app_str.to_ascii_lowercase()) {
                        *app_val = serde_json::Value::String(mapped.clone());
                    }
                }
            }
        }
    }
}

fn default_aliases() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert("browser".to_string(), "firefox".to_string());
    map.insert("term".to_string(), "kitty".to_string());
    map
}

fn normalize_to_tokens(input: &str) -> Vec<String> {
    let mut cleaned = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_alphanumeric() || ch.is_whitespace() || ch == '-' || ch == '_' {
            for lc in ch.to_lowercase() {
                cleaned.push(lc);
            }
        } else {
            cleaned.push(' ');
        }
    }

    let mut collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    loop {
        let mut stripped = false;
        for prefix in FILLER_PREFIXES {
            if collapsed == *prefix {
                collapsed.clear();
                stripped = true;
                break;
            }
            if let Some(rest) = collapsed.strip_prefix(prefix) {
                if let Some(after_space) = rest.strip_prefix(' ') {
                    collapsed = after_space.to_string();
                    stripped = true;
                    break;
                }
            }
        }
        if !stripped {
            break;
        }
    }

    collapsed.split_whitespace().map(str::to_string).collect()
}

fn apply_synonyms(
    tokens: &[String],
    global: &BTreeMap<String, String>,
    rule_local: &BTreeMap<String, String>,
) -> Vec<String> {
    tokens
        .iter()
        .map(|tok| {
            rule_local
                .get(tok)
                .or_else(|| global.get(tok))
                .cloned()
                .unwrap_or_else(|| tok.clone())
        })
        .collect()
}

fn compile_pattern(pattern: &str) -> Vec<PatternToken> {
    pattern
        .split_whitespace()
        .map(|raw| {
            if let Some(inner) = raw.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                if let Some(name) = inner.strip_suffix(":int") {
                    PatternToken::IntSlot(name.to_string())
                } else {
                    PatternToken::TextSlot(inner.to_string())
                }
            } else {
                PatternToken::Literal(raw.to_ascii_lowercase())
            }
        })
        .collect()
}

fn match_pattern(pattern: &[PatternToken], tokens: &[String]) -> Option<serde_json::Value> {
    let mut map = serde_json::Map::new();
    if match_recursive(pattern, tokens, &mut map) {
        Some(serde_json::Value::Object(map))
    } else {
        None
    }
}

fn match_recursive(
    pattern: &[PatternToken],
    tokens: &[String],
    out: &mut serde_json::Map<String, serde_json::Value>,
) -> bool {
    let Some((first, rest_pat)) = pattern.split_first() else {
        return tokens.is_empty();
    };

    match first {
        PatternToken::Literal(lit) => {
            let Some((tok, rest_tok)) = tokens.split_first() else {
                return false;
            };
            tok == lit && match_recursive(rest_pat, rest_tok, out)
        }
        PatternToken::IntSlot(name) => {
            let Some((tok, rest_tok)) = tokens.split_first() else {
                return false;
            };
            let Ok(num) = tok.parse::<i64>() else {
                return false;
            };
            out.insert(name.clone(), serde_json::json!(num));
            match_recursive(rest_pat, rest_tok, out)
        }
        PatternToken::TextSlot(name) => {
            if tokens.is_empty() {
                return false;
            }
            for split_at in (1..=tokens.len()).rev() {
                let mut branch_map = out.clone();
                if match_recursive(rest_pat, &tokens[split_at..], &mut branch_map) {
                    let captured = tokens[..split_at].join(" ");
                    branch_map.insert(name.clone(), serde_json::Value::String(captured));
                    *out = branch_map;
                    return true;
                }
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("astra_rt_{label}_{}_{n}", std::process::id()));
            fs::create_dir_all(&path).expect("create test dir");
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn default_router() -> Router {
        Router::from_config(RulesFile::default(), default_aliases())
    }

    // a. "open firefox", "please open firefox", "launch firefox" -> app.open {app: firefox}
    #[test]
    fn open_phrases_and_synonyms_route_to_app_open() {
        let router = default_router();
        for phrase in ["open firefox", "please open firefox", "launch firefox"] {
            assert_eq!(
                router.route(phrase),
                RouteResult::Matched {
                    tool: "app.open".to_string(),
                    args: serde_json::json!({"app": "firefox"}),
                    confidence: 1.0,
                    rule: "open_app".to_string(),
                },
                "failed for phrase: {phrase}"
            );
        }
    }

    // b. alias: "open browser" -> firefox
    #[test]
    fn alias_maps_browser_to_firefox() {
        let router = default_router();
        assert_eq!(
            router.route("open browser"),
            RouteResult::Matched {
                tool: "app.open".to_string(),
                args: serde_json::json!({"app": "firefox"}),
                confidence: 1.0,
                rule: "open_app".to_string(),
            }
        );
    }

    // c. "set volume to 30" -> volume.set {percent: 30}; "set volume to abc" -> not matched as volume.set
    #[test]
    fn int_slot_matches_number_and_rejects_non_number() {
        let router = default_router();
        assert_eq!(
            router.route("set volume to 30"),
            RouteResult::Matched {
                tool: "volume.set".to_string(),
                args: serde_json::json!({"percent": 30}),
                confidence: 1.0,
                rule: "set_volume".to_string(),
            }
        );
        assert_eq!(router.route("set volume to abc"), RouteResult::NoMatch);
    }

    // d. "go to workspace 3" -> workspace.switch {n: 3}
    #[test]
    fn workspace_switch_routes_integer() {
        let router = default_router();
        assert_eq!(
            router.route("go to workspace 3"),
            RouteResult::Matched {
                tool: "workspace.switch".to_string(),
                args: serde_json::json!({"n": 3}),
                confidence: 1.0,
                rule: "switch_workspace".to_string(),
            }
        );
    }

    // e. gibberish -> NoMatch
    #[test]
    fn gibberish_returns_no_match() {
        let router = default_router();
        assert_eq!(router.route("blargle florp 999 xyz"), RouteResult::NoMatch);
    }

    // f. two conflicting rules -> Ambiguous
    #[test]
    fn two_conflicting_rules_return_ambiguous() {
        let rules = RulesFile {
            synonyms: BTreeMap::new(),
            rules: vec![
                RuleConfig {
                    name: "r1".to_string(),
                    tool: "app.open".to_string(),
                    patterns: vec!["zap {app}".to_string()],
                    synonyms: BTreeMap::new(),
                },
                RuleConfig {
                    name: "r2".to_string(),
                    tool: "app.close".to_string(),
                    patterns: vec!["zap {app}".to_string()],
                    synonyms: BTreeMap::new(),
                },
            ],
        };
        let router = Router::from_config(rules, BTreeMap::new());
        match router.route("zap kitty") {
            RouteResult::Ambiguous(candidates) => assert_eq!(candidates.len(), 2),
            other => panic!("expected Ambiguous, got {other:?}"),
        }
    }

    // g. missing rules.toml -> defaults load
    #[test]
    fn missing_rules_toml_loads_defaults() {
        let dir = TestDir::new("missing_rules");
        let router =
            Router::load_from_paths(&dir.0.join("rules.toml"), &dir.0.join("aliases.toml"));
        assert_eq!(
            router.route("open browser"),
            RouteResult::Matched {
                tool: "app.open".to_string(),
                args: serde_json::json!({"app": "firefox"}),
                confidence: 1.0,
                rule: "open_app".to_string(),
            }
        );
    }
}
