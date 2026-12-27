pub mod change_address;
pub mod change_look;
pub mod check_address;
pub mod get;
pub mod get_form;
pub mod list_templates;
pub mod set_portrait;
pub mod set_state;
pub mod undo_look;
pub mod update;
pub mod update_form;

/// One field of the site and the form together: neither may leave a site that is on without the other.
const NO_CONTACT: &str = "Deixe pelo menos um jeito de falar com você: o WhatsApp ou o formulário.";
