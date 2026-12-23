# Chat with Claude: what keeps it reading only

The chat acts as the signed-in person, in the channel `assistant`. Three locks, each enough by itself where it applies, so that one mistake does not open a write:

1. **Route** (`app/src/channel_routes.rs`): an `Actor` whose channel is not `web` enters only the method and route listed in `OPEN`. A new route is born closed, public ones included. The list holds only `GET` and `POST /contacts/searches`; a test refuses anything else. `http::closed_api` is the only way to build the API, always with this lock. The web goes through `auth::protect` around it; the chat calls it directly.
2. **Permission** (`shared_kernel::Actor::new`): in this channel an actor keeps only `customer:read`, `customer:read_all` and `finance:access`, and only when the person has them. No code can build one with more.
3. **Change** (`AuditEntry::into_event`): every change writes its audit record in the same transaction, and this channel cannot produce one, so the change is refused with it. It is what protects finance, where `finance:access` both reads and writes. **A write that produces no audit record calls `actor.require_change()` itself**, before anything else: today the preview of a bank statement, the profile (it records a person event, not an audit record), and `EntryBatch::events`, which skips an entry saved without a difference. Repeating an `action_id` already used is the one exception to the 403: it returns the stored answer and writes nothing.

**Routes of the person have one lock, not three.** Password, two-factor, sessions, contact changes, active account, marketing consent, opening an account and accepting an invitation take `SignedInUser` and no `Actor`, so locks 2 and 3 never see them. The call the chat makes inside the server therefore carries only its `Actor`: no `SignedInUser` and no cookie. Without them these routes answer 401. `auth::protect` refuses (403) a request that arrives with an actor of another channel, so a cookie can never turn the chat into the web. `ONLY_THE_ROUTE_LOCK` in the test names each one; a new one fails the test until it is listed.

`AuthContext::assistant_actor(&signed_in, workspace_id)` is the only way to get this actor. It reads session, active account and role again on every call: 401 when the session ended, 409 `workspace_changed` when the active account is another one.

## Tools

`crates/assistant_tools` is the one catalog of what the assistant can do, for the chat and later the MCP: name, description, input, permission, the route it calls and the cut of the answer. It has no database and no business rule. `assistant_tools::call(api, actor, tool, input)` asks for an `Actor` of the channel `assistant` and sends nothing else of the person.

- `OPEN` is written by hand and a test compares it with the catalog, so a mistake in the catalog alone opens nothing. Every open route is called there with the whole database compared before and after.
- A cut names the fields that go out, one by one also inside `change`; a new field of the API stays in. `app/src/tests/assistant_fields.txt` has the exact list, compared with a full record made from the OpenAPI: change it only on purpose. Lists have 20 items and say whether there are more.
- Every text of an answer goes through `hide_numbers`, which hides valid CPF and CNPJ numbers however they are written. A search refuses one, whether or not somebody has it. Known limits. These pass: RG, bank numbers, numbers in words, digits of other alphabets, a CPF with a colon in the middle or an extra digit glued to it, a CNPJ with letters glued to a word. About 1% of other sequences of 11 digits (a phone without parentheses, a date followed by a phone) are also a valid CPF: they are hidden in free text and refused in a search. The field `whatsapp` always goes whole.
- Number of files, commission of a deal and follow-ups without a person in charge do not appear: the answer always says "Isto não aparece no chat. Veja na tela.", with the link, whether or not there is something there. The list of follow-ups gives no total, which would count them; `has_more` still comes from that total, so a page may be short, or empty, and have more after it. Accepted, because the person sees them on screen. The next action of a deal stays out, because the API does not say whether it has somebody in charge.
- No route of finance is open before personal books are closed in `BookAccess`.

## Tests

`app/src/tests/assistant_locks.rs` sends each documented write as the chat, without lock 1, and compares the whole database before and after. A new write of finance needs a case there, or the test fails: it goes first as the chat (403) and then as the owner (2xx), which proves that the body was valid. A write that can be saved without a difference is also sent with exactly what is stored.
