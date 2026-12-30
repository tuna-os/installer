//! The keyboard layout that the recipe names.

use serde_json::{Value, json};

/// An XKB layout, with a variant or without one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub layout: String,
    pub variant: String,
}

impl Layout {
    /// The name in GNOME's settings: `de` or `de+neo`.
    pub fn id(&self) -> String {
        match self.variant.as_str() {
            "" => self.layout.clone(),
            variant => format!("{}+{variant}", self.layout),
        }
    }

    pub fn of_id(id: &str) -> Self {
        let (layout, variant) = id.split_once('+').unwrap_or((id, ""));
        Self {
            layout: layout.into(),
            variant: variant.into(),
        }
    }

    /// The recipe's `keyboard`.
    pub fn to_json(&self) -> Value {
        let mut keyboard = json!({ "layout": self.layout });
        if !self.variant.is_empty() {
            keyboard["variant"] = json!(self.variant);
        }
        keyboard
    }
}
