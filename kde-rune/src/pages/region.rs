use rune_plasma::rune::{Align, El, col};
use rune_plasma::{
    FormCard, InlineMessage, MessageKind, PickerList, label, search_field, switch_row, units,
};

use super::{B, card_width};
use crate::i18n::tr;
use crate::installer::{Installer, Region};

pub fn build(app: &Installer, b: &mut B<'_>) -> El {
    let region = app.step.region().unwrap_or(Region::Language);
    let (intro, search, empty) = match region {
        Region::Language => (
            tr("Choose the language of the installed system."),
            tr("Search languages"),
            tr("No language matches the search."),
        ),
        Region::Keyboard => (
            tr(
                "Choose the keyboard layout of the installed system. This session keeps its own layout.",
            ),
            tr("Search keyboards"),
            tr("No keyboard layout matches the search."),
        ),
        Region::Timezone => (
            tr("Choose the time zone of the installed system."),
            tr("Search time zones"),
            tr("No time zone matches the search."),
        ),
    };
    let picker = app.picker(region);
    let words = picker.search.clone();
    let field = search_field("search", &search, words)
        .on_change(move |app: &mut Installer, words, ev| {
            app.picker_mut(region).search(words);
            app.show_current(region, ev);
        })
        .build(b);
    let list = PickerList::new(region.key(), search, picker.shown(), picker.current.clone())
        .empty(empty)
        .on_choose(move |app: &mut Installer, id, _| app.pick(region, id))
        .build(b);
    let both = col().w_full().grow(1.0).min_h(0.0);
    let both = both.gap(units::SMALL_SPACING).children([field, list]);
    let mut page = col()
        .w_full()
        .h_full()
        .max_w(card_width(b))
        .gap(units::LARGE_SPACING)
        .child(label(b, intro).w_full().align(Align::Center))
        .child(both);
    if region == Region::Timezone && app.system.daemon {
        let row = switch_row(
            b,
            "location",
            (
                &tr("Location services"),
                &tr(
                    "Let apps of the installed system find the location of this computer. Off unless you turn it on.",
                ),
            ),
            app.location == Some(true),
            |app: &mut Installer, on, _| app.location = Some(on),
        );
        page = page.child(FormCard::new(card_width(b)).row(row).build(b));
    }
    if let Some(problem) = app.region_problem() {
        page = page.child(InlineMessage::new(MessageKind::Error, problem).build(b));
    }
    col().w_full().h_full().items_center().child(page)
}
