use super::*;

fn u(s: &str) -> Url {
    Url::parse(s).unwrap()
}

fn list(patterns: &[&str]) -> BlockList {
    BlockList::from_settings(BlockSettings {
        patterns: patterns.iter().map(|s| s.to_string()).collect(),
        message: String::new(),
        ..Default::default()
    })
}

#[test]
fn matches_host_and_path_without_scheme() {
    let l = list(&["reddit\\.com", "youtube\\.com/shorts", "(^|\\.)x\\.com/"]);
    assert!(l.matches(&u("https://www.reddit.com/r/rust")));
    assert!(l.matches(&u("http://REDDIT.com/")));
    assert!(l.matches(&u("https://www.youtube.com/shorts/abc")));
    assert!(!l.matches(&u("https://www.youtube.com/watch?v=1")));
    assert!(l.matches(&u("https://x.com/home")));
    assert!(l.matches(&u("https://mobile.x.com/")));
    assert!(!l.matches(&u("https://netflix.com/")));
    // The query is not matched: a search for the site is not blocked.
    assert!(!l.matches(&u("https://www.google.com/search?q=reddit.com")));
    // Only web addresses.
    assert!(!l.matches(&u("about:blank")));
    assert_eq!(l.matching_pattern(&u("https://old.reddit.com/")), Some("reddit\\.com"));
}

#[test]
fn empty_list_blocks_nothing() {
    let l = BlockList::default();
    assert!(!l.matches(&u("https://example.com/")));
    assert_eq!(l.message(), DEFAULT_MESSAGE);
}

#[test]
fn subject_shape() {
    assert_eq!(subject(&u("https://user:pw@Example.com.:8443/a/b?c#d")).as_deref(), Some("example.com:8443/a/b"));
    assert_eq!(subject(&u("https://example.com")).as_deref(), Some("example.com/"));
    assert_eq!(subject(&u("data:text/html,x")), None);
}

#[test]
fn patterns_are_cleaned_and_validated() {
    assert_eq!(clean_pattern("  https://reddit.com/ ").unwrap(), "reddit.com/");
    assert_eq!(clean_pattern("HTTP://a.b").unwrap(), "a.b");
    assert_eq!(clean_pattern("  "), Err(BlockError::Empty));
    assert!(matches!(clean_pattern("(unclosed"), Err(BlockError::Invalid(_))));
    assert_eq!(clean_pattern(&"a".repeat(MAX_PATTERN_LEN + 1)), Err(BlockError::TooLong));
    assert!(matches!(clean_pattern("a\nb"), Err(BlockError::Invalid(_))));
    // Huge compiled programs are refused rather than built.
    assert!(matches!(clean_pattern("\\w{1000}{1000}"), Err(BlockError::Invalid(_))));
}

#[test]
fn adding_is_free_but_duplicates_and_bad_patterns_are_refused() {
    let mut l = BlockList::default();
    assert_eq!(l.add("reddit\\.com").unwrap(), "reddit\\.com");
    assert_eq!(l.add("reddit\\.com"), Err(BlockError::Duplicate));
    assert!(matches!(l.add("[z-a]"), Err(BlockError::Invalid(_))));
    assert_eq!(l.patterns(), ["reddit\\.com"]);
    assert!(l.matches(&u("https://reddit.com/")));
}

#[test]
fn editing_and_removing_need_the_exact_passage() {
    let mut l = list(&["reddit\\.com", "news\\.ycombinator\\.com"]);
    let almost = UNBLOCK_PASSAGE.trim_end_matches('.');
    assert_eq!(l.edit("reddit\\.com", None, almost), Err(BlockError::Passage));
    assert_eq!(l.edit("reddit\\.com", None, ""), Err(BlockError::Passage));
    assert_eq!(l.edit("reddit\\.com", None, &UNBLOCK_PASSAGE.to_lowercase()), Err(BlockError::Passage));
    assert!(l.matches(&u("https://reddit.com/")));

    assert_eq!(l.edit("reddit\\.com", Some("old\\.reddit\\.com"), UNBLOCK_PASSAGE), Ok(()));
    assert!(!l.matches(&u("https://www.reddit.com/")));
    assert!(l.matches(&u("https://old.reddit.com/")));
    assert_eq!(
        l.edit("old\\.reddit\\.com", Some("news\\.ycombinator\\.com"), UNBLOCK_PASSAGE),
        Err(BlockError::Duplicate)
    );
    assert!(matches!(l.edit("old\\.reddit\\.com", Some("("), UNBLOCK_PASSAGE), Err(BlockError::Invalid(_))));
    assert_eq!(l.edit("missing", None, UNBLOCK_PASSAGE), Err(BlockError::NotFound));

    assert_eq!(l.edit("old\\.reddit\\.com", None, UNBLOCK_PASSAGE), Ok(()));
    assert_eq!(l.patterns(), ["news\\.ycombinator\\.com"]);
    assert!(!l.matches(&u("https://old.reddit.com/")));
}

