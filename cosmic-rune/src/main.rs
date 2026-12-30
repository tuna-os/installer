//! The COSMIC frontend of bootc-installer, made with rune-libcosmic.
//!
//! `bootc-installer-cosmic [--page NAME]`. It looks and does like `frontends/cosmic`, and leaves
//! what every frontend has in common to `bootc-shared` and `bootc-wizard`.

mod app;
mod copy;
mod i18n;
mod install;
mod page;
mod pages;
mod preview;
#[cfg(test)]
mod tests;

use bootc_shared::branding;
use rune_libcosmic::rune_desktop::Application;
use rune_libcosmic::{FAMILIES, HEADER_HEIGHT};

use app::{APP_ID, Installer};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let page = args.iter().position(|a| a == "--page").map(|at| {
        let name = args.get(at + 1).cloned().unwrap_or_default();
        if preview::find(&name).is_none() {
            let names: Vec<_> = preview::names().collect();
            eprintln!("--page needs one of: {}", names.join(" "));
            std::process::exit(2);
        }
        name
    });
    i18n::init();
    rune_libcosmic::init();
    let title = i18n::tr_with(copy::WINDOW_TITLE, &[("product", branding::name())]);
    Application::new(APP_ID, title)
        .size(1000.0, 700.0)
        .min_size(880.0, 560.0)
        .families(FAMILIES.0, FAMILIES.1)
        .titlebar(HEADER_HEIGHT)
        .run(move |handle| {
            let mut app = Installer::new();
            match page {
                Some(name) => {
                    preview::fill(&mut app, &name);
                    let page = app.page;
                    handle.update(move |_: &mut Installer, ev| preview::focus(page, ev));
                }
                None => {
                    let demo = std::env::var("BOOTC_DEMO").unwrap_or_default();
                    app.demo = !["", "0"].contains(&demo.as_str());
                    app.handle = Some(handle);
                    app.start();
                }
            }
            app
        });
}
