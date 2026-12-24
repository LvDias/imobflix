# Multi-tenancy

Each broker account is a `Workspace` with members and roles (`owner`, `admin`, `broker`, `finance`, `assistant`).

- Every query filters by the `Actor`'s `workspace_id`. Repositories take `workspace_id` as their first argument.
- The account of a request is the active one of the session, resolved only by `auth::protect`. No other code picks a workspace from the user alone (`auth-base.md`, "Active account").
- Every module has tests proving one workspace cannot read or change another's data.
- Finance access is a separate permission: someone who handles listings sees neither finance nor customer documents.
- **Single exception:** the departure of a broker (ADR 0003). `customers/infra/database/departure_package` is the only code that writes in an account other than the active one. The origin and the person come from the membership that ended, and the destination is the individual account that person owns, never one sent in a request. It runs only in the routine, never in a request, and nothing of the destination goes back to the origin.
- Inside an agency, a broker sees only their own customers and deals: `customers-ownership.md`.
