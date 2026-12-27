//! The form of the site that we host for a broker. The one that a broker puts in another site is in `lead_form`.

pub mod get;
pub mod receive;
pub mod save;
pub mod send_emails;
pub mod show;

/// In the history of the customer and in the audit.
const FORM_NAME: &str = "Site do corretor";
