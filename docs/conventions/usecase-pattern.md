# Use case pattern

One file per use case, in this order: `Request`, `Response { data }`, `UseCase` with `new` and `handle(&actor, request)`, then tests using fakes.

```rust
pub struct GetPropertyRequest {
    pub id: Uuid,
}

pub struct GetPropertyResponse {
    pub data: Property,
}

pub struct GetPropertyUseCase {
    property_repository: Arc<dyn PropertyRepository>,
}

impl GetPropertyUseCase {
    pub fn new(property_repository: Arc<dyn PropertyRepository>) -> Self {
        Self { property_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPropertyRequest,
    ) -> Result<GetPropertyResponse, UseCaseError> {
        actor.require("property:read")?;

        let property = self
            .property_repository
            .find_by_id(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("property"))?;

        Ok(GetPropertyResponse { data: property })
    }
}
```

- `register`, `update` and `remove` return the entity in `data`. `list` returns `data` and `meta` (`page`, `per_page`, `total`).
- The permission check comes first. The caller comes in the `Actor`, never in the `Request`.
- The use case hands the repository the change, the audit record and the events together; all are written in one transaction.
