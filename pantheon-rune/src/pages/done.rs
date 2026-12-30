//! How the install ended.

use bootc_shared::progress::failure_lines;
use bootc_shared::rules::Outcome;
use bootc_shared::{branding, source_check};
use rune_pantheon::rune::{El, col, row};
use rune_pantheon::{
    Build, Button, ButtonStyle, Expander, Label, LinkButton, LogView, Placeholder,
};

use super::{Page, button_bar, problem, welcome};
use crate::app::Installer;
use crate::dialogs::{self, Asking};
use crate::i18n::{tr, tr_with};
use crate::install;

/// `message` as a sentence.
fn sentence(message: &str) -> String {
    let message = message.trim();
    let mut letters = message.chars();
    let Some(first) = letters.next() else {
        return String::new();
    };
    let ends = message.ends_with(['.', '!', '?', '…']);
    let dot = if ends { "" } else { "." };
    format!("{}{}{dot}", first.to_uppercase(), letters.as_str())
}

fn succeeded(app: &Installer) -> Vec<String> {
    let mut lines = vec![branding::text("done_subtitle")];
    let receipt = app.install.said.receipt.as_ref();
    // The daemon doesn't tell of one.
    if receipt.is_some() || !app.daemon {
        let receipt = source_check::receipt_lines(receipt);
        lines.extend(
            receipt
                .iter()
                .map(|(key, value)| branding::get().text_with(key, &[("value", value)])),
        );
    }
    lines
}

fn failed(app: &Installer, path: &str) -> Vec<String> {
    let error = app.install.said.error.as_ref();
    let mut lines: Vec<String> = failure_lines(error)
        .into_iter()
        .map(branding::text)
        .collect();
    let why = error.map_or_else(String::new, |e| sentence(&e.message));
    lines.push(match why.is_empty() {
        true => app.install.tail.last().cloned().unwrap_or_default(),
        false => why,
    });
    lines.push(tr_with("Full log: {path}", &[("path", path)]));
    lines
}

pub fn view(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let outcome = app.install.outcome.unwrap_or(Outcome::Failed);
    let path = install::log_path().to_string_lossy().into_owned();
    let (icon, title, lines) = match outcome {
        Outcome::Succeeded => ("process-completed", "done_title", succeeded(app)),
        Outcome::Cancelled => {
            let words = tr_with(
                "You stopped the installation. The target disk holds an incomplete system: \
                 start the installer again to use it.\n\nFull log: {path}",
                &[("path", &path)],
            );
            ("dialog-warning", "done_cancelled_title", vec![words])
        }
        Outcome::Failed => ("dialog-error", "done_failed_title", failed(app, &path)),
    };
    let well = outcome == Outcome::Succeeded;
    let mut page = col();
    if let Some(logo) = welcome::logo(b).filter(|_| well) {
        page = page.child(logo);
    }
    let what = Placeholder::new(branding::text(title)).icon(icon).build(b);
    let lines: Vec<String> = lines.into_iter().filter(|l| !l.is_empty()).collect();
    page = page
        .child(row().w_full().justify_center().child(what))
        .child(Label::new(lines.join("\n\n")).build(b));
    if outcome == Outcome::Failed && !app.install.tail.is_empty() {
        let log = LogView::new("details-log", tr("Details"), app.install.tail.join("\n"));
        let log = col().w_full().h(140.0).child(log.build(b).flex_basis(0.0));
        page = page.child(Expander::new("details", tr("Details"), log).build(b));
    }
    let store = &branding::get().store_url;
    if well && !store.is_empty() {
        let link = LinkButton::new("store", branding::text("store_label"), store);
        page = page.child(row().w_full().justify_center().child(link.build(b)));
    }
    if let Some(words) = &app.failure {
        page = page.child(problem(words, b));
    }
    page.child(
        col()
            .w_full()
            .grow(1.0)
            .justify_end()
            .child(actions(well, b)),
    )
}

fn actions(well: bool, b: &Build<'_, Installer>) -> El {
    let button = |key: &'static str, label| Button::new(key, label);
    let mut actions =
        vec![button("close", tr("Close")).on_press(|app: &mut Installer, ev| app.close(ev))];
    if well {
        actions.push(
            button("not-now", tr("Not now")).on_press(|app: &mut Installer, ev| app.close(ev)),
        );
    } else {
        let again = |app: &mut Installer, ev: &mut rune_pantheon::Event<'_>| {
            app.go(Page::Confirm, ev);
        };
        actions.push(button("try-again", tr("Try again")).on_press(again));
        actions.push(
            button("view-log", tr("View install log"))
                .on_press(|app: &mut Installer, _| dialogs::show_log(app)),
        );
    }
    actions.push(
        button("power-off", tr("Power off"))
            .on_press(|app: &mut Installer, _| app.asking = Some(Asking::PowerOff)),
    );
    if well {
        let label = match branding::text("done_restart") {
            label if label.is_empty() => tr("Restart now"),
            label => label,
        };
        actions.push(
            button("restart-now", label)
                .style(ButtonStyle::Suggested)
                .on_press(|app: &mut Installer, ev| app.restart(ev)),
        );
    }
    let actions = actions.into_iter().map(|action| action.build(b));
    button_bar().children(actions.collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_is_a_sentence() {
        assert_eq!(sentence(" no space left "), "No space left.");
        assert_eq!(sentence("Why?"), "Why?");
        assert_eq!(sentence(""), "");
    }
}
