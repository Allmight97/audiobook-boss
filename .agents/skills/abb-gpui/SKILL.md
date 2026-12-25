---
name: abb-gpui
description: "ABB frontend work in crates/abb-app on raw gpui and gpui-base: building, reviewing, or debugging views, dialogs, controls, focus, layout, and view state, or visual QA of headless screenshots before a visible change lands."
---

# AudioBook Boss GPUI

ABB renders with raw `gpui` plus headless `gpui-base` behavior, styled by ABB's `Theme` (`crates/abb-app/src/theme.rs`) and UI kit (`crates/abb-app/src/ui/`). Styled `gpui-kit` components, `cx.theme()`, and `gpui_kit::driver` do not exist here; translate upstream examples to ABB's `Theme` and kit.

If you received screenshots to review with no code edits, go straight to [VISUAL-QA.md](VISUAL-QA.md).

## Controls and state

- Extend the kit in `crates/abb-app/src/ui/` before styling a control inline so every interaction state stays in one place.
- Give each interactive control distinct rest, hover, focus, and disabled states in both `DARK` and `LIGHT`. Build it from `ui::button`, `ui::focusable` or `ui::menu::Menu` so Tab reaches it and Space and Enter press it.
- A GPUI box shadow fills the area under its element, so use `Ring::Outside` only on a control with an opaque fill and `Ring::Inside` elsewhere.
- In GPUI, `overflow_hidden()` clips to a rectangular box rather than `rounded_*()`. Round inner fill or image corners explicitly inside rounded containers (for example, `rounded_l_full()` / `rounded_r_full()` on split-button halves inside a `rounded_full()` border).
- Key repeated controls to domain identity rather than list index so retained state survives reorders. Give anything a test measures a `debug_selector`.
- Escape closes the topmost overlay and returns focus to its trigger.
- Name the object and verb in action copy (`Remove "Book 3"?` with `Remove`).

## Platform gap

On Linux, take Open With files from launch arguments. `gpui_platform_linux` 0.3.0 stores the `on_open_urls` callback but never calls it.

## Harness facts

- `Theme::with_override` applies only inside its closure; wrap every update, dispatch, and capture of a themed visual test in it.
- Bounds come from `TestAppContext` while pixels come from `HeadlessAppContext`; keep window size, scale factor (`2.0`), and text system identical so hover coordinates match.
- A keyboard click fires on key-up and `simulate_keystrokes` sends only key-down; press Space and Enter with `test_support::press`.
- Register every visual scenario through `for_each_theme` in `crates/abb-app/src/workspace/visual_tests.rs` so both themes run automatically.

## Proving behavior

Read the accessibility tree first, and take a screenshot only for what it cannot show: color, spacing, clipping and images.

- In a test, read names, values and states with `test_support::Tree` and press with `test_support::press_as_agent`. Every GPUI test already fails when a control has no name, on-screen text is unreadable, or a press bypasses `ui::press`.
- In the running app, open a `cargo xtask bundle --debug` build under its own `ABB_APP_IDENTIFIER` and drive it with Cua Driver, if installed, or another accessibility client. Read, act, then read again to confirm the effect. With Cua Driver, every read cancels the element tokens from the one before.

## Visual QA

Run these steps for any change to how something looks:

1. **Pin.** Assert reproducible pixel or geometry rules (corner bleed, hover fill change, alignment) in `crates/abb-app/src/workspace/visual_tests.rs` and interaction/dispatch rules in GPUI tests. Done when a test fails without your change.
2. **Capture.** Run `cargo xtask visual`. If the changed surface or state has no capture, add one first. Done when the run prints fresh PNGs for every changed surface and state in both themes.
3. **Review.** Give a fresh-context reviewer that can read images [VISUAL-QA.md](VISUAL-QA.md), the PNG paths, and one sentence stating the intended change. Pass no diff or expected verdict. If you cannot start one, open every PNG yourself and judge it against VISUAL-QA.md, and say that you did. Done when every listed PNG has a verdict and any coverage gap is named.
4. **Resolve.** Fix each blocking finding and recapture, or report why a finding was dropped. Done when a fresh review has no blocking findings; cite the capture directory in your reply.

## Upstream

Adapted from `longbridge/gpui-kit` skills at the `gpui-base` release pinned in `Cargo.toml` (Apache-2.0; design-guide prose CC BY 4.0). Ignore its `gpui_kit::` styled-component paths.

- GPUI mechanics (actions, async, contexts, entities, events, focus, `ElementId`, layout):
  https://github.com/longbridge/gpui-kit/tree/v1.1.0/skills/gpui-kit/references/gpui
- Coding guides (`Choose the right unit`, `State ownership`, `Stable identity`, `Events, actions, and focus`, `Common failure modes`):
  https://github.com/longbridge/gpui-kit/blob/v1.1.0/skills/gpui-kit/references/coding-guides.md
- Design guides for new screens (`Start from the task`, `Interaction states`, `Feedback and overlays`, `Interface language`, `Design review checklist`):
  https://github.com/longbridge/gpui-kit/blob/v1.1.0/skills/gpui-kit-design-guides/references/design-guides.md
