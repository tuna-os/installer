//! The contract code of the Rust frontends: what they send to fisherman and
//! read from it, and the rules of the wizard, with no toolkit in it.
//!
//! It is to the Rust frontends what `shared/python` is to the Python ones.
//! COSMIC is the first user. A frontend owns its pages, its wording and its
//! event loop; it does not copy a module from here.

pub mod branding;
pub mod eula;
pub mod fishermand;
pub mod hardware;
pub mod i18n;
pub mod image_catalog;
pub mod model;
pub mod names;
pub mod offline;
pub mod plan;
pub mod preflight;
pub mod probe;
pub mod progress;
pub mod readiness;
pub mod redact;
pub mod rules;
pub mod source_check;
pub mod tour;
pub mod validate;
