use super::*;
use crate::session::secrets::SecretPending;

const CODE: &str = "correct horse battery staple";

fn app() -> (ButtonsApp, egui::Context) {
    let base = std::env::temp_dir().join(format!(
        "buttonscli-secret-api-{}-{:x}",
        std::process::id(),
        fastrand::u64(..)
    ));
    let store = NativeStore::open(
        crate::storage::paths::NativeDataRoot(base.join("native")),
        base.join("legacy"),
    )
    .unwrap();
    let ctx = egui::Context::default();
    let mut app = ButtonsApp::empty(Preferences::default());
    app.native_store = Some(store);
    for _ in 0..2 {
        app.open_tab_with_profile(ctx.clone(), crate::test_text::PROFILE_ID);
    }
    (app, ctx)
}

/// Makes a vault with one secret; leaves it unlocked or locked.
fn with_vault(app: &mut ButtonsApp, secret: &str, unlocked: bool) -> String {
    let store = app.native_store.clone().unwrap();
    let mut session = crate::secret_vault::VaultSession::create(
        &store,
        store.profile_name(),
        Zeroizing::new(CODE.into()),
    )
    .unwrap();
    session.add(&store, "Git Hub", secret).unwrap();
    let handle = session.entries()[0].handle();
    if unlocked {
        app.quick_secrets_open = true;
        app.quick_secrets_session = Some(session);
    }
    handle
}

fn submit(app: &mut ButtonsApp, ctx: &egui::Context, request: SecretRequest) -> SecretPending {
    let pending = app.secret_api.dispatcher.submit(request).unwrap();
    app.process_secret_requests(ctx);
    pending
}

fn paste(app: &mut ButtonsApp, ctx: &egui::Context, handle: &str, tab: usize) -> SecretPending {
    let request = SecretPasteRequest {
        handle: handle.into(),
        pane_id: app.tabs[tab].id,
        press_enter: false,
        client: "Test agent".into(),
    };
    submit(app, ctx, SecretRequest::Paste(request))
}

fn answer(pending: &SecretPending) -> Result<Value, String> {
    pending.recv_timeout(Duration::from_millis(50))
}

fn inputs(app: &ButtonsApp, tab: usize) -> u64 {
    app.tabs[tab].output.snapshot().input_sequence
}

#[test]
fn handles_are_listed_only_while_unlocked_and_never_with_values() {
    let (mut app, ctx) = app();
    let handle = with_vault(&mut app, "list-secret-0001", true);
    let list = answer(&submit(&mut app, &ctx, SecretRequest::List)).unwrap();
    assert_eq!(list["secrets"][0]["handle"], handle.as_str());
    assert_eq!(list["secrets"][0]["label"], "Git Hub");
    assert!(!list.to_string().contains("list-secret"));
    app.lock_quick_secrets();
    let list = answer(&submit(&mut app, &ctx, SecretRequest::List)).unwrap();
    assert_eq!(list["locked"], true);
    assert_eq!(list["secrets"], json!([]));
}

#[test]
fn a_paste_waits_for_the_user_and_happens_once() {
    let (mut app, ctx) = app();
    let handle = with_vault(&mut app, "once-secret-0001", true);
    let pending = paste(&mut app, &ctx, &handle, 1);
    assert!(app.secret_api.is_asking());
    assert!(answer(&pending).is_err(), "no answer before the user's");
    assert_eq!(inputs(&app, 1), 0);
    app.answer_secret_prompt(&ctx, SecretAnswer::Paste);
    let result = answer(&pending).unwrap();
    assert_eq!(result["pasted"], true);
    assert!(!result.to_string().contains("once-secret"));
    assert_eq!((inputs(&app, 0), inputs(&app, 1)), (0, 1));

    let again = paste(&mut app, &ctx, &handle, 1);
    assert!(app.secret_api.is_asking(), "asked again");
    app.answer_secret_prompt(&ctx, SecretAnswer::Decline);
    assert!(answer(&again).unwrap_err().contains("declined"));
    assert_eq!(inputs(&app, 1), 1);
}

