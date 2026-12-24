mod answer;
mod call;
mod customers;
mod finance;
mod hidden_numbers;
mod record_ids;
mod tool;

pub use call::call;
pub use hidden_numbers::hide_numbers;
pub use record_ids::RecordIds;
pub use tool::{Tool, ToolRequest};

pub fn catalog() -> Vec<Tool> {
    [customers::tools(), finance::tools()].concat()
}
