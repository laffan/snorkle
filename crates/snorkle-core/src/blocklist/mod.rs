//! SECURITY-REVIEW: the user's block list (Settings → Blocked, 2026-11-04).
//!
//! Patterns are regular expressions (Rust `regex` syntax: linear-time, no
//! backreferences or look-around, so a pattern cannot hang the main
//! thread) matched case-insensitively, anywhere, against a web address
//! without its scheme, user info, query or fragment: `host[:port]/path`,
//! e.g. `www.reddit.com/r/rust/`. `reddit\.com` blocks every Reddit page;
//! `(^|\.)x\.com/` blocks x.com and its subdomains but not netflix.com;
//! `youtube\.com/shorts` blocks only Shorts.
//!
//! A main-frame navigation to a matching `http`/`https` address never
//! reaches WebKit (`Browser::navigate_trusted`, `decide_navigation`); a
//! page that reaches one anyway (a same-document URL change in a
//! single-page app, a list edited while the page is open) is hidden behind
//! the chrome's notice with the user's message. Frames inside pages are not
//! affected.
//!
//! Adding a pattern is free. Changing or removing one requires the passage
//! below, typed out in full: the chrome asks for it letter by letter (no
//! pasting) and sends it with the change, and the change is refused here
//! unless it matches exactly. This is a commitment device, not a security
//! boundary: the list is a file in the app's own container.
//!
//! Focus mode (owner request 2026-12-08): a second list, Focus Blocked,
//! whose patterns block only while focus mode is on, until a time at most
//! [`MAX_FOCUS_MS`] (12 hours) ahead. The core has no clock: the shell
//! gives it the time ([`BlockList::set_clock`]) when the list is loaded or
//! changed and when focus mode is due to end. Adding a focus pattern and
//! starting or extending focus mode are free; while it is on, changing or
//! removing a focus pattern and ending it early need the passage, as the
//! main list does.

use regex::{RegexBuilder, RegexSet, RegexSetBuilder};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::text::sanitize_page_text;

/// What must be typed to change or remove a blocked address.
pub const UNBLOCK_PASSAGE: &str = "The only way to get rid of a temptation is to yield to it. Resist it, and your soul grows sick with longing for the things it has forbidden to itself, with desire for what its monstrous laws have made monstrous and unlawful.";

pub const MAX_PATTERNS: usize = 500;
pub const MAX_PATTERN_LEN: usize = 300;
pub const MAX_MESSAGE_CHARS: usize = 500;
pub const DEFAULT_MESSAGE: &str = "You blocked this site.";
/// The title of a tab blocked by focus mode (the chrome adds the time).
pub const FOCUS_MESSAGE: &str = "Focus mode is on.";
/// Focus mode lasts at most this long from when it is started (or
/// extended).
pub const MAX_FOCUS_MS: u64 = 12 * 60 * 60 * 1000;
/// And at least this long.
pub const MIN_FOCUS_MS: u64 = 60 * 1000;
/// Compiled size limits: one pattern, and the whole list.
const PATTERN_SIZE_LIMIT: usize = 256 * 1024;
const SET_SIZE_LIMIT: usize = 32 * 1024 * 1024;

/// What is stored (`blocked.json`) and shown in Settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockSettings {
    #[serde(default)]
    pub patterns: Vec<String>,
    /// Shown in the middle of a blocked tab. Empty: [`DEFAULT_MESSAGE`].
    #[serde(default)]
    pub message: String,
    /// Focus Blocked: patterns that block only while focus mode is on.
    #[serde(default)]
    pub focus_patterns: Vec<String>,
    /// When focus mode ends, in milliseconds since the Unix epoch; 0 when
    /// it is off.
    #[serde(default)]
    pub focus_until_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockError {
    Empty,
    TooLong,
    TooMany,
    Duplicate,
    Invalid(String),
    NotFound,
    /// The passage was not typed exactly.
    Passage,
    /// Focus mode's end is less than [`MIN_FOCUS_MS`] away.
    FocusTooShort,
    /// Focus mode's end is more than [`MAX_FOCUS_MS`] away.
    FocusTooLong,
    /// Focus mode is on until later: it can be extended, not shortened
    /// (ending it early needs the passage).
    FocusShorter,
}

