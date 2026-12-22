pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use shared_kernel::UseCaseError;

fn index_of(position: Option<u32>) -> Result<Option<usize>, UseCaseError> {
    match position {
        Some(0) => Err(UseCaseError::validation(
            "position",
            "A posição começa em 1.",
        )),
        position => Ok(position.map(|position| position as usize - 1)),
    }
}
