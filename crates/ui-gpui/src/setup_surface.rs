//! Setup has its own keyboard-first card, not a search field behind a wizard.
//!
//! The card follows the installer's visual language: one centred surface on a
//! flat canvas, a prompt-marked header, flat option rows separated by rhythm
//! rather than boxes, and a footer that carries navigation and progress. Every
//! state is reachable from the keyboard, and no row is taller than another, so
//! moving between steps never resizes the card or shifts the content.
use crate::launcher_view::control;
use crate::visual::{self, keys};
use crate::*;
use ansa_onboarding::Step;
use daily::{SetupControl as Control, SetupSession};
use gpui::{Animation, AnimationExt, Div, FontWeight};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::list::ListItem;

/// Card metrics. Rows and insets share one grid: header, body and footer all
/// resolve their text column to [`INSET`], so rows, hints and keycaps line up.
const CARD_WIDTH: f32 = 600.;
const CARD_HEIGHT: f32 = 400.;
const ROW_HEIGHT: f32 = 48.;
const INSET: f32 = 20.;
const HAIRLINE: f32 = 0.1;
const STEP_TOTAL: usize = 3;

/// Fade a freshly built step into place so a transition reads as a change of
/// content rather than a hard cut. The id carries the step, so the animation
/// restarts exactly when the step does.
fn reveal<E>(id: (&'static str, usize), element: E) -> gpui::AnimationElement<E>
where
    E: gpui::Styled + gpui::IntoElement + 'static,
{
    element.with_animation(
        id,
        Animation::new(std::time::Duration::from_millis(150)),
        |element, progress| element.opacity(progress),
    )
}

fn wordmark(size: f32) -> Div {
    div()
        .font_family(visual::LOGO)
        .text_size(px(size))
        .line_height(px(size))
        .child("<ansa>")
}

fn label(step: Step, control: Control) -> &'static str {
    match (step, control) {
        (Step::Welcome, Control::Continue) => "Start setup",
        (Step::Welcome, Control::Close) => "Set up later",
        (Step::Shortcut, Control::Continue) => "Use this shortcut",
        (Step::TryLaunch, Control::Finish) => "Finish setup",
        (Step::TryLaunch, Control::Skip) => "Skip the test",
        (_, Control::Close) => "Close",
        _ => control.label(),
    }
}

/// The footer names the keyboard confirmation, not the row it happens to sit
/// under, so the action bar never reads as a duplicated list entry.
fn footer_label(step: Step, control: Control) -> &'static str {
    match control {
        Control::Continue if step == Step::Welcome => "Begin",
        Control::Continue | Control::Finish if step == Step::TryLaunch => "Finish",
        Control::Continue => "Select",
        Control::Reset => "Reset",
        Control::Skip => "Skip",
        Control::Close => "Back",
        _ => control.label(),
    }
}

/// Rows are options. Navigation, skip and reset live in the footer so the list
/// never mixes a choice with a way out of the card.
fn is_row(step: Step, control: Control) -> bool {
    match control {
        Control::Skip | Control::Reset => false,
        Control::Close => step == Step::Welcome,
        _ => true,
    }
}

