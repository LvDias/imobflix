pub mod change;
pub mod request_recovery;
pub mod reset;
pub mod send_recovery_link;

use crate::application::ports::HashPurpose;

const RECOVERY_TOKEN: HashPurpose<'static> = HashPurpose::Token("password_recovery");
