use super::*;

fn plugin(agent: Agent, id: &str, version: &str, tokens: Option<u64>) -> Plugin {
    Plugin {
        agent,
        id: id.to_string(),
        name: id.split('@').next().unwrap_or(id).to_string(),
        version: Some(version.to_string()),
        enabled: Some(true),
        always_on: tokens,
        ..Plugin::default()
    }
}

#[test]
fn flags_state_hooks_servers_and_broad_grants() {
    let mut kit = plugin(Agent::Claude, "kit@market", "1.0.0", Some(11));
    kit.parts.hooks = Some(vec![String::from("PreToolUse")]);
    kit.parts.mcp = Some(vec![String::from("notes")]);
    kit.grants = vec![
        (
            String::from("tidy"),
            vec![String::from("Read"), String::from("Bash(git:*)")],
        ),
        (String::from("sweep"), vec![String::from("Bash")]),
        (String::from("all"), vec![String::from("Write(*)")]),
    ];
    let flags = kit.flags();
    assert_eq!(flags.len(), 4, "{flags:?}");
    assert!(flags[0].contains("PreToolUse"));
    assert!(flags[1].contains("notes") && flags[1].contains("does not count"));
    assert_eq!(flags[2], "Skill sweep asks for Bash, with no limit.");
    assert_eq!(flags[3], "Skill all asks for Write(*), with no limit.");
    // A plugin that adds nothing of the kind has no flags, and parts that
    // were not given are not guessed at.
    assert!(plugin(Agent::Codex, "x@m", "1", None).flags().is_empty());
    for (tool, broad) in [
        ("*", true),
        ("Bash(*)", true),
        ("Bash(*:*)", true),
        ("Read", false),
        ("Bash(npm test)", false),
    ] {
        assert_eq!(is_broad(tool), broad, "{tool}");
    }
}

#[test]
fn own_plugins_are_picked_by_marketplace_or_author_from_settings() {
    assert_eq!(own_from(""), Ok(vec![String::from("cteic")]));
    assert_eq!(
        own_from("[plugins]\nown = [\"demo-co\", \"Ada\"]\n"),
        Ok(vec![String::from("demo-co"), String::from("Ada")])
    );
    assert!(own_from("[plugins]\nown = 3\n").is_err());
    let own = own_from("[plugins]\nown = [\"demo-co\", \"Ada\"]\n").unwrap();
    let by_market = plugin(Agent::Claude, "kit@Demo-Co", "1", None);
    let by_prefix = plugin(Agent::Claude, "kit@demo-co-labs", "1", None);
    let not_prefix = plugin(Agent::Claude, "kit@demo-cobalt", "1", None);
    let mut by_author = plugin(Agent::Antigravity, "kit", "1", None);
    by_author.author = Some(String::from("ada"));
    let mut by_source = plugin(Agent::Codex, "kit", "1", None);
    by_source.source = Some(String::from("demo-co"));
    assert!(by_market.is_own(&own));
    assert!(by_prefix.is_own(&own));
    assert!(!not_prefix.is_own(&own));
    assert!(by_author.is_own(&own));
    assert!(by_source.is_own(&own));
    assert!(!by_market.is_own(&[String::new()]));
}
