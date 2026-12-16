use super::*;

const CLAUDE_LIST: &str = r#"[
  {"id":"demo-kit@demo-market","version":"0.3.0","scope":"user","enabled":true,
   "installPath":"/Users/demo/.claude/plugins/cache/demo-market/demo-kit/0.3.0",
   "mcpServers":{"notes":{"command":"node","args":["s.js"]}},"newField":{"x":1}},
  {"id":"spinner@builtin","version":"unknown","enabled":false,"summary":"Words\u200b by the spinner"},
  {"version":"1.0.0"},
  {"id":"bare"}
]"#;

const CLAUDE_DETAILS: &str = "demo-kit 0.3.0
  Description: A made-up kit\u{202E} for tests
  Source: demo-kit@demo-market

Component inventory
  Skills (2)  hi, tidy
  Agents (0)
  Hooks (1)  PreToolUse  (harness-only, no model context cost)
  MCP servers (2)  notes, google calendar  (tool schemas resolved at runtime; not counted)
  LSP servers (0)

Projected token cost
  Always-on:   ~2,599 tok   added to every session

Per-component (rounded)
  component  always-on  on-invoke
  tidy            ~230      ~2.7k
  hi              < 20       < 20

  On-invoke cost is paid each time a skill or agent fires.
";

#[test]
fn claude_list_keeps_what_it_knows_and_skips_entries_with_no_id() {
    let plugins = claude_list(CLAUDE_LIST).unwrap();
    // The entry with no id is skipped. One with only an id is kept bare.
    assert_eq!(plugins.len(), 3);
    assert_eq!(plugins[2].name, "bare");
    assert_eq!(
        (plugins[2].version.as_ref(), plugins[2].enabled),
        (None, None)
    );
    let kit = &plugins[0];
    assert_eq!(kit.id, "demo-kit@demo-market");
    assert_eq!(kit.name, "demo-kit");
    assert_eq!(kit.version.as_deref(), Some("0.3.0"));
    assert_eq!(kit.source.as_deref(), Some("demo-market"));
    assert_eq!(kit.enabled, Some(true));
    assert_eq!(kit.parts.mcp, Some(vec![String::from("notes")]));
    // Not in the list: left unknown, not guessed.
    assert_eq!(kit.parts.skills, None);
    assert_eq!(kit.always_on, None);
    let spinner = &plugins[1];
    assert_eq!(spinner.version, None);
    assert_eq!(spinner.enabled, Some(false));
    assert_eq!(
        spinner.description.as_deref(),
        Some("Words[U+200B] by the spinner")
    );
    assert!(claude_list("not json").is_err());
    assert!(claude_list("{}").is_err());
    assert_eq!(claude_list("[]"), Ok(Vec::new()));
}

#[test]
fn claude_details_give_parts_and_its_own_token_figures() {
    let mut kit = claude_list(CLAUDE_LIST).unwrap().remove(0);
    claude_details(CLAUDE_DETAILS, &mut kit).unwrap();
    assert_eq!(
        kit.description.as_deref(),
        Some("A made-up kit[U+202E] for tests")
    );
    assert_eq!(
        kit.parts.skills,
        Some(vec![String::from("hi"), String::from("tidy")])
    );
    assert_eq!(kit.parts.agents, Some(Vec::new()));
    assert_eq!(kit.parts.hooks, Some(vec![String::from("PreToolUse")]));
    assert_eq!(
        kit.parts.mcp,
        Some(vec![String::from("notes"), String::from("google calendar")])
    );
    assert_eq!(kit.parts.commands, None);
    assert_eq!(kit.always_on, Some(2599));
    assert_eq!(kit.costs.len(), 2);
    assert_eq!(
        kit.costs[0],
        [
            String::from("tidy"),
            String::from("~230"),
            String::from("~2.7k")
        ]
    );
    assert_eq!(kit.costs[1][1], "< 20");
    let missing = "Plugin \"x\" not found. Run `claude plugin list` to see installed plugins.";
    assert!(claude_details(missing, &mut kit).is_err());
    // A short answer with no cost leaves the figure as it was.
    let mut bare = Plugin::default();
    claude_details("bare\n  Description: Only this\n", &mut bare).unwrap();
    assert_eq!(bare.always_on, None);
    assert_eq!(tokens("~2.7k"), Some(2700));
    assert_eq!(tokens("~0"), Some(0));
    assert_eq!(tokens("lots"), None);
}

