//! Links dragged out of the notebook into the tab list, sent as the chrome
//! sends them (ui/chrome/notebook-out.js), through the real app's IPC on
//! Tauri's MockRuntime. The notebook lets go of a link only once this
//! command has answered with its tab, so an answer without tabs, or a tab
//! the list does not show, would lose the link.

use std::sync::Arc;

use serde_json::{json, Value};
use snorkle_core::os::OsSupport;
use snorkle_lib::{make_browser, register, Shared, CHROME_LABEL};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, MockRuntime, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{App, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

fn app() -> (App<MockRuntime>, WebviewWindow<MockRuntime>) {
    let app = register(mock_builder()).build(tauri::generate_context!(test = true)).expect("build app");
    app.manage(Shared::new(make_browser(OsSupport::Supported, 8 << 30), None, Box::new(|_| {})));
    let w = WebviewWindowBuilder::new(&app, CHROME_LABEL, WebviewUrl::default()).build().expect("window");
    (app, w)
}

fn call(w: &WebviewWindow<MockRuntime>, cmd: &str, body: Value) -> Result<Value, Value> {
    let request = InvokeRequest {
        cmd: cmd.into(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: "tauri://localhost/".parse().unwrap(),
        body: InvokeBody::Json(body),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    get_ipc_response(w, request).map(|b| b.deserialize().expect("json"))
}

fn drop_links(w: &WebviewWindow<MockRuntime>, urls: &[&str], before: Value, group: Value) -> Result<Vec<u64>, Value> {
    let links: Vec<Value> = urls.iter().map(|u| json!({ "url": u, "title": "Reef" })).collect();
    call(w, "links_to_tabs", json!({ "links": links, "before": before, "group": group }))
        .map(|v| serde_json::from_value(v).expect("tab ids"))
}

/// The tabs the sidebar lists (ui/chrome/render.js, `listedHere`), with
/// their addresses and tab groups.
fn listed(app: &App<MockRuntime>) -> Vec<(u64, String, Option<u64>)> {
    let v = app.state::<Arc<Shared>>().view();
    v.tabs
        .iter()
        .filter(|t| t.launcher.is_none() && t.sheet_over.is_none() && t.saved.is_none() && t.space == v.space)
        .map(|t| (t.id.0, t.url.as_ref().map(|u| u.full.clone()).unwrap_or_default(), t.group))
        .collect()
}

#[test]
fn a_link_is_a_listed_tab_where_it_was_dropped() {
    let (app, w) = app();
    let first =
        drop_links(&w, &["https://a.example/", "https://b.example/", "https://c.example/"], json!(null), json!(null))
            .unwrap();
    assert_eq!(listed(&app).iter().map(|t| t.0).collect::<Vec<_>>(), first, "in the links' order");

    let group = call(&w, "group_tabs", json!({ "tabs": [first[1]], "name": "Coral" })).unwrap();
    for (before, group) in [(json!(first[0]), json!(null)), (json!(first[1]), group), (json!(null), json!(null))] {
        let was = listed(&app).len();
        let made = drop_links(&w, &["https://new.example/p?q=1#s"], before.clone(), group.clone()).unwrap();
        let now = listed(&app);
        assert_eq!((made.len(), now.len()), (1, was + 1));
        let at = now.iter().position(|t| t.0 == made[0]).expect("listed");
        assert_eq!(now[at].1, "https://new.example/p?q=1#s");
        assert_eq!(json!(now[at].2), group, "in the group dropped in");
        assert_eq!(json!(now.get(at + 1).map(|t| t.0)), before, "before the row under the line");
    }
}

#[test]
fn in_a_research_session_too() {
    let (app, w) = app();
    call(&w, "new_research", json!({ "name": "Coral" })).unwrap();
    let was = listed(&app).len();
    drop_links(&w, &["https://a.example/"], json!(null), json!(null)).unwrap();
    assert_eq!(listed(&app).len(), was + 1);
}

#[test]
fn no_tab_is_an_error_so_the_notebook_keeps_the_link() {
    let (app, w) = app();
    let long = format!("https://a.example/?q={}", "x".repeat(5000));
    for url in ["https://user@a.example/", "file:///etc/hosts", "nonsense", &long] {
        assert!(drop_links(&w, &[url], json!(null), json!(null)).is_err(), "{url:.40}");
    }
    assert!(listed(&app).is_empty());
    // Some of a clip's links: those that could be made.
    assert_eq!(drop_links(&w, &["nonsense", "https://a.example/"], json!(null), json!(null)).unwrap().len(), 1);
}
