use shared_kernel::{Actor, UseCaseError};

use super::require_owner;
use crate::enterprise::value_objects::{BookKind, StartingCategory, starting_categories};

pub struct ListStartingCategoriesRequest {
    pub kind: BookKind,
}

pub struct ListStartingCategoriesResponse {
    pub data: Vec<StartingCategory>,
}

pub struct ListStartingCategoriesUseCase;

impl ListStartingCategoriesUseCase {
    pub fn handle(
        &self,
        actor: &Actor,
        request: ListStartingCategoriesRequest,
    ) -> Result<ListStartingCategoriesResponse, UseCaseError> {
        require_owner(actor)?;
        Ok(ListStartingCategoriesResponse {
            data: starting_categories(request.kind),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::book_access::ACCESS_PERMISSION;
    use crate::test_support::{actor, owner};

    #[test]
    fn only_the_owner_reads_the_starting_categories_of_a_kind() {
        let request = || ListStartingCategoriesRequest {
            kind: BookKind::Personal,
        };
        let listed = ListStartingCategoriesUseCase.handle(&owner(Uuid::now_v7()), request());
        assert_eq!(
            listed.unwrap().data,
            starting_categories(BookKind::Personal)
        );
        let broker = actor(Uuid::now_v7(), &[ACCESS_PERMISSION]);
        let refused = ListStartingCategoriesUseCase.handle(&broker, request());
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }
}
