pub mod commands;
mod cover_protocol;
mod events;
mod intent_order;
pub mod ipc_contract;
mod log_file;
mod opened_files;

use std::sync::{Mutex, PoisonError};

use tauri::{LogicalSize, Manager, Size, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

const STARTUP_MAX_MONITOR_RATIO: f64 = 0.94;
const STARTUP_TARGET_ASPECT_RATIO: f64 = 16.0 / 10.0;
const STARTUP_PREFERRED_WIDTH: f64 = 1600.0;
const STARTUP_MIN_WIDTH: f64 = 1440.0;
const STARTUP_MIN_HEIGHT: f64 = 900.0;

fn monitor_fit_window_size(
    work_area_width: u32,
    work_area_height: u32,
    scale_factor: f64,
) -> Option<(f64, f64)> {
    if work_area_width == 0 || work_area_height == 0 {
        return None;
    }
    if !scale_factor.is_finite() || scale_factor <= 0.0 {
        return None;
    }

    let logical_work_area_width = (work_area_width as f64) / scale_factor;
    let logical_work_area_height = (work_area_height as f64) / scale_factor;

    let max_width = (logical_work_area_width * STARTUP_MAX_MONITOR_RATIO).floor();
    let max_height = (logical_work_area_height * STARTUP_MAX_MONITOR_RATIO).floor();

    if max_width == 0.0 || max_height == 0.0 {
        return None;
    }

    let mut width = max_width.min(STARTUP_PREFERRED_WIDTH);
    let mut height = (width / STARTUP_TARGET_ASPECT_RATIO).round();

    if height > max_height {
        height = max_height;
        width = (height * STARTUP_TARGET_ASPECT_RATIO).round();
    }

    width = width.min(max_width);
    height = height.min(max_height);

    if width < STARTUP_MIN_WIDTH || height < STARTUP_MIN_HEIGHT {
        width = max_width;
        height = max_height;
    }

    Some((width.max(1.0), height.max(1.0)))
}

fn configure_startup_window(window: &WebviewWindow) -> Result<(), tauri::Error> {
    let monitor = window.current_monitor()?.or(window.primary_monitor()?);
    let Some(monitor) = monitor else {
        return Ok(());
    };

    let monitor_size = monitor.size();
    let scale_factor = monitor.scale_factor();
    if let Some((width, height)) =
        monitor_fit_window_size(monitor_size.width, monitor_size.height, scale_factor)
    {
        window.set_size(Size::Logical(LogicalSize::new(width, height)))?;
        window.center()?;
        log::info!(
            "Startup window fit to monitor: monitor={}x{} @{}x, window={}x{} logical",
            monitor_size.width,
            monitor_size.height,
            scale_factor,
            width,
            height
        );
    }

    Ok(())
}

fn start_engine(app: &tauri::App) -> abb_engine::Result<abb_engine::Engine> {
    let resolve = |kind: &str, path: tauri::Result<std::path::PathBuf>| {
        path.map_err(|error| {
            abb_engine::AppError::General(format!(
                "Failed to resolve app {kind} directory: {error}"
            ))
        })
    };
    abb_engine::Engine::start(abb_engine::EngineConfig {
        cache_dir: resolve("cache", app.path().app_cache_dir())?,
        config_dir: resolve("config", app.path().app_config_dir())?,
        app_identifier: app.config().identifier.clone(),
        events: std::sync::Arc::new(events::TauriEvents(app.handle().clone())),
    })
}

const PRODUCTION_IDENTIFIER: &str = "com.audiobook-boss";

const BUILD_REVISION: &str = match option_env!("ABB_BUILD_REVISION") {
    Some(revision) => revision,
    None => "unknown",
};

fn window_title(identifier: &str, product_name: &str, revision: &str) -> Option<String> {
    (identifier != PRODUCTION_IDENTIFIER)
        .then(|| format!("{product_name} [{identifier} · {revision}]"))
}

fn refuses_production_identity(is_dev: bool, debug_build: bool, identifier: &str) -> bool {
    (is_dev || debug_build) && identifier == PRODUCTION_IDENTIFIER
}

fn production_identity_refusal() -> String {
    format!(
        "This development build carries the installed app's identity \
         ({PRODUCTION_IDENTIFIER}), so it would use your real settings, stored \
         credentials, and output folder. Launch it with `bun run tauri dev`, \
         or build the app with `bun run app:build`."
    )
}

fn quit_with_startup_dialog(app: &tauri::App, title: &str, message: String) {
    if let Some(window) = app.get_webview_window("main") {
        if let Err(error) = window.hide() {
            log::warn!("The ABB startup window stayed visible: {error}");
        }
    }
    let handle = app.handle().clone();
    app.dialog()
        .message(message)
        .title(title)
        .show(move |_| handle.exit(0));
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum QuitPhase {
    #[default]
    Running,
    Asking,
    ShuttingDown,
    Exiting,
}

enum QuitInput {
    Request,
    QuitAnyway(abb_engine::QuitConsent),
}

#[derive(Debug, PartialEq)]
enum QuitAction {
    Ask(abb_engine::RunningWork),
    ShutDown,
    Nothing,
    Release,
}

#[derive(Default)]
struct Quit {
    phase: Mutex<QuitPhase>,
}

impl Quit {
    fn advance(
        &self,
        input: QuitInput,
        close_for_quit: impl FnOnce(&abb_engine::QuitConsent) -> Result<(), abb_engine::RunningWork>,
    ) -> QuitAction {
        let mut phase = self.phase.lock().unwrap_or_else(PoisonError::into_inner);
        let close = |consent: &abb_engine::QuitConsent| match close_for_quit(consent) {
            Ok(()) => (QuitPhase::ShuttingDown, QuitAction::ShutDown),
            Err(running) => (QuitPhase::Asking, QuitAction::Ask(running)),
        };
        let (next, action) = match (*phase, input) {
            (QuitPhase::Running, QuitInput::Request) => close(&abb_engine::QuitConsent::default()),
            (QuitPhase::Asking, QuitInput::QuitAnyway(consent)) => close(&consent),
            (QuitPhase::Exiting, QuitInput::Request) => (QuitPhase::Exiting, QuitAction::Release),
            (current, _) => (current, QuitAction::Nothing),
        };
        *phase = next;
        action
    }

    fn keep_open(&self) {
        let mut phase = self.phase.lock().unwrap_or_else(PoisonError::into_inner);
        if *phase == QuitPhase::Asking {
            *phase = QuitPhase::Running;
        }
    }

    fn commit_exit(&self) {
        let mut phase = self.phase.lock().unwrap_or_else(PoisonError::into_inner);
        if *phase == QuitPhase::ShuttingDown {
            *phase = QuitPhase::Exiting;
        }
    }

    fn exit_committed(&self) -> bool {
        *self.phase.lock().unwrap_or_else(PoisonError::into_inner) == QuitPhase::Exiting
    }
}

const SHUTDOWN_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

#[derive(Debug)]
enum ShutdownWait<T> {
    Finished(T),
    QuitChosen,
}

async fn settle_or_ask<T, A>(
    shutdown: impl std::future::Future<Output = T>,
    mut keep_waiting: impl FnMut() -> A,
) -> ShutdownWait<T>
where
    A: std::future::Future<Output = bool>,
{
    tokio::pin!(shutdown);
    loop {
        if let Ok(outcome) = tokio::time::timeout(SHUTDOWN_WAIT, &mut shutdown).await {
            return ShutdownWait::Finished(outcome);
        }
        if !keep_waiting().await {
            return ShutdownWait::QuitChosen;
        }
    }
}

async fn ask_to_retry_settings_save(app: tauri::AppHandle, reason: String) -> bool {
    let (answer, answered) = tokio::sync::oneshot::channel();
    app.dialog()
        .message(format!(
            "ABB could not save your settings: {reason} Quitting now loses the changes \
             made since they were last saved."
        ))
        .title("Settings not saved")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Retry".to_string(),
            "Quit Anyway".to_string(),
        ))
        .show(move |retry| {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the quit flow has stopped waiting if the receiver is gone"
            )]
            let _ = answer.send(retry);
        });
    answered.await.unwrap_or(false)
}

