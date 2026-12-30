//! What fisherman says about the whole install before it starts.

use std::time::Duration;

use bootc_shared::branding;
use bootc_shared::{plan, rules, source_check};
use rune_dux::rune_desktop::Event;
use serde_json::Value;

use crate::app::Installer;
use crate::host::Source;

#[derive(Default)]
pub struct Summary {
    pub plan: Option<Value>,
    /// None while it is asked.
    pub source: Option<Source>,
    /// Counts what was asked: only the last answer is heard.
    plans: u64,
    sources: u64,
}

/// A title and the line under it.
pub type Row = (String, String);

impl Installer {
    pub fn check_install(&mut self, ev: &mut Event<'_>) {
        self.make_plan(Duration::ZERO, ev);
        self.summary.sources += 1;
        self.summary.source = None;
        if !self.shows_source() {
            return;
        }
        let asked = self.summary.sources;
        let (host, recipe, is_live) = (self.host.clone(), self.recipe(), self.is_live());
        let job = move || host.source(&recipe, is_live);
        self.background(ev, Duration::ZERO, job, move |app, source, _| {
            if app.summary.sources == asked {
                app.summary.source = Some(source);
            }
        });
    }

    /// Asks what the install does to which disk. The daemon has no plan.
    pub fn make_plan(&mut self, pause: Duration, ev: &mut Event<'_>) {
        self.summary.plans += 1;
        self.summary.plan = None;
        if self.daemon() || self.choices.disk.is_none() || !self.has_image() {
            return;
        }
        let asked = self.summary.plans;
        let (host, recipe) = (self.host.clone(), self.recipe());
        self.background(
            ev,
            pause,
            move || host.plan(&recipe),
            move |app, plan, _| {
                if app.summary.plans == asked {
                    app.summary.plan = plan;
                }
            },
        );
    }

    pub fn plan_rows(&self) -> Vec<Row> {
        let brand = branding::get();
        let text = |key: &str, values: &[(&str, &str)]| brand.text_with(key, values);
        plan::rows(self.summary.plan.as_ref(), &text)
    }

    /// The daemon installs the medium itself: there is no image to check.
    pub fn shows_source(&self) -> bool {
        !self.daemon() && self.has_image() && (!self.image().is_empty() || self.is_live())
    }

    pub fn source_rows(&self) -> Vec<Row> {
        let source = self.summary.source.as_ref();
        let (check, store) = (source.map(|s| &s.check), source.map(|s| &s.store));
        source_check::rows(check, store, self.choices.reuse)
    }

    /// Why this computer's own system can't be copied.
    pub fn reuse_problem(&self) -> String {
        let mut problems = self.choices.problems.values();
        let found = problems.find(|p| p.code.starts_with("source_reuse_"));
        let found = found.filter(|_| self.choices.reuse);
        found.map(|p| p.render()).unwrap_or_default()
    }

    pub fn region_problem(&self) -> String {
        let problems = self.choices.problems.values();
        let mut found: Vec<_> = problems
            .filter(|p| rules::is_region_field(&p.field))
            .collect();
        found.sort_by(|a, b| a.field.cmp(&b.field));
        found.first().map(|p| p.render()).unwrap_or_default()
    }

    pub fn can_install(&self) -> bool {
        let source = self.summary.source.as_ref();
        self.choices.disk.is_some()
            && self.has_image()
            && self.problem(&["hostname"]).is_empty()
            && self.problem(&["filesystem"]).is_empty()
            && (!self.needs_account() || self.account_ready())
            && !self.lacks_network()
            && !source.is_some_and(|s| source_check::blocks_install(&s.check))
            && self.reuse_problem().is_empty()
    }
}
