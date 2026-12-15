//! Now Playing Status: shows the music playing on this PC in the user's Telegram status.

#[cfg(windows)]
pub mod app_windows;
#[cfg(windows)]
pub mod apps;
pub mod autostart;
#[cfg(windows)]
pub mod browser;
#[cfg(windows)]
pub mod commands;
pub mod emoji_access;
pub mod emoji_packs;
#[cfg(windows)]
pub mod emoji_pictures;
#[cfg(windows)]
pub mod engine;
#[cfg(windows)]
pub mod flyout;
pub mod listening;
pub mod media;
#[cfg(windows)]
pub mod players;
#[cfg(windows)]
pub mod power;
pub mod problem;
pub mod profile;
pub mod settings;
pub mod setup;
pub mod snapshot;
pub mod state;
pub mod telegram;
pub mod token;
#[cfg(windows)]
pub mod tray;
pub mod updates;

/// Builds the Tauri application and runs its event loop until the app exits.
pub fn run() {
    #[expect(
        clippy::disallowed_methods,
        reason = "tauri::generate_context! expands to .unwrap() / .expect() that cannot be rewritten"
    )]
    let context = tauri::generate_context!();

    // Two instances would each write the bio and restore it over the other.
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_app, _args, _cwd| {}));
    #[cfg(windows)]
    let builder = builder
        .register_asynchronous_uri_scheme_protocol(
            emoji_pictures::SCHEME,
            |_context, request, responder| {
                let path = request.uri().path().to_owned();
                tauri::async_runtime::spawn(async move {
                    responder.respond(emoji_pictures::respond(&path).await);
                });
            },
        )
        .invoke_handler(tauri::generate_handler![
            commands::about::open_link,
            commands::flyout::fit_flyout,
            commands::flyout::get_snapshot,
            commands::flyout::quit,
            commands::flyout::retry,
            commands::flyout::set_broadcasting_paused,
            commands::settings::add_emoji,
            commands::settings::add_emoji_list,
            commands::settings::find_emoji_pack,
            commands::settings::get_autostart,
            commands::settings::get_settings,
            commands::settings::open_settings,
            commands::settings::remove_emoji,
            commands::settings::remove_player,
            commands::settings::set_all_emoji_picked,
            commands::settings::set_autostart,
            commands::settings::set_emoji_picked,
            commands::settings::set_fixed_emoji,
            commands::settings::set_player_allowed,
            commands::settings::set_settings,
            commands::setup::bound_owner,
            commands::setup::check_business,
            commands::setup::check_token,
            commands::setup::confirm_owner,
            commands::setup::emoji_access_granted,
            commands::setup::forget_token,
            commands::setup::open_bot,
            commands::setup::open_setup,
            commands::setup::reject_owner,
            commands::setup::request_emoji_access,
            commands::setup::save_token,
            commands::setup::stored_bot,
            commands::setup::watch_owner,
            commands::window::apply_window_backdrop,
            commands::window::close_window,
            commands::window::reveal_window,
        ])
        .setup(|app| {
            use tauri::Manager as _;
            let settings = settings::SettingsStore::open()?;
            let (power_events, power) = tokio::sync::mpsc::unbounded_channel();
            if let Err(error) = power::watch(power_events) {
                eprintln!("the bio will not be restored before sleep: {error}");
            }
            commands::settings::announce_changes(app.handle(), &settings);
            players::discover(settings.clone());
            let engine = engine::Engine::start(settings.clone(), power);
            let snapshot = engine.snapshot();
            // Before the windows: a page's first command may need them.
            app.manage(settings);
            app.manage(engine);
            app.manage(commands::setup::OwnerWatch::default());
            flyout::create(app.handle(), snapshot.clone())?;
            tray::create(app.handle(), snapshot.clone())?;
            open_wizard_if_needed(app.handle(), snapshot);
            Ok(())
        });

    match builder.build(context) {
        Ok(app) => app.run(on_event),
        Err(error) => {
            eprintln!("Now Playing Status failed to start: {error}");
            std::process::exit(1);
        }
    }
}

/// Opens the setup wizard once the engine's first try to start shows setup is not done.
#[cfg(windows)]
fn open_wizard_if_needed(
    app: &tauri::AppHandle,
    mut snapshot: tokio::sync::watch::Receiver<snapshot::Snapshot>,
) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if snapshot.changed().await.is_err() || !snapshot.borrow().needs_setup {
            return;
        }
        if let Err(error) = app_windows::open(&app, &app_windows::WIZARD) {
            eprintln!("could not open the setup wizard: {error}");
        }
    });
}

#[cfg(windows)]
fn on_event(app: &tauri::AppHandle, event: tauri::RunEvent) {
    use tauri::Manager as _;

    let tauri::RunEvent::ExitRequested { api, code, .. } = event else {
        return;
    };
    let Some(engine) = app.try_state::<engine::Engine>() else {
        return;
    };
    // Every exit request waits until the user's own profile is back; once it is, the request
    // made by `exit` below goes through.
    if engine.is_stopped() {
        return;
    }
    api.prevent_exit();
    if !engine.begin_stop() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(engine) = app.try_state::<engine::Engine>() {
            engine.stop().await;
        }
        app.exit(code.unwrap_or(0));
    });
}

#[cfg(not(windows))]
fn on_event(_app: &tauri::AppHandle, _event: tauri::RunEvent) {}
