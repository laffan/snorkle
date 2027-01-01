//! Every script the app runs in pages is JavaScript that parses.
//!
//! They are Rust strings, so nothing else looks at them: from 2026-11-23 to
//! 2026-12-31 Save for Later's capture held `pub(super)` before its `const`s,
//! put there with the Rust ones when its file was split, and never ran.
//!
//! The parsing is node's (which the build's own `npm` needs), nothing is
//! run. Without node on the machine only the search for Rust's words is
//! left, and the test says so.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use snorkle_core::userscripts::{self, UserScript};
use snorkle_core::viewmodes::{self, ViewModes};
use snorkle_core::{ai, console, conversation, find, imagemenu, later, notebook, pinguard, selection, summary};

/// How the host runs a source: as a script (`evaluateJavaScript`, user
/// scripts), or as an async function's body (`callAsyncJavaScript`).
#[derive(Clone, Copy, PartialEq)]
enum As {
    Script,
    Body,
}

/// Each public script, by its name in the sources.
fn scripts() -> Vec<(&'static str, As, String)> {
    use As::*;
    let mut out = vec![
        ("find.rs find_js", Script, find::find_js("a \"b\" </script>", find::FindStep::Start)),
        ("find.rs CLEAR_JS", Script, find::CLEAR_JS.into()),
        ("viewmodes/mod.rs DARK_DETECT_JS", Script, viewmodes::DARK_DETECT_JS.into()),
        ("viewmodes/mod.rs plain_js", Script, viewmodes::plain_js()),
        ("ai/chat.rs PAGE_TEXT_JS", Script, ai::PAGE_TEXT_JS.into()),
        ("ai/script_page.rs SCRIPT_PAGE_JS", Body, ai::SCRIPT_PAGE_JS.into()),
        ("console.rs PAGE_HOOK_JS", Script, console::PAGE_HOOK_JS.into()),
        ("imagemenu.rs watch_js", Script, imagemenu::watch_js()),
        ("pinguard.rs watch_js", Script, pinguard::watch_js()),
        ("pinguard.rs set_js", Script, pinguard::set_js(true)),
        ("summary.rs blocks_js", Script, summary::blocks_js()),
        ("summary.rs scroll_js", Script, summary::scroll_js(&[1, 2])),
        ("later/capture.rs CAPTURE_START_JS", Body, later::CAPTURE_START_JS.into()),
        ("later/capture.rs fetch_js", Body, later::fetch_js(&[0, 7])),
        ("later/capture.rs DRAIN_JS", Body, later::DRAIN_JS.into()),
        ("later/capture.rs END_JS", Body, later::END_JS.into()),
        ("selection.rs watch_js", Script, selection::watch_js()),
        ("selection.rs TEXT_JS", Script, selection::TEXT_JS.into()),
        ("conversation/mod.rs start_js", Body, conversation::start_js()),
        ("conversation/mod.rs STEP_JS", Body, conversation::STEP_JS.into()),
        ("conversation/mod.rs END_JS", Body, conversation::END_JS.into()),
        ("conversation/mod.rs capture_begin_js", Body, conversation::capture_begin_js()),
        ("conversation/mod.rs CAPTURE_COUNT_JS", Body, conversation::CAPTURE_COUNT_JS.into()),
        ("conversation/mod.rs CAPTURE_CANCEL_JS", Body, conversation::CAPTURE_CANCEL_JS.into()),
        ("notebook/region.rs region_text_js", Script, notebook::region_text_js(1.0, 2.5, 30.0, 40.0)),
        ("notebook/region.rs back_js", Script, notebook::back_js(1.0, 2.5, 30.0, 40.0)),
        ("notebook/place.rs find_js", Script, notebook::find_js("a \"b\" </script> words", Some([1.0, 2.5, 30.0, 40.0]), true)),
        ("notebook/mod.rs watch_js", Script, notebook::watch_js()),
        ("notebook/mod.rs alt_js", Script, notebook::alt_js(true)),
        ("notebook/mod.rs clip_mode_js", Script, notebook::clip_mode_js(true)),
        ("notebook/mod.rs hover_js", Script, notebook::hover_js(0.5, 0.25, 0.0)),
        ("notebook/mod.rs drop_js", Script, notebook::drop_js(0.5, 0.25)),
        ("notebook/mod.rs LEAVE_JS", Script, notebook::LEAVE_JS.into()),
    ];
    let none = ViewModes { desaturate: false, hide_media: false, dark: false, night: false, dim: false };
    let all = ViewModes { desaturate: true, hide_media: true, dark: true, night: true, dim: true };
    // Black and white with hidden images looks at the page's tone, which is
    // where `viewmodes/tone.rs`'s two scripts are used.
    let tone = ViewModes { desaturate: true, hide_media: true, ..none };
    for modes in [none, all, tone] {
        out.push(("viewmodes/mod.rs apply_js", Script, viewmodes::apply_js(modes)));
        out.extend(viewmodes::injections(modes).into_iter().map(|i| ("viewmodes/mod.rs injections", Script, i.source)));
    }
    assert!(viewmodes::injections(tone).iter().any(|i| i.source.contains("snorkle-page-dark")), "tone.rs is in use");
    let site = UserScript {
        domain: "example.com".into(),
        css: "a::before { content: \"</style>`${x}\"; }".into(),
        js: "document.title = 'x'; // a last comment".into(),
        enabled: true,
    };
    out.extend(userscripts::injections(&[site]).into_iter().map(|i| ("userscripts.rs injections", Script, i.source)));
    out
}

