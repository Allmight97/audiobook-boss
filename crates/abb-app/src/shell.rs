use std::future::Future;
use std::rc::Rc;

use abb_engine::{QuitPress, RunningWork};
use gpui::{
    actions, App, Global, KeyBinding, Menu, MenuItem, OsAction, PromptLevel, SystemMenuType,
};

use crate::link::SessionLink;
use crate::quit::{quit_prompt, quit_when_saved, Quit, QuitAction, QuitInput};
use gpui_base::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};

actions!(
    abb,
    [
        About,
        QuitApp,
        Hide,
        HideOthers,
        ShowAll,
        Minimize,
        Zoom,
        SaveMetadata,
        OpenSettings,
        SelectAllTitles,
        SelectNextTitle,
        SelectPrevTitle,
        ExtendSelectNextTitle,
        ExtendSelectPrevTitle,
        SelectFirstTitle,
        PageUpTitles,
        PageDownTitles,
        DismissAudio,
        SelectLastTitle,
        RemoveSelectedTitle,
        ClearTitleSelection
    ]
);

#[derive(Clone)]
pub struct Shell {
    pub link: SessionLink,
    pub quit: Rc<Quit>,
}

impl Global for Shell {}

fn menus(product_name: &str) -> Vec<Menu> {
    vec![
        Menu::new(product_name.to_string()).items([
            MenuItem::action(format!("About {product_name}"), About),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(format!("Hide {product_name}"), Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action(format!("Quit {product_name}"), QuitApp),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
        ]),
    ]
}

fn with_active_window(cx: &mut App, act: impl FnOnce(&mut gpui::Window)) {
    let Some(window) = cx.active_window() else {
        return;
    };
    if window.update(cx, |_, window, _| act(window)).is_err() {
        log::debug!("The active window closed before its menu action ran");
    }
}

struct Primary {
    quit: &'static str,
    undo: &'static str,
    redo: &'static str,
    cut: &'static str,
    copy: &'static str,
    paste: &'static str,
    select_all: &'static str,
    save: &'static str,
    settings: &'static str,
}

#[cfg(target_os = "macos")]
const PRIMARY: Primary = Primary {
    quit: "cmd-q",
    undo: "cmd-z",
    redo: "cmd-shift-z",
    cut: "cmd-x",
    copy: "cmd-c",
    paste: "cmd-v",
    select_all: "cmd-a",
    save: "cmd-s",
    settings: "cmd-,",
};

#[cfg(not(target_os = "macos"))]
const PRIMARY: Primary = Primary {
    quit: "ctrl-q",
    undo: "ctrl-z",
    redo: "ctrl-shift-z",
    cut: "ctrl-x",
    copy: "ctrl-c",
    paste: "ctrl-v",
    select_all: "ctrl-a",
    save: "ctrl-s",
    settings: "ctrl-,",
};

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(PRIMARY.quit, QuitApp, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new(PRIMARY.undo, Undo, None),
        KeyBinding::new(PRIMARY.redo, Redo, None),
        KeyBinding::new(PRIMARY.cut, Cut, None),
        KeyBinding::new(PRIMARY.copy, Copy, None),
        KeyBinding::new(PRIMARY.paste, Paste, None),
        KeyBinding::new(PRIMARY.select_all, SelectAll, None),
        KeyBinding::new(PRIMARY.save, SaveMetadata, None),
        KeyBinding::new(PRIMARY.settings, OpenSettings, None),
        KeyBinding::new(
            PRIMARY.select_all,
            SelectAllTitles,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
        KeyBinding::new(
            "down",
            SelectNextTitle,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
        KeyBinding::new(
            "up",
            SelectPrevTitle,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
        KeyBinding::new(
            "shift-down",
            ExtendSelectNextTitle,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
        KeyBinding::new(
            "shift-up",
            ExtendSelectPrevTitle,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
        KeyBinding::new("escape", DismissAudio, Some("AudioPopover")),
        KeyBinding::new(
            "pageup",
            PageUpTitles,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
        KeyBinding::new(
            "pagedown",
            PageDownTitles,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
        KeyBinding::new(
            "home",
            SelectFirstTitle,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
        KeyBinding::new(
            "end",
            SelectLastTitle,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
        KeyBinding::new(
            "backspace",
            RemoveSelectedTitle,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
        KeyBinding::new(
            "delete",
            RemoveSelectedTitle,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
        KeyBinding::new(
            "escape",
            ClearTitleSelection,
            Some(crate::workspace::FILE_LIST_CONTEXT),
        ),
    ]);
    crate::ui::dialog::bind_keys(cx);
}

pub fn install(shell: Shell, product_name: &str, cx: &mut App) {
    cx.set_global(shell);
    bind_keys(cx);
    #[cfg(target_os = "macos")]
    cx.on_action(|_: &About, _| crate::platform::show_about_panel());
    cx.on_action(|_: &QuitApp, cx| quit_pressed(cx));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Minimize, cx| with_active_window(cx, |window| window.minimize_window()));
    cx.on_action(|_: &Zoom, cx| with_active_window(cx, |window| window.zoom_window()));
    cx.set_menus(menus(product_name));
    cx.on_app_quit(|cx| {
        let shell = cx.global::<Shell>().clone();
        shell.link.settle_unheld_exit(&shell.quit);
        async {}
    })
    .detach();
}

fn quit_pressed(cx: &mut App) {
    let press = cx.global::<Shell>().link.quit_pressed();
    log::info!("Quit pressed: {press:?}");
    if press == QuitPress::Proceed {
        hold_quit(cx);
    }
}

pub fn hold_quit(cx: &mut App) -> bool {
    advance_quit(QuitInput::Request, cx)
}

fn advance_quit(input: QuitInput, cx: &mut App) -> bool {
    let shell = cx.global::<Shell>().clone();
    match shell
        .quit
        .advance(input, |consent| shell.link.close_for_quit(consent))
    {
        QuitAction::Ask(running) => ask_to_quit(&shell, &running, cx),
        QuitAction::ShutDown => shut_down_then_exit(shell, cx),
        QuitAction::Nothing => {}
        QuitAction::Release => return false,
    }
    true
}

pub fn ask(
    title: &str,
    message: &str,
    yes: &'static str,
    no: &'static str,
    cx: &mut App,
) -> impl Future<Output = Option<bool>> + use<> {
    let window = cx.active_window().or_else(|| cx.windows().first().copied());
    let answer = window.and_then(|window| {
        window
            .update(cx, |_, window, cx| {
                window.prompt(PromptLevel::Warning, title, Some(message), &[yes, no], cx)
            })
            .ok()
    });
    if answer.is_none() {
        log::warn!("ABB had no window to ask \"{title}\", so neither choice was made");
    }
    async move {
        match answer {
            Some(answer) => match answer.await {
                Ok(0) => Some(true),
                Ok(1) => Some(false),
                _ => {
                    log::warn!("The prompt closed without a decision");
                    None
                }
            },
            None => None,
        }
    }
}

fn ask_to_quit(shell: &Shell, running: &RunningWork, cx: &mut App) {
    let prompt = quit_prompt(running);
    let consent = running.consent.clone();
    let quit = Rc::clone(&shell.quit);
    cx.spawn(async move |cx| {
        let answer = cx.update(|cx| {
            ask(
                prompt.title,
                &prompt.message,
                "Quit Anyway",
                "Keep Open",
                cx,
            )
        });
        if answer.await == Some(true) {
            cx.update(|cx| advance_quit(QuitInput::QuitAnyway(consent), cx));
        } else {
            quit.keep_open();
        }
    })
    .detach();
}

async fn keep_saving(answer: impl Future<Output = Option<bool>>) -> bool {
    if let Some(retry) = answer.await {
        return retry;
    }
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    true
}

fn shut_down_then_exit(shell: Shell, cx: &mut App) {
    cx.spawn(async move |cx| {
        let (waiting, saving) = (cx.clone(), cx.clone());
        quit_when_saved(
            || shell.link.shutdown(),
            || {
                keep_saving(waiting.update(|cx| {
                    ask(
                        "Still finishing",
                        "ABB is still finishing: metadata changes are being written and running \
                         work is stopping. Quitting now can leave those changes unsaved.",
                        "Keep Waiting",
                        "Quit Now",
                        cx,
                    )
                }))
            },
            |reason| {
                keep_saving(saving.update(|cx| {
                    let message = format!(
                        "ABB could not save your settings: {reason} Quitting now loses the \
                         changes made since they were last saved."
                    );
                    ask("Settings not saved", &message, "Retry", "Quit Anyway", cx)
                }))
            },
        )
        .await;
        shell.quit.commit_exit();
        cx.update(|cx| cx.quit());
    })
    .detach();
}

#[cfg(test)]
#[path = "shell_tests.rs"]
mod tests;