#[test]
fn codex_list_reads_the_installed_list() {
    let printed = r#"{"installed":[
      {"pluginId":"sheets@demo-runtime","name":"sheets","marketplaceName":"demo-runtime",
       "version":"26.1.0","installed":true,"enabled":true,
       "source":{"source":"local","path":"/Users/demo/.cache/demo/sheets"},"authPolicy":"ON_USE"},
      {"pluginId":"gone@demo-runtime","installed":false},
      {"pluginId":"lean@demo-runtime"}
    ],"available":[{"pluginId":"other@x"}]}"#;
    let plugins = codex_list(printed).unwrap();
    assert_eq!(plugins.len(), 2);
    assert_eq!(plugins[0].agent, Agent::Codex);
    assert_eq!(plugins[0].source.as_deref(), Some("demo-runtime"));
    assert_eq!(
        plugins[0].path,
        Some(PathBuf::from("/Users/demo/.cache/demo/sheets"))
    );
    assert_eq!(plugins[0].parts, Parts::default());
    assert_eq!(plugins[1].name, "lean");
    assert_eq!(plugins[1].enabled, None);
    assert!(codex_list("[]").is_err());
}

#[test]
fn agy_list_reads_parts() {
    let printed = r#"[{"name":"demo-kit","enabled":false,"version":"0.3.0","source":"claude-code",
      "path":"/Users/demo/.gemini/config/plugins/demo-kit","skills":["demo-kit-cmd-hi","tidy"],
      "mcpServers":["notes"],"hooks":["demo-kit"],"extra":true},{"enabled":true}]"#;
    let plugins = agy_list(printed).unwrap();
    assert_eq!(plugins.len(), 1);
    let kit = &plugins[0];
    assert_eq!(kit.enabled, Some(false));
    assert_eq!(kit.source.as_deref(), Some("claude-code"));
    assert_eq!(kit.parts.skills.as_ref().map(Vec::len), Some(2));
    assert_eq!(kit.parts.hooks, Some(vec![String::from("demo-kit")]));
    assert_eq!(kit.parts.agents, None);
    assert!(agy_list("").is_err());
}

#[test]
fn qwen_list_reads_its_text() {
    let printed = "✓ demo-ext (0.2.0)
 Description: A made-up extension
 Path: /Users/demo/.qwen/extensions/demo-ext
 Source: /Users/demo/ext/demo-ext (Type: local)
 Origin: QwenCode
 Enabled (User): true
 Context files:
  /Users/demo/.qwen/extensions/demo-ext/QWEN.md
 Commands:
  /hi
 Skills:
  tidy
 MCP servers:
  notes
 Unknown section:
  ignored
✗ quiet-ext
 Description: Off
";
    let plugins = qwen_list(printed);
    assert_eq!(plugins.len(), 2);
    let ext = &plugins[0];
    assert_eq!(
        (ext.id.as_str(), ext.version.as_deref()),
        ("demo-ext", Some("0.2.0"))
    );
    assert_eq!(ext.enabled, Some(true));
    assert_eq!(ext.source.as_deref(), Some("local"));
    assert_eq!(
        ext.path,
        Some(PathBuf::from("/Users/demo/.qwen/extensions/demo-ext"))
    );
    assert_eq!(ext.parts.commands, Some(vec![String::from("/hi")]));
    assert_eq!(ext.parts.skills, Some(vec![String::from("tidy")]));
    assert_eq!(ext.parts.mcp, Some(vec![String::from("notes")]));
    assert_eq!(ext.parts.hooks, None);
    let quiet = &plugins[1];
    assert_eq!(
        (quiet.enabled, quiet.version.as_deref()),
        (Some(false), None)
    );
    assert_eq!(quiet.parts.mcp, Some(Vec::new()));
    assert!(qwen_list("No extensions installed.").is_empty());
}
