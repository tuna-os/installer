//! Brings what fisherman says to the progress page.

use adw::Handle;
pub use bootc_wizard::run::half_way;
use bootc_wizard::run::{self, Batch};

use crate::app::Installer;
use crate::pages::progress;

pub fn start(
    argv: &[String],
    recipe: Vec<u8>,
    run: u64,
    handle: Handle<Installer>,
) -> std::io::Result<u32> {
    run::start(argv, recipe, move |batch| tell(batch, run, &handle))
}

pub fn start_demo(run: u64, handle: Handle<Installer>) {
    run::start_demo(move |batch| tell(batch, run, &handle));
}

fn tell(batch: Batch, run: u64, handle: &Handle<Installer>) {
    handle.update(move |app, ev| {
        if !progress::is_run(app, run) {
            return;
        }
        for line in &batch.lines {
            progress::line(app, line);
        }
        progress::tick(app, batch.elapsed);
        if let Some(code) = batch.over {
            progress::over(app, code, ev);
        }
        app.refresh();
    });
}