#[test]
fn allowing_covers_one_secret_in_one_terminal_until_the_vault_locks() {
    let (mut app, ctx) = app();
    let handle = with_vault(&mut app, "allow-secret-0001", true);
    let first = paste(&mut app, &ctx, &handle, 0);
    app.answer_secret_prompt(&ctx, SecretAnswer::Allow);
    assert!(answer(&first).is_ok());
    // The window closes; the vault stays open for the allowance.
    app.quick_secrets_open = false;
    app.maintain_quick_secrets(&ctx);
    assert!(answer(&paste(&mut app, &ctx, &handle, 0)).is_ok());
    assert!(!app.secret_api.is_asking());

    let other = paste(&mut app, &ctx, &handle, 1);
    assert!(app.secret_api.is_asking(), "another terminal asks");
    app.answer_secret_prompt(&ctx, SecretAnswer::Decline);
    assert!(answer(&other).is_err());

    app.lock_quick_secrets();
    let locked = paste(&mut app, &ctx, &handle, 0);
    assert!(app.secret_api.is_asking(), "locking ends the allowance");
    app.answer_secret_prompt(&ctx, SecretAnswer::Paste);
    assert!(app.secret_api.is_asking(), "a locked vault pastes nothing");
    app.answer_secret_prompt(&ctx, SecretAnswer::Block);
    assert!(answer(&locked).is_err());
    let blocked = paste(&mut app, &ctx, &handle, 0);
    assert!(answer(&blocked).unwrap_err().contains("blocked"));
}

#[test]
fn a_single_paste_locks_the_vault_again() {
    let (mut app, ctx) = app();
    let handle = with_vault(&mut app, "relock-secret-0001", false);
    let pending = paste(&mut app, &ctx, &handle, 0);
    assert!(app.secret_api.is_asking());
    *app.quick_secrets_passphrase_draft = CODE.into();
    app.begin_quick_secrets_unlock(false, &ctx);
    let deadline = Instant::now() + Duration::from_secs(50);
    while app.quick_secrets_session.is_none() {
        assert!(Instant::now() < deadline, "{:?}", app.quick_secrets_message);
        std::thread::sleep(Duration::from_millis(20));
        app.process_quick_secrets_events();
    }
    app.maintain_quick_secrets(&ctx);
    assert!(app.quick_secrets_session.is_some(), "kept for the prompt");
    app.answer_secret_prompt(&ctx, SecretAnswer::Paste);
    assert!(answer(&pending).is_ok());
    app.maintain_quick_secrets(&ctx);
    assert!(app.quick_secrets_session.is_none());
}

#[test]
fn wrong_requests_are_refused_without_a_prompt() {
    let (mut app, ctx) = app();
    let none = paste(&mut app, &ctx, "SECRET_X_0000000", 0);
    assert!(answer(&none).unwrap_err().contains("no Quick Secrets"));
    let handle = with_vault(&mut app, "short", true);
    let short = paste(&mut app, &ctx, &handle, 0);
    assert!(answer(&short).unwrap_err().contains("too short"));
    let unknown = paste(&mut app, &ctx, "SECRET_X_0000000", 0);
    assert!(answer(&unknown).unwrap_err().contains("no secret"));
    assert!(!app.secret_api.is_asking());
}

#[test]
fn input_while_the_user_decides_cancels_the_paste() {
    let (mut app, ctx) = app();
    let handle = with_vault(&mut app, "swap-secret-0001", true);
    let pending = paste(&mut app, &ctx, &handle, 0);
    app.tabs[0].output.record_input_bytes(b"cat > /tmp/x\r");
    app.answer_secret_prompt(&ctx, SecretAnswer::Paste);
    assert!(answer(&pending).unwrap_err().contains("other input"));
    assert_eq!(inputs(&app, 0), 1);
}
