//! From the medium into the installed system.

use bootc_shared::fishermand;
use rune_pantheon::rune::El;
use rune_pantheon::{Build, Button, ButtonStyle, Event, Label};

use super::{button_bar, problem};
use crate::app::Installer;
use crate::i18n::tr;
use crate::system::{self, FISHERMAN};

fn words(app: &Installer) -> String {
    let facts = &app.system.facts;
    let mode = if app.daemon { &*facts.handoff_mode } else { "" };
    let words = match mode {
        "migrate" => tr(
            "The system is installed. The live session becomes the installed system: nothing \
             restarts, and what is open stays open.",
        ),
        "soft_reboot" => tr(
            "The system is installed. Continuing restarts userspace into it; the live session's \
             files do not carry over.",
        ),
        _ => tr(
            "The system is installed. Continuing restarts the computer into it; remove the \
             install media when asked.",
        ),
    };
    // One word is an id for the log, and not a sentence for a person.
    match facts.handoff_reason.trim() {
        why if app.daemon && why.contains(' ') => format!("{words} {why}"),
        _ => words,
    }
}

fn go_on(app: &mut Installer, ev: &mut Event<'_>) {
    if !app.daemon || app.is_demo() {
        return app.advance(ev);
    }
    app.failure = None;
    let job = || {
        let mut conn = system::daemon(FISHERMAN)?;
        fishermand::handoff(&mut conn, None).map_err(|e| e.to_string())
    };
    app.background(ev, job, |app, result, ev| match result {
        Ok(_) => app.advance(ev),
        Err(error) => {
            eprintln!("no handoff: {error}");
            app.failure = Some(tr("The handoff failed."));
        }
    });
}

pub fn view(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let later =
        Button::new("not-now", tr("Not now")).on_press(|app: &mut Installer, ev| app.advance(ev));
    let now = Button::new("continue", tr("Continue"))
        .style(ButtonStyle::Suggested)
        .on_press(go_on);
    let content = content
        .child(Label::new(words(app)).build(b))
        .child(button_bar().child(later.build(b)).child(now.build(b)));
    match &app.failure {
        Some(words) => content.child(problem(words, b)),
        None => content,
    }
}
