pub mod choose;
pub mod send_due;

use uuid::Uuid;

fn context(session_id: Uuid) -> String {
    format!("push_devices.subscription:{session_id}")
}
