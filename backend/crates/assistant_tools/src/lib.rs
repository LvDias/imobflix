mod answer;
mod call;
mod customers;
mod hidden_numbers;
mod tool;

pub use call::call;
pub use hidden_numbers::hide_numbers;
pub use tool::{Tool, ToolRequest};

pub fn catalog() -> Vec<Tool> {
    customers::tools()
}
