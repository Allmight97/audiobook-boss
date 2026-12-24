use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    div, prelude::*, px, size, App, Bounds, Context, IntoElement, PromptLevel, Render,
    TitlebarOptions, Window, WindowBounds, WindowOptions,
};

use crate::bridge::{BridgeConfig, EngineBridge};
use crate::covered::keep_controls_current;
use crate::link::SessionLink;
use crate::platform::{
    monitor_fit_window_size, production_identity_refusal, window_title, AppPaths, HeldFiles,
    LaunchIdentity, BUILD_REVISION, MIN_HEIGHT, MIN_WIDTH,
};
use crate::shell::{self, Shell};
use crate::theme::{color, Theme};
use crate::ui::base_text;
use crate::workspace::WorkspaceView;

pub struct StartupFailure {
    pub title: &'static str,
    pub message: String,
}

impl StartupFailure {
    fn could_not_start(message: String) -> Self {
        Self {
            title: "ABB could not start",
            message,
        }
    }

    pub fn refused() -> Self {
        Self {
            title: "Development build refused",
            message: production_identity_refusal(),
        }
    }
}

pub fn start_bridge(
    identity: &LaunchIdentity,
    paths: Option<AppPaths>,
) -> Result<Rc<EngineBridge>, StartupFailure> {
    let paths = paths.ok_or_else(|| {
        StartupFailure::could_not_start("ABB found no home folder for its settings.".into())
    })?;
    EngineBridge::start(BridgeConfig {
        cache_dir: paths.cache_dir,
        config_dir: paths.config_dir,
        app_identifier: identity.identifier.clone(),
    })
    .map(Rc::new)
    .map_err(|error| {
        let title = if matches!(error, abb_engine::AppError::AlreadyRunning(_)) {
            "ABB is already running"
        } else {
            "ABB could not start"
        };
        StartupFailure {
            title,
            message: error.to_string(),
        }
    })
}

struct FailureView(String);

impl Render for FailureView {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_appearance(window.appearance());
        base_text(div(), theme)
            .size_full()
            .p(px(16.0))
            .bg(color(theme.bg_main))
            .child(self.0.clone())
    }
}

fn show_failure(failure: StartupFailure, cx: &mut App) {
    log::error!("{}: {}", failure.title, failure.message);
    let opened = cx.open_window(WindowOptions::default(), move |window, cx| {
        let answer = window.prompt(
            PromptLevel::Critical,
            failure.title,
            Some(&failure.message),
            &["Quit"],
            cx,
        );
        cx.spawn(async move |cx| {
            if answer.await.is_err() {
                log::warn!("The startup failure prompt closed without an answer");
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
        cx.new(|_| FailureView(failure.message.clone()))
    });
    cx.spawn(async move |cx| {
        if let Err(error) = opened.await {
            log::error!("ABB could not open a window to say it could not start: {error}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

fn window_options(identity: &LaunchIdentity, cx: &App) -> WindowOptions {
    let fitted = cx.primary_display().and_then(|display| {
        let area = display.visible_bounds().size;
        monitor_fit_window_size(
            f64::from(f32::from(area.width)),
            f64::from(f32::from(area.height)),
        )
    });
    let (width, height) = fitted.unwrap_or((MIN_WIDTH, MIN_HEIGHT));
    let title = window_title(&identity.identifier, &identity.product_name, BUILD_REVISION)
        .unwrap_or_else(|| identity.product_name.clone());
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(width as f32), px(height as f32)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..TitlebarOptions::default()
        }),
        window_min_size: Some(size(px(MIN_WIDTH as f32), px(MIN_HEIGHT as f32))),
        app_id: Some(identity.identifier.clone()),
        ..WindowOptions::default()
    }
}

fn import_opened_files(link: SessionLink, held: Arc<HeldFiles>, cx: &mut App) {
    cx.spawn(async move |cx| loop {
        let paths = held.take();
        if !paths.is_empty() {
            cx.update(|cx| link.open_audio_files(paths, cx).detach());
        }
        held.arrived().await;
    })
    .detach();
}

fn open_main(identity: &LaunchIdentity, link: SessionLink, held: Arc<HeldFiles>, cx: &mut App) {
    shell::install(
        Shell {
            link: link.clone(),
            quit: Rc::default(),
        },
        &identity.product_name,
        cx,
    );
    let options = window_options(identity, cx);
    let view_link = link.clone();
    let opened = cx.open_window(options, |window, cx| {
        window.on_window_should_close(cx, |_, cx| !shell::hold_quit(cx));
        keep_controls_current(window, cx);
        let workspace = cx.new(|cx| WorkspaceView::new(view_link, window, cx));
        cx.new(|cx| gpui_base::Root::new(workspace, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(error) = opened.await {
            let message = format!("The main window did not open: {error}");
            cx.update(|cx| show_failure(StartupFailure::could_not_start(message), cx));
        }
    })
    .detach();
    link.pump_events(cx).detach();
    import_opened_files(link, held, cx);
    cx.activate(true);
}

pub fn launch(
    identity: &LaunchIdentity,
    bridge: Result<Rc<EngineBridge>, StartupFailure>,
    held: Arc<HeldFiles>,
    cx: &mut App,
) {
    gpui_base::init(cx);
    let link = bridge
        .and_then(|bridge| SessionLink::new(bridge, cx).map_err(StartupFailure::could_not_start));
    match link {
        Ok(link) => open_main(identity, link, held, cx),
        Err(failure) => show_failure(failure, cx),
    }
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod tests;