async fn ask_to_keep_waiting(app: tauri::AppHandle) -> bool {
    let (answer, answered) = tokio::sync::oneshot::channel();
    app.dialog()
        .message(
            "ABB is still finishing: metadata changes are being written and running work \
             is stopping. Quitting now can leave those changes unsaved.",
        )
        .title("Still finishing")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Keep Waiting".to_string(),
            "Quit Now".to_string(),
        ))
        .show(move |wait| {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the quit flow has stopped waiting if the receiver is gone"
            )]
            let _ = answer.send(wait);
        });
    answered.await.unwrap_or(false)
}

async fn quit_when_saved<S, W, R>(
    mut shutdown: impl FnMut() -> S,
    mut keep_waiting: impl FnMut() -> W,
    mut retry_save: impl FnMut(String) -> R,
) where
    S: std::future::Future<Output = abb_engine::ShutdownOutcome>,
    W: std::future::Future<Output = bool>,
    R: std::future::Future<Output = bool>,
{
    loop {
        match settle_or_ask(shutdown(), &mut keep_waiting).await {
            ShutdownWait::Finished(abb_engine::ShutdownOutcome::Settled) => break,
            ShutdownWait::Finished(abb_engine::ShutdownOutcome::SettingsUnsaved { error }) => {
                if !retry_save(error.message).await {
                    log::warn!("Quit with unsaved settings, at the user's choice");
                    break;
                }
            }
            ShutdownWait::QuitChosen => {
                log::warn!("Quit before the engine settled, at the user's choice");
                break;
            }
        }
    }
}

