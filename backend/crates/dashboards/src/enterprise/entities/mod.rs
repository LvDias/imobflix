pub mod card;
mod dashboard;
mod formula;

pub use card::{Card, CardData, MIN_SIZE, StoredCard};
pub use dashboard::{Dashboard, MAX_DASHBOARDS, Owner, readable};

/// A name or a title, which fits one line.
fn one_line(text: &str) -> String {
    let text = shared_kernel::pasted_line(text).replace(char::is_control, " ");
    text.trim().to_string()
}