impl std::fmt::Display for BlockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BlockError::Empty => write!(f, "Enter an address pattern."),
            BlockError::TooLong => write!(f, "That pattern is too long (at most {MAX_PATTERN_LEN} characters)."),
            BlockError::TooMany => write!(f, "The list is full ({MAX_PATTERNS} patterns)."),
            BlockError::Duplicate => write!(f, "That pattern is already in the list."),
            BlockError::Invalid(e) => write!(f, "Not a valid pattern: {e}"),
            BlockError::NotFound => write!(f, "That pattern is no longer in the list."),
            BlockError::Passage => write!(f, "The passage was not typed exactly."),
            BlockError::FocusTooShort => write!(f, "Focus mode lasts at least a minute."),
            BlockError::FocusTooLong => write!(f, "Focus mode lasts at most 12 hours."),
            BlockError::FocusShorter => {
                write!(f, "Focus mode is already on until later. It can be extended; ending it early needs the passage.")
            }
        }
    }
}

/// The block list with its patterns compiled.
#[derive(Clone, Debug, Default)]
pub struct BlockList {
    settings: BlockSettings,
    set: Option<RegexSet>,
    focus_set: Option<RegexSet>,
    /// Whether focus mode is on at the time last given
    /// ([`BlockList::set_clock`]); off until a time is given.
    focus_on: bool,
}

/// Which of the two lists blocks an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockedBy {
    List,
    /// Focus Blocked, while focus mode is on.
    Focus,
}

/// A pattern as stored: trimmed, and a leading `http://` or `https://`
/// dropped (addresses are matched without their scheme, so a pasted
/// address still works). Checked to compile on its own.
pub fn clean_pattern(p: &str) -> Result<String, BlockError> {
    let mut t = p.trim();
    for scheme in ["https://", "http://"] {
        if t.len() >= scheme.len() && t[..scheme.len()].eq_ignore_ascii_case(scheme) {
            t = &t[scheme.len()..];
            break;
        }
    }
    if t.is_empty() {
        return Err(BlockError::Empty);
    }
    if t.chars().count() > MAX_PATTERN_LEN {
        return Err(BlockError::TooLong);
    }
    if t.chars().any(char::is_control) {
        return Err(BlockError::Invalid("control characters are not allowed".into()));
    }
    RegexBuilder::new(t)
        .case_insensitive(true)
        .size_limit(PATTERN_SIZE_LIMIT)
        .build()
        .map_err(|e| BlockError::Invalid(first_line(&e.to_string())))?;
    Ok(t.to_string())
}

/// Stored patterns, cleaned: invalid ones and duplicates dropped, at most
/// [`MAX_PATTERNS`].
fn clean_patterns(stored: Vec<String>) -> Vec<String> {
    let mut patterns: Vec<String> = Vec::new();
    for p in stored {
        if let Ok(p) = clean_pattern(&p) {
            if !patterns.contains(&p) && patterns.len() < MAX_PATTERNS {
                patterns.push(p);
            }
        }
    }
    patterns
}

fn first_line(s: &str) -> String {
    // regex errors are multi-line drawings of the pattern; the last
    // line names the problem.
    s.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().trim_start_matches("error: ").to_string()
}

pub fn clean_message(m: &str) -> String {
    sanitize_page_text(m, MAX_MESSAGE_CHARS)
}

/// The text patterns are matched against: `host[:port]/path` for http(s)
/// addresses, `None` for anything else.
pub fn subject(url: &Url) -> Option<String> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.trim_end_matches('.');
    let mut s = String::with_capacity(host.len() + url.path().len() + 6);
    s.push_str(host);
    if let Some(port) = url.port() {
        s.push(':');
        s.push_str(&port.to_string());
    }
    s.push_str(url.path());
    Some(s)
}