fn shut_down_then_exit(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(engine) = app.try_state::<abb_engine::Engine>() {
            let engine = engine.inner().clone();
            quit_when_saved(
                || engine.shutdown(),
                || ask_to_keep_waiting(app.clone()),
                |reason| ask_to_retry_settings_save(app.clone(), reason),
            )
            .await;
        }
        app.state::<Quit>().commit_exit();
        app.exit(0);
    });
}

fn settle_unheld_exit<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let held = app
        .try_state::<Quit>()
        .is_some_and(|quit| quit.exit_committed());
    let Some(engine) = app.try_state::<abb_engine::Engine>().filter(|_| !held) else {
        return;
    };
    log::warn!("Quit arrived past the hold, so ABB asked nothing and settles what it can");
    let settled = tauri::async_runtime::block_on(async {
        tokio::time::timeout(SHUTDOWN_WAIT, engine.shutdown()).await
    });
    match settled {
        Ok(abb_engine::ShutdownOutcome::Settled) => {}
        Ok(abb_engine::ShutdownOutcome::SettingsUnsaved { error }) => {
            log::error!("Quit with unsaved settings: {}", error.message);
        }
        Err(_) => log::error!("Quit before the engine settled"),
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

#[derive(Debug, PartialEq)]
struct QuitPrompt {
    title: &'static str,
    message: String,
}

fn quit_prompt(running: &abb_engine::RunningWork) -> QuitPrompt {
    let waiting = (running.exports == 0 && running.waiting_writes > 0).then(|| {
        format!(
            "Metadata changes for {} wait to be saved. Quitting saves them first.",
            plural(running.waiting_writes, "file", "files")
        )
    });
    let exports = (running.exports > 0).then(|| {
        let exports = plural(running.exports, "export is", "exports are");
        if running.waiting_writes == 0 {
            format!("{exports} still running. Quitting cancels them.")
        } else {
            format!(
                "{exports} still running, and metadata changes for {} wait for them. \
                 Quitting cancels the exports and saves those changes first.",
                plural(running.waiting_writes, "file", "files")
            )
        }
    });
    let downloads = (running.acquisitions > 0).then(|| {
        format!(
            "{} still running. Quitting stops {} and discards what was downloaded.",
            plural(
                running.acquisitions,
                "Audible download is",
                "Audible downloads are"
            ),
            if running.acquisitions == 1 {
                "it"
            } else {
                "them"
            }
        )
    });
    match (exports.or(waiting), downloads) {
        (Some(work), None) if running.exports > 0 => QuitPrompt {
            title: "Exports are still running",
            message: work,
        },
        (Some(work), None) => QuitPrompt {
            title: "Saves are still waiting",
            message: work,
        },
        (Some(work), Some(downloads)) => QuitPrompt {
            title: "Work is still running",
            message: format!("{work} {downloads}"),
        },
        (None, downloads) => QuitPrompt {
            title: "Downloads are still running",
            message: downloads.unwrap_or_default(),
        },
    }
}

fn hold_quit(app: &tauri::AppHandle) -> bool {
    advance_quit(app, QuitInput::Request)
}

fn advance_quit(app: &tauri::AppHandle, input: QuitInput) -> bool {
    let action = app.state::<Quit>().advance(input, |consent| {
        app.try_state::<abb_engine::Engine>()
            .map_or(Ok(()), |engine| engine.close_for_quit(consent))
    });
    match action {
        QuitAction::Ask(running) => ask_to_quit(app, &running),
        QuitAction::ShutDown => shut_down_then_exit(app),
        QuitAction::Nothing => {}
        QuitAction::Release => return false,
    }
    true
}

const QUIT_ITEM: &str = "abb-quit";

fn quit_item_pressed(app: &tauri::AppHandle) {
    let press = app
        .try_state::<abb_engine::Engine>()
        .map_or(abb_engine::QuitPress::Proceed, |engine| {
            engine.quit_pressed()
        });
    log::info!("Quit pressed: {press:?}");
    if press == abb_engine::QuitPress::Proceed {
        hold_quit(app);
    }
}

#[cfg(target_os = "macos")]
fn take_over_quit_item(app: &tauri::AppHandle) -> tauri::Result<()> {
    let app_menu = app
        .menu()
        .and_then(|menu| menu.items().ok())
        .and_then(|items| items.first().and_then(|item| item.as_submenu().cloned()));
    let Some(app_menu) = app_menu else {
        log::error!("ABB found no app menu, so the Quit shortcut skips the quit hold");
        return Ok(());
    };
    let is_quit = |item: &tauri::menu::MenuItemKind<tauri::Wry>| {
        item.as_predefined_menuitem()
            .is_some_and(|item| item.text().is_ok_and(|text| text.starts_with("Quit")))
    };
    let Some(quit) = app_menu.items()?.into_iter().find(is_quit) else {
        log::error!("ABB found no Quit item, so the Quit shortcut skips the quit hold");
        return Ok(());
    };
    app_menu.remove(&quit)?;
    app_menu.append(&tauri::menu::MenuItem::with_id(
        app,
        QUIT_ITEM,
        format!("Quit {}", app.package_info().name),
        true,
        Some("CmdOrCtrl+Q"),
    )?)
}

fn ask_to_quit(app: &tauri::AppHandle, running: &abb_engine::RunningWork) {
    let prompt = quit_prompt(running);
    let consent = running.consent.clone();
    let answer_app = app.clone();
    app.dialog()
        .message(prompt.message)
        .title(prompt.title)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Quit Anyway".to_string(),
            "Keep Open".to_string(),
        ))
        .show(move |quit| {
            if quit {
                advance_quit(&answer_app, QuitInput::QuitAnyway(consent));
            } else {
                answer_app.state::<Quit>().keep_open();
            }
        });
}