/// The names of the public scripts in the sources: `pub const …_JS`,
/// `pub fn …_js`, as `file name`.
fn declared(dir: &Path, root: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            declared(&path, root, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let file = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            for line in std::fs::read_to_string(&path).unwrap().lines() {
                let Some(rest) = line.strip_prefix("pub const ").or_else(|| line.strip_prefix("pub fn ")) else {
                    continue;
                };
                let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                if name.ends_with("_JS") || name.ends_with("_js") {
                    out.push(format!("{file} {name}"));
                }
            }
        }
    }
}

#[test]
fn every_page_script_is_checked_here() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut names = Vec::new();
    declared(&src, &src, &mut names);
    assert!(names.len() > 25, "the sources were found");
    let listed = scripts();
    let missing: Vec<_> = names
        .iter()
        .filter(|n| !n.starts_with("viewmodes/tone.rs") && !listed.iter().any(|(name, ..)| name == n))
        .collect();
    assert!(missing.is_empty(), "add these to `scripts()`: {missing:?}");
}

#[test]
fn no_page_script_holds_rust() {
    for (name, _, source) in scripts() {
        let line = source.lines().find(|l| ["pub(", "pub "].iter().any(|w| l.trim_start().starts_with(w)));
        assert_eq!(line, None, "{name}");
    }
}

#[test]
fn every_page_script_parses() {
    // Reads [[name, is a body, source], …], prints what doesn't parse.
    const CHECK: &str = "const vm = require('vm'); let bad = 0;
        const Body = Object.getPrototypeOf(async function () {}).constructor;
        for (const [name, body, source] of JSON.parse(require('fs').readFileSync(0, 'utf8'))) {
          try { if (body) new Body(source); else new vm.Script(source); }
          catch (e) { bad++; console.log(name + ': ' + e); }
        }
        process.exit(bad ? 1 : 0);";
    let node = Command::new("node").args(["-e", CHECK]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
    let Ok(mut node) = node else {
        eprintln!("node was not found: the page scripts were not parsed");
        return;
    };
    let list: Vec<_> = scripts().into_iter().map(|(n, kind, s)| serde_json::json!([n, kind == As::Body, s])).collect();
    let json = serde_json::Value::from(list).to_string();
    node.stdin.take().unwrap().write_all(json.as_bytes()).unwrap();
    let out = node.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
}