impl BlockList {
    /// Builds the list from stored settings, dropping patterns that are
    /// invalid or duplicated (a file edited by hand, a newer version).
    /// Focus mode is off until [`BlockList::set_clock`] is given the time.
    pub fn from_settings(s: BlockSettings) -> Self {
        let settings = BlockSettings {
            patterns: clean_patterns(s.patterns),
            message: clean_message(&s.message),
            focus_patterns: clean_patterns(s.focus_patterns),
            focus_until_ms: s.focus_until_ms,
        };
        let mut list = BlockList { settings, ..Default::default() };
        for focus in [false, true] {
            if list.compile(focus).is_err() {
                // Too big together: keep what fits, in order.
                let all = std::mem::take(list.patterns_mut(focus));
                for p in all {
                    list.patterns_mut(focus).push(p);
                    if list.compile(focus).is_err() {
                        list.patterns_mut(focus).pop();
                    }
                }
                let _ = list.compile(focus);
            }
        }
        list
    }

    fn patterns_mut(&mut self, focus: bool) -> &mut Vec<String> {
        if focus {
            &mut self.settings.focus_patterns
        } else {
            &mut self.settings.patterns
        }
    }

    fn compile(&mut self, focus: bool) -> Result<(), BlockError> {
        let patterns = if focus { &self.settings.focus_patterns } else { &self.settings.patterns };
        let set = if patterns.is_empty() {
            None
        } else {
            Some(
                RegexSetBuilder::new(patterns)
                    .case_insensitive(true)
                    .size_limit(SET_SIZE_LIMIT)
                    .build()
                    .map_err(|e| BlockError::Invalid(first_line(&e.to_string())))?,
            )
        };
        if focus {
            self.focus_set = set;
        } else {
            self.set = set;
        }
        Ok(())
    }

    pub fn settings(&self) -> &BlockSettings {
        &self.settings
    }

    pub fn patterns(&self) -> &[String] {
        &self.settings.patterns
    }

    pub fn focus_patterns(&self) -> &[String] {
        &self.settings.focus_patterns
    }

    /// Whether focus mode is on (at the time last given).
    pub fn focus_active(&self) -> bool {
        self.focus_on
    }

    /// When focus mode ends (ms since the Unix epoch), while it is on.
    pub fn focus_until_ms(&self) -> Option<u64> {
        self.focus_on.then_some(self.settings.focus_until_ms)
    }

    /// Gives the list the time (ms since the Unix epoch). Focus mode is on
    /// until its end; once past it, it is off and its end is cleared.
    /// Returns whether focus mode turned on or off.
    pub fn set_clock(&mut self, now_ms: u64) -> bool {
        let on = self.settings.focus_until_ms > now_ms;
        if !on {
            self.settings.focus_until_ms = 0;
        }
        let changed = on != self.focus_on;
        self.focus_on = on;
        changed
    }

    /// Starts focus mode until `until_ms`, or extends it. Refused when the
    /// end is less than a minute or more than 12 hours from `now_ms`, or
    /// earlier than the end of focus mode already on.
    pub fn start_focus(&mut self, until_ms: u64, now_ms: u64) -> Result<(), BlockError> {
        self.set_clock(now_ms);
        if until_ms < now_ms.saturating_add(MIN_FOCUS_MS) {
            return Err(BlockError::FocusTooShort);
        }
        if until_ms > now_ms.saturating_add(MAX_FOCUS_MS) {
            return Err(BlockError::FocusTooLong);
        }
        if self.focus_on && until_ms < self.settings.focus_until_ms {
            return Err(BlockError::FocusShorter);
        }
        self.settings.focus_until_ms = until_ms;
        self.focus_on = true;
        Ok(())
    }

    /// Ends focus mode early. Refused unless `passage` is exactly
    /// [`UNBLOCK_PASSAGE`] (nothing to end when it is off).
    pub fn end_focus(&mut self, passage: &str) -> Result<(), BlockError> {
        if self.focus_on && passage != UNBLOCK_PASSAGE {
            return Err(BlockError::Passage);
        }
        self.settings.focus_until_ms = 0;
        self.focus_on = false;
        Ok(())
    }

