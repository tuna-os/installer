//! The installer, but for its look: the pages with their words, what is chosen, the checks, the
//! install and what comes after it. [`wizard::Wizard`] says what to show as a
//! [`screen::Screen`], and a frontend draws that with the widgets of its desktop. It knows no
//! toolkit. `bootc-shared` has the contracts below this.
//!
//! fishermand is the backend. [`legacy`] is for the command that it replaces.

pub mod access;
pub mod autoinstall;
pub mod check;
pub mod companion;
mod credits;
pub mod disks;
#[cfg(feature = "e2e")]
pub mod drive;
pub mod eula;
pub mod gate;
pub mod icon;
mod install;
pub mod keyboard;
pub mod legacy;
mod pages;
pub mod preview;
pub mod recipe;
pub mod region;
pub mod run;
pub mod screen;
pub mod start;
pub mod system;
#[cfg(test)]
mod tests;
pub mod text;
mod vardisk;
pub mod wizard;
pub mod words;
pub mod xsettings;

pub use bootc_shared;