#[test]
fn stored_lists_are_cleaned_on_load() {
    let l = BlockList::from_settings(BlockSettings {
        patterns: vec!["a\\.com".into(), "(".into(), "a\\.com".into(), " https://b.com ".into()],
        message: "Not now.\u{202E}\n".into(),
        ..Default::default()
    });
    assert_eq!(l.patterns(), ["a\\.com", "b.com"]);
    assert_eq!(l.message(), "Not now.");
}

#[test]
fn site_pattern_blocks_the_site_and_its_subdomains_only() {
    let p = site_pattern(&u("https://www.reddit.com/r/x")).unwrap();
    assert_eq!(p, "(^|\\.)reddit\\.com(:|/)");
    let l = list(&[&p]);
    assert!(l.matches(&u("https://reddit.com/")));
    assert!(l.matches(&u("https://old.reddit.com/r/rust")));
    assert!(!l.matches(&u("https://notreddit.com/")));
    assert!(!l.matches(&u("https://reddit.com.evil.example/")));
}

// ---- focus mode (2026-12-08) ------------------------------------------------

const HOUR: u64 = 60 * 60 * 1000;
const T0: u64 = 1_800_000_000_000;

fn focus_list(patterns: &[&str]) -> BlockList {
    BlockList::from_settings(BlockSettings {
        focus_patterns: patterns.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    })
}

#[test]
fn focus_patterns_block_only_while_focus_mode_is_on() {
    let mut l = focus_list(&["reddit\\.com"]);
    l.set_clock(T0);
    assert!(!l.focus_active());
    assert!(!l.matches(&u("https://reddit.com/")));
    l.start_focus(T0 + HOUR, T0).unwrap();
    assert!(l.focus_active());
    assert_eq!(l.focus_until_ms(), Some(T0 + HOUR));
    assert_eq!(l.blocked_by(&u("https://www.reddit.com/r/rust")), Some(BlockedBy::Focus));
    assert!(!l.matches(&u("https://example.com/")));
    // Past its end the clock turns it off and clears the end.
    assert!(l.set_clock(T0 + HOUR));
    assert!(!l.focus_active());
    assert_eq!(l.settings().focus_until_ms, 0);
    assert!(!l.matches(&u("https://reddit.com/")));
}

#[test]
fn the_main_list_wins_over_focus() {
    let mut l = BlockList::from_settings(BlockSettings {
        patterns: vec!["a\\.com".into()],
        focus_patterns: vec!["a\\.com".into(), "b\\.com".into()],
        focus_until_ms: T0 + HOUR,
        ..Default::default()
    });
    // Off until the time is given.
    assert_eq!(l.blocked_by(&u("https://b.com/")), None);
    l.set_clock(T0);
    assert_eq!(l.blocked_by(&u("https://a.com/")), Some(BlockedBy::List));
    assert_eq!(l.blocked_by(&u("https://b.com/")), Some(BlockedBy::Focus));
}

#[test]
fn focus_mode_lasts_a_minute_to_twelve_hours_and_only_grows() {
    let mut l = focus_list(&["x\\.com"]);
    assert_eq!(l.start_focus(T0 + 30_000, T0), Err(BlockError::FocusTooShort));
    assert_eq!(l.start_focus(T0 + 12 * HOUR + 1, T0), Err(BlockError::FocusTooLong));
    assert_eq!(l.start_focus(T0 - HOUR, T0), Err(BlockError::FocusTooShort));
    l.start_focus(T0 + 12 * HOUR, T0).unwrap();
    assert_eq!(l.start_focus(T0 + 2 * HOUR, T0 + HOUR), Err(BlockError::FocusShorter));
    // Extending: 12 hours from now at most.
    l.start_focus(T0 + 13 * HOUR, T0 + HOUR).unwrap();
    assert_eq!(l.focus_until_ms(), Some(T0 + 13 * HOUR));
}

#[test]
fn ending_focus_early_and_editing_its_list_need_the_passage_while_it_is_on() {
    let mut l = focus_list(&["x\\.com", "y\\.com"]);
    l.start_focus(T0 + HOUR, T0).unwrap();
    assert_eq!(l.end_focus("nope"), Err(BlockError::Passage));
    assert_eq!(l.edit_focus("x\\.com", None, ""), Err(BlockError::Passage));
    assert_eq!(l.add_focus("z\\.com").unwrap(), "z\\.com");
    assert_eq!(l.edit_focus("x\\.com", None, UNBLOCK_PASSAGE), Ok(()));
    assert_eq!(l.end_focus(UNBLOCK_PASSAGE), Ok(()));
    assert!(!l.focus_active());
    // Off: the list is changed freely.
    assert_eq!(l.edit_focus("y\\.com", Some("w\\.com"), ""), Ok(()));
    assert_eq!(l.focus_patterns(), ["w\\.com", "z\\.com"]);
    // The main list still always needs it.
    assert_eq!(l.edit("w\\.com", None, ""), Err(BlockError::Passage));
}

#[test]
fn stored_focus_lists_are_cleaned_on_load() {
    let l = BlockList::from_settings(BlockSettings {
        focus_patterns: vec!["a\\.com".into(), "(".into(), "a\\.com".into()],
        ..Default::default()
    });
    assert_eq!(l.focus_patterns(), ["a\\.com"]);
}