    /// The message for a blocked tab.
    pub fn message(&self) -> &str {
        if self.settings.message.is_empty() {
            DEFAULT_MESSAGE
        } else {
            &self.settings.message
        }
    }

    /// Whether a main-frame visit to `url` is blocked (by either list).
    pub fn matches(&self, url: &Url) -> bool {
        self.blocked_by(url).is_some()
    }

    /// Which list blocks a main-frame visit to `url`, if either does (the
    /// main list first).
    pub fn blocked_by(&self, url: &Url) -> Option<BlockedBy> {
        let s = subject(url)?;
        if self.set.as_ref().is_some_and(|set| set.is_match(&s)) {
            return Some(BlockedBy::List);
        }
        if self.focus_on && self.focus_set.as_ref().is_some_and(|set| set.is_match(&s)) {
            return Some(BlockedBy::Focus);
        }
        None
    }

    /// The first pattern that blocks `url`, if any.
    pub fn matching_pattern(&self, url: &Url) -> Option<&str> {
        let set = self.set.as_ref()?;
        let s = subject(url)?;
        set.matches(&s).iter().next().map(|i| self.settings.patterns[i].as_str())
    }

    /// Appends a pattern. Returns the pattern as stored.
    pub fn add(&mut self, pattern: &str) -> Result<String, BlockError> {
        self.add_to(false, pattern)
    }

    /// Appends a pattern to Focus Blocked. Returns the pattern as stored.
    pub fn add_focus(&mut self, pattern: &str) -> Result<String, BlockError> {
        self.add_to(true, pattern)
    }

    fn add_to(&mut self, focus: bool, pattern: &str) -> Result<String, BlockError> {
        let p = clean_pattern(pattern)?;
        let list = self.patterns_mut(focus);
        if list.contains(&p) {
            return Err(BlockError::Duplicate);
        }
        if list.len() >= MAX_PATTERNS {
            return Err(BlockError::TooMany);
        }
        list.push(p.clone());
        if let Err(e) = self.compile(focus) {
            self.patterns_mut(focus).pop();
            let _ = self.compile(focus);
            return Err(e);
        }
        Ok(p)
    }

    /// Replaces `old` with `new`, or removes it when `new` is `None`.
    /// Refused unless `passage` is exactly [`UNBLOCK_PASSAGE`].
    pub fn edit(&mut self, old: &str, new: Option<&str>, passage: &str) -> Result<(), BlockError> {
        if passage != UNBLOCK_PASSAGE {
            return Err(BlockError::Passage);
        }
        self.edit_in(false, old, new)
    }

    /// The same for Focus Blocked: the passage is needed only while focus
    /// mode is on.
    pub fn edit_focus(&mut self, old: &str, new: Option<&str>, passage: &str) -> Result<(), BlockError> {
        if self.focus_on && passage != UNBLOCK_PASSAGE {
            return Err(BlockError::Passage);
        }
        self.edit_in(true, old, new)
    }

    fn edit_in(&mut self, focus: bool, old: &str, new: Option<&str>) -> Result<(), BlockError> {
        let list = self.patterns_mut(focus);
        let i = list.iter().position(|p| p == old).ok_or(BlockError::NotFound)?;
        let before = list.clone();
        match new {
            None => {
                list.remove(i);
            }
            Some(n) => {
                let n = clean_pattern(n)?;
                if n != old && list.contains(&n) {
                    return Err(BlockError::Duplicate);
                }
                list[i] = n;
            }
        }
        if let Err(e) = self.compile(focus) {
            *self.patterns_mut(focus) = before;
            let _ = self.compile(focus);
            return Err(e);
        }
        Ok(())
    }

    pub fn set_message(&mut self, message: &str) {
        self.settings.message = clean_message(message);
    }
}

/// A pattern for "Block This Site": the site's registrable domain and its
/// subdomains, e.g. `(^|\.)reddit\.com(:|/)` (not `notreddit.com`).
pub fn site_pattern(url: &Url) -> Option<String> {
    let site = crate::blocking::site_key(url)?;
    Some(format!(r"(^|\.){}(:|/)", regex::escape(&site)))
}

#[cfg(test)]
mod tests;