pub fn run() {
    let context = tauri::generate_context!();
    let identity_refused = refuses_production_identity(
        tauri::is_dev(),
        cfg!(debug_assertions),
        &context.config().identifier,
    );
    if identity_refused {
        eprintln!("{}", production_identity_refusal());
    } else {
        log_file::init_logger(&context.config().identifier);
    }

    log::info!("Starting AudioBook Boss application");

    let specta_builder = ipc_contract::builder();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(opened_files::HeldFiles::default())
        .invoke_handler(specta_builder.invoke_handler())
        .register_asynchronous_uri_scheme_protocol(cover_protocol::SCHEME, cover_protocol::handle)
        .on_menu_event(|app, event| {
            if event.id() == QUIT_ITEM {
                quit_item_pressed(app);
            }
        })
        .setup(move |app| {
            specta_builder.mount_events(app);
            log::info!(
                "build_identity app_id={} app_version={} revision={} pid={} run_id={} {}",
                app.config().identifier,
                env!("CARGO_PKG_VERSION"),
                BUILD_REVISION,
                std::process::id(),
                std::env::var("ABB_RUN_ID").unwrap_or_else(|_| "unscoped".into()),
                abb_engine::media_build_identity()
            );
            app.manage(Quit::default());
            #[cfg(target_os = "macos")]
            {
                if let Err(error) = take_over_quit_item(app.handle()) {
                    log::error!("ABB could not take over the Quit menu item: {error}");
                }
            }
            app.manage(commands::FrontendLink::default());
            if identity_refused {
                quit_with_startup_dialog(
                    app,
                    "Development build refused",
                    production_identity_refusal(),
                );
                return Ok(());
            }
            match start_engine(app) {
                Ok(engine) => {
                    opened_files::import_on_start(app.handle(), &engine);
                    app.manage(engine)
                }
                Err(error @ abb_engine::AppError::AlreadyRunning(_)) => {
                    quit_with_startup_dialog(app, "ABB is already running", error.to_string());
                    return Ok(());
                }
                Err(error) => {
                    quit_with_startup_dialog(app, "ABB could not start", error.to_string());
                    return Ok(());
                }
            };

            if let Some(main_window) = app.get_webview_window("main") {
                if let Err(error) = configure_startup_window(&main_window) {
                    log::warn!(
                        "Failed to fit startup window to monitor work area: {}",
                        error
                    );
                }
                let config = app.config();
                let product_name = config.product_name.as_deref().unwrap_or_default();
                if let Some(title) = window_title(&config.identifier, product_name, BUILD_REVISION)
                {
                    if let Err(error) = main_window.set_title(&title) {
                        log::warn!("Failed to set the development window title: {error}");
                    }
                }
            }

            Ok(())
        })
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| match event {
            tauri::RunEvent::ExitRequested { api, .. } if hold_quit(app) => {
                api.prevent_exit();
            }
            tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } if hold_quit(app) => {
                api.prevent_close();
            }
            tauri::RunEvent::Exit => settle_unheld_exit(app),
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Opened { urls } => opened_files::open(app, urls),
            _ => {}
        });
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "lib_quit_tests.rs"]
mod quit_tests;
