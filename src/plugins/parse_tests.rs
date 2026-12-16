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