impl Launcher {
    pub(crate) fn setup_surface(
        &self,
        setup: &SetupSession,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = setup.view(self.hotkey_registered());
        let completed = view.is_completed();
        let step = if completed { Step::Shortcut } else { view.step };
        let number = match step {
            Step::Welcome => 1,
            Step::Shortcut if completed => STEP_TOTAL,
            Step::Shortcut => 2,
            _ => STEP_TOTAL,
        };
        let palette = Palette::new(self.light);
        let theme = palette.theme;
        let muted = palette.subtle;
        let text = theme.text;
        let line = text.opacity(HAIRLINE);
        let focused = setup.focused();
        let header = match step {
            Step::Welcome => "",
            Step::Shortcut if completed => "Your shortcut",
            Step::Shortcut => "Pick a shortcut",
            _ => "Try a launch",
        };
        let live = self.summon_label();
        let target = if step == Step::TryLaunch {
            daily::find_launch_target(self.engine.catalog(), self.engine.selected_id())
                .and_then(|(id, _)| self.engine.catalog().iter().find(|item| item.id == id))
                .map(|item| item.title.clone())
        } else {
            None
        };
        let (canvas, surface) = if self.light {
            (0xf0f0f0, 0xffffff)
        } else {
            (0x101010, 0x1a1a1a)
        };

        // One notice line: persisted recovery warnings and live host messages
        // share it instead of stacking one paragraph per source.
        let mut notes = view.load_warning.into_iter().collect::<Vec<_>>();
        if let Some(message) = setup.message().filter(|text| !text.is_empty()) {
            notes.push(message.to_owned());
        } else if step == Step::Shortcut && !self.hotkey_registered() && !setup.recording {
            notes.push(format!("{live} is unavailable. Choose another shortcut."));
        }
        let notice = notes.first().cloned();

        let intro = match step {
            Step::Welcome => div()
                .px(px(INSET))
                .pt(px(16.))
                .pb(px(10.))
                .flex()
                .flex_col()
                .gap(px(9.))
                .child(wordmark(48.).text_color(text))
                .child(
                    div()
                        .max_w(px(440.))
                        .text_size(px(13.5))
                        .line_height(px(20.))
                        .text_color(muted)
                        .child(
                            "You’re already in it. Setup happens right here, the way you’ll use \
                             Ansa every day: arrows to move, Enter to choose.",
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .line_height(px(16.))
                        .text_color(muted.opacity(0.8))
                        .child("About a minute · nothing leaves this computer"),
                )
                .into_any_element(),
            Step::TryLaunch => div()
                .px(px(INSET))
                .pb(px(4.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .when_some(notice, |el, notice| {
                    el.child(
                        Alert::info("setup-notice", notice)
                            .xsmall()
                            .mb(px(2.))
                            .px(px(10.))
                            .py(px(6.))
                            .rounded(px(0.))
                            .border_0()
                            .border_l_2()
                            .border_color(text.opacity(0.4))
                            .bg(gpui::transparent_black())
                            .text_size(px(11.5))
                            .line_height(px(16.))
                            .text_color(muted),
                    )
                })
                .child(keys(&live.split('+').collect::<Vec<_>>(), palette))
                .child(
                    div()
                        .max_w(px(440.))
                        .text_size(px(13.))
                        .line_height(px(19.))
                        .text_color(muted)
                        .child(
                            "Press it anywhere to open Ansa, then search and press Enter to run \
                             something.",
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .line_height(px(16.))
                        .text_color(muted.opacity(0.8))
                        .child(if setup.launch_verified() {
                            "A launch is verified"
                        } else {
                            "No launch has been recorded yet"
                        }),
                )
                .into_any_element(),
            _ => div()
                .when_some(notice, |el, notice| {
                    el.child(
                        div().mx(px(INSET)).mb(px(10.)).child(
                            Alert::info("setup-notice", notice)
                                .xsmall()
                                .px(px(10.))
                                .py(px(7.))
                                .rounded(px(0.))
                                .border_0()
                                .border_l_2()
                                .border_color(text.opacity(0.4))
                                .bg(gpui::transparent_black())
                                .text_size(px(11.5))
                                .line_height(px(16.))
                                .text_color(muted),
                        ),
                    )
                })
                .into_any_element(),
        };

        let rows = setup
            .controls()
            .into_iter()
            .filter(|control| is_row(step, *control))
            .enumerate()
            .map(|(index, control)| {
                let selected = focused == Some(control);
                let shortcut = match control {
                    Control::Continue if step == Step::Shortcut => Some(setup.candidate),
                    Control::Preset(chord) => Some(chord),
                    _ => None,
                };
                let chord = shortcut.map(|chord| {
                    ansa_platform_api::hotkey::HotkeyBinding::parse(&chord.display())
                        .map(|binding| {
                            binding
                                .display(ansa_platform_api::host_lifecycle::HostBackend::current())
                        })
                        .unwrap_or_else(|_| chord.display())
                });
                let registered = chord.as_ref() == Some(&live) && self.hotkey_registered();
                // A hint is only written when it says something the label does
                // not: repeating "Enter to use it" on every row read as noise.
                let (title, hint) = match (&chord, control) {
                    (Some(chord), _) => (
                        chord.replace('+', " + "),
                        if registered {
                            Some("Registered now".to_owned())
                        } else if shortcut == Some(ansa_onboarding::Shortcut::documented_default())
                        {
                            Some("Default · Enter to use it".to_owned())
                        } else {
                            Some("Enter to use it".to_owned())
                        },
                    ),
                    (_, Control::RecordShortcut) if setup.recording => {
                        ("Listening…".to_owned(), Some("Esc to cancel".to_owned()))
                    }
                    (_, Control::RecordShortcut) => (
                        "Record your own…".to_owned(),
                        Some("Press any key combination".to_owned()),
                    ),
                    (_, Control::TestLaunch) => (
                        target
                            .as_ref()
                            .map(|title| format!("Open {title}"))
                            .unwrap_or_else(|| "Test launch".to_owned()),
                        Some("Runs a real application launch".to_owned()),
                    ),
                    (_, Control::Continue) => (
                        label(step, control).to_owned(),
                        Some(
                            if step == Step::Welcome {
                                "Shortcut, then a launch test"
                            } else {
                                "Saves and closes setup"
                            }
                            .to_owned(),
                        ),
                    ),
                    (_, Control::Close) => (
                        label(step, control).to_owned(),
                        Some(format!("Keep {live} · change it later in settings")),
                    ),
                    (_, Control::Finish) => (
                        if setup.launch_verified() {
                            label(step, control).to_owned()
                        } else {
                            "Finish without testing".to_owned()
                        },
                        Some(
                            if setup.launch_verified() {
                                "Closes setup and saves"
                            } else {
                                "Records a skipped launch test"
                            }
                            .to_owned(),
                        ),
                    ),
                    _ => (
                        label(step, control).to_owned(),
                        Some("Skip with a recorded note".to_owned()),
                    ),
                };
                let row = ListItem::new((control.id(), index))
                    .selected(selected)
                    .accessibility_label(title.clone())
                    .flex_none()
                    .h(px(ROW_HEIGHT))
                    .mx(px(8.))
                    .px(px(INSET - 8.))
                    .py(px(0.))
                    .rounded(px(10.))
                    .cursor_pointer()
                    .when_else(
                        selected,
                        |el| el.border_1().border_color(line),
                        |el| {
                            el.bg(text.opacity(0.03))
                                .border(px(1.))
                                .border_color(gpui::transparent_black())
                        },
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.setup_activate_control(control, window, cx)
                    }))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(13.5))
                                            .line_height(px(18.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(text)
                                            .child(title.clone()),
                                    )
                                    .when_some(hint, |el, hint| {
                                        el.child(
                                            div()
                                                .truncate()
                                                .text_size(px(11.5))
                                                .line_height(px(15.))
                                                .text_color(muted)
                                                .child(hint),
                                        )
                                    }),
                            )
                            .when_some(chord, |el, chord| {
                                el.child(keys(&chord.split('+').collect::<Vec<_>>(), palette))
                            })
                            // The dot column is always reserved so keycaps keep one
                            // right-aligned column whether or not a row is selected.
                            .child(
                                div().w(px(10.)).flex_none().flex().justify_center().child(
                                    div()
                                        .size(px(7.))
                                        .rounded_full()
                                        .when(selected, |el| el.bg(text.opacity(0.85))),
                                ),
                            ),
                    );
                #[cfg(feature = "upstream-candidate")]
                let row = row
                    .role(Role::Button)
                    .aria_label(title)
                    .aria_keyshortcuts("Enter Space");
                reveal(("setup-row", index), row).into_any_element()
            })
            .collect::<Vec<_>>();

        // The recording state replaces the list instead of joining it: no row
        // moves, and the only instruction on screen is the one that applies.
        // Owned so the recording panel can show it without borrowing the
        // session for the lifetime of the element.
        let recording_note = setup.message().map(ToOwned::to_owned);
        let body = if setup.recording {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .px(px(40.))
                .child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(21.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(text)
                        .child("Press a key combination"),
                )
                // Feedback while the camera owns the keyboard: a lone modifier
                // explains itself here instead of ending the recording.
                .when_some(recording_note, |el, message| {
                    el.child(
                        div()
                            .max_w(px(420.))
                            .text_center()
                            .text_size(px(11.5))
                            .line_height(px(16.))
                            .text_color(text.opacity(0.8))
                            .child(message),
                    )
                })
                .child(
                    div()
                        .text_size(px(11.5))
                        .line_height(px(16.))
                        .text_color(muted)
                        .child("Esc cancels and keeps the current shortcut"),
                )
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .pt(px(8.))
                // Rows read as separate choices, so they need air between them
                // rather than a continuous stack of rounded panels.
                .gap(px(8.))
                .child(intro)
                .children(rows)
                // Surplus height sits between the list and the action bar, so
                // the choices stay attached to the copy that explains them.
                .child(div().flex_1())
                .into_any_element()
        };

        // Three dashes read as position, not just count: the step behind you is
        // dimmer than the step you are on.
        let progress = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .children((1..=STEP_TOTAL).map(|item| {
                div()
                    .w(px(18.))
                    .h(px(3.))
                    .rounded_full()
                    .bg(text.opacity(if item < number {
                        0.36
                    } else if item == number {
                        0.85
                    } else {
                        0.15
                    }))
            }));
        let footer_control = |id: &'static str, action: Control, name: &'static str| {
            let focused_here = focused == Some(action);
            control(id, palette, cx)
                .h(px(24.))
                .rounded(px(6.))
                .px(px(8.))
                .text_size(px(12.))
                .text_color(if focused_here { text } else { muted })
                .when(focused_here, |el| el.bg(text.opacity(0.12)))
                .accessibility_label(name)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.setup_activate_control(action, window, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.))
                        .text_color(if focused_here { text } else { muted })
                        .child(name),
                )
        };
        let footer = div()
            .flex_none()
            .h(px(50.))
            .border_t_1()
            .border_color(line)
            .px(px(INSET))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(progress)
            .when(step != Step::Welcome, |el| {
                let focused_here = focused == Some(Control::Close);
                let back = setup.back_label();
                el.child(
                    control("setup-close", palette, cx)
                        .h(px(24.))
                        .rounded(px(6.))
                        .px(px(8.))
                        .text_size(px(12.))
                        .text_color(if focused_here { text } else { muted })
                        .when(focused_here, |el| el.bg(text.opacity(0.12)))
                        .accessibility_label(back)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.setup_activate_control(Control::Close, window, cx);
                        }))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(if focused_here { text } else { muted })
                                        .child(back),
                                )
                                .child(keys(&["Esc"], palette)),
                        ),
                )
            })
            .when(
                !setup.recording && setup.controls().contains(&Control::Skip),
                |el| el.child(footer_control("setup-skip", Control::Skip, "Skip")),
            )
            .when(
                !setup.recording && setup.controls().contains(&Control::Reset),
                |el| el.child(footer_control("setup-reset", Control::Reset, "Reset")),
            )
            .child(div().flex_1())
            .when(!setup.recording, |el| {
                el.when_some(focused, |el, action| {
                    let label = if action == Control::Close && step != Step::Welcome {
                        setup.back_label()
                    } else {
                        footer_label(step, action)
                    };
                    el.child(
                        control("setup-focused-action", palette, cx)
                            .h(px(24.))
                            .rounded(px(6.))
                            .px(px(0.))
                            .text_color(text)
                            .accessibility_label(label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.setup_activate_control(action, window, cx);
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_end()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(text)
                                            .child(label),
                                    )
                                    .child(keys(&["Enter"], palette)),
                            ),
                    )
                })
            });

        let card = div()
            .w(px(CARD_WIDTH))
            .h(px(CARD_HEIGHT))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(visual::CORNER_RADIUS))
            .border_1()
            .border_color(line)
            .bg(gpui::rgb(surface))
            .shadow_lg()
            .child(
                div()
                    .h(px(52.))
                    .flex_none()
                    .border_b_1()
                    .border_color(line)
                    .px(px(INSET))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(visual::logo_mark(22., text.opacity(0.55)))
                    .when(!header.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(18.))
                                .font_family(visual::MONO)
                                .text_color(text)
                                .child(header),
                        )
                    })
                    // A blinking caret is what makes a static bar read as a
                    // prompt rather than a stray glyph.
                    .child(
                        div().w(px(1.5)).h(px(15.)).bg(text).with_animation(
                            "setup-caret",
                            Animation::new(std::time::Duration::from_millis(1100))
                                .repeat()
                                .with_easing(gpui::pulsating_between(0.12, 0.6)),
                            |element, progress| element.opacity(progress),
                        ),
                    ),
            )
            .child(body)
            .child(footer);
        let screen = div()
            .id("setup")
            .track_focus(&self.setup_focus)
            .key_context(if setup.recording {
                "Recording"
            } else {
                "Setup"
            })
            .capture_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if let Some(setup) = &mut this.setup
                    && setup.recording
                {
                    cx.stop_propagation();
                    if !event.is_held {
                        setup.record(&event.keystroke);
                        cx.notify();
                    }
                }
            }))
            .font_family(visual::SANS)
            .relative()
            .size_full()
            .rounded(px(visual::CORNER_RADIUS))
            .bg(gpui::rgb(canvas))
            .flex()
            .items_center()
            .justify_center()
            .pt(px(26.))
            .child(
                div()
                    .absolute()
                    .top(px(18.))
                    .left(px(INSET))
                    .right(px(INSET))
                    .flex()
                    .justify_between()
                    .items_center()
                    .text_color(muted.opacity(0.75))
                    .child(wordmark(21.))
                    .child(
                        div()
                            .font_family(visual::MONO)
                            .text_size(px(11.))
                            .child(format!("setup {number}/{STEP_TOTAL}")),
                    ),
            )
            .child(reveal(("setup-step", number), card));
        #[cfg(feature = "upstream-candidate")]
        let screen = screen
            .role(Role::Document)
            .aria_label(format!("Setup: {} step {number}", header));
        screen
    }
}
