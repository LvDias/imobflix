# Multi-tenancy

Each broker account is a `Workspace` with members and roles (`owner`, `admin`, `broker`, `finance`, `assistant`).

- Every query filters by the `Actor`'s `workspace_id`. Repositories take `workspace_id` as their first argument.
- The account of a request is the active one of the session, resolved only by `auth::protect`. No other code picks a workspace from the user alone (`auth-base.md`, "Active account").
- Every module has tests proving one workspace cannot read or change another's data.
- Finance access is a separate permission: someone who handles listings sees neither finance nor customer documents.
- **Single exception:** the departure of a broker (ADR 0003). `customers/infra/database/departure_package` is the only code that writes in an account other than the active one. The origin and the person come from the membership that ended, and the destination is the individual account that person owns, never one sent in a request. It runs only in the routine, never in a request, and nothing of the destination goes back to the origin. A property that left with that broker goes the same way (ADR 0004, `PostgresPropertyArrivalRepository`), from `properties.departure_packages`. The term of the original writes only in the agency. **One write goes back:** anonymizing in the individual account a customer who arrived ends their open requests in `departure_requests`, a row of the agency, and empties its words (`erasure::erase_contact`). It follows `arrivals` and `departure_packages`, never an id of a request, and the agency cannot read it. The preview of anonymizing in the individual account gives the person who left, and nobody else, the ids of their own departure and of the customer in the agency, which the page of the departure already gives them. The server writes nothing in the agency: the page sends the request by the route of the departure.
- **The area of our team reads people and not accounts** (`auth-base.md`, "Area of our team"): only who asked for the check of their CRECI, only what is compared, and never an account, a customer nor a property.
- Inside an agency, a broker sees only their own customers and deals: `customers-ownership.md`.
