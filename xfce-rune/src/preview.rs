//! `--page NAME`: a page with what someone would have put in, for its picture.

use bootc_shared::rules::Outcome;
use bootc_wizard::run;
use rune_xfce::Event;

use crate::app::Installer;
use crate::pages::end::{Ended, RecoveryKey};
use crate::pages::progress::Run;
use crate::pages::{Page, region};

/// The names of the pictures: the pages, and two states that share a page with another.
pub enum Preview {
    Page(Page),
    RecoveryKey,
    Cancelled,
}

impl Preview {
    pub fn find(name: &str) -> Option<Self> {
        match name {
            "recovery-key" => Some(Self::RecoveryKey),
            "cancelled" => Some(Self::Cancelled),
            name => Page::find(name).map(Self::Page),
        }
    }
}

impl Installer {
    pub fn preview(&mut self, preview: &Preview, ev: &mut Event<'_>) {
        // The way there, but for the install.
        for page in Page::all().take_while(|page| *page < Page::Progress) {
            page.enter(self, ev);
        }
        let account = &mut self.account;
        account.username = "jo".into();
        account.fullname = "Jo Fisher".into();
        account.password = "correct horse".into();
        account.again = "correct horse".into();
        for page in [Page::Language, Page::Keyboard, Page::Timezone] {
            let list = &self.system.regions.lists[page as usize - Page::Language as usize];
            if let Some((value, _)) = list.last().cloned() {
                region::pick(page, value, self, ev);
            }
        }
        let outcome = |outcome| {
            Some(Ended {
                outcome,
                tail: String::new(),
                problem: String::new(),
            })
        };
        let page = match preview {
            Preview::Page(page) => *page,
            Preview::RecoveryKey => Page::RecoveryKey,
            Preview::Cancelled => Page::Done,
        };
        self.page = page;
        if page < Page::Progress {
            return page.enter(self, ev);
        }
        self.run = Run::new(self.system.product());
        for line in run::half_way() {
            self.run.hear(line);
        }
        self.fill = self.run.progress.fraction;
        // The GTK pictures of these two come after the one of an install that is done.
        if !matches!(preview, Preview::Page(_)) {
            self.fill = 1.0;
        }
        match preview {
            Preview::RecoveryKey => {
                self.key = RecoveryKey::example();
            }
            Preview::Cancelled => {
                self.ended = outcome(Outcome::Cancelled);
            }
            Preview::Page(Page::Done) => {
                self.fill = 1.0;
                self.ended = outcome(Outcome::Succeeded);
            }
            Preview::Page(_) => {}
        }
    }
}
