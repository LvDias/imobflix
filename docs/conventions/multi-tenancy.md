# Multi-tenancy

Each broker account is a `Workspace` with members and roles (`owner`, `admin`, `broker`, `finance`, `assistant`).

- Every query filters by the `Actor`'s `workspace_id`. Repositories take `workspace_id` as their first argument.
- Every module has tests proving one workspace cannot read or change another's data.
- Finance access is a separate permission: someone who handles listings sees neither finance nor customer documents.
