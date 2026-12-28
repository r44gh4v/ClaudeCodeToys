//! Settings of the desktop host that only a real window would show, checked
//! in its source, and the statements the documents make about that window.

const HOST: &str = include_str!("../src/lib.rs");
const PRIVACY: &str = include_str!("../../../../PRIVACY.md");

#[test]
fn the_web_view_keeps_no_form_suggestions() {
    assert!(HOST.contains(".general_autofill_enabled(false)"));
}

/// docs/architecture/security.md names these, and nothing else.
#[test]
fn the_window_is_granted_these_permissions_and_no_other() {
    let capability: serde_json::Value = serde_json::from_str(include_str!("../capabilities/main.json")).expect("JSON");
    assert_eq!(capability["windows"], serde_json::json!(["main"]));
    assert_eq!(
        capability["permissions"],
        serde_json::json!(["core:app:default", "core:event:default", "core:webview:default", "dialog:allow-open", "allow-cct-call", "allow-cct-stream"])
    );
    let others = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/capabilities")).expect("the capabilities folder").count();
    assert_eq!(others, 1, "a second capability file would grant more");
}

#[test]
fn macos_does_not_ask_a_shared_socket_whether_the_app_is_open() {
    let before = HOST.split("builder.plugin(tauri_plugin_single_instance::init").next().unwrap_or_default();
    assert!(before.trim_end().ends_with("let builder ="), "the plugin is registered somewhere else");
    let guard = before.trim_end().trim_end_matches("let builder =").trim_end();
    assert!(guard.ends_with(r#"#[cfg(not(target_os = "macos"))]"#), "the plugin must not be registered on macOS");
}

#[test]
fn the_privacy_page_says_what_the_web_view_may_send() {
    assert!(PRIVACY.contains("crash data to Microsoft"));
}
