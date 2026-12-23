# Chat with Claude: what keeps it reading only

The chat acts as the signed-in person, in the channel `assistant`. Three locks, each enough by itself where it applies, so that one mistake does not open a write:

1. **Route** (`app/src/channel_routes.rs`): an `Actor` whose channel is not `web` enters only the method and route listed in `OPEN`. A new route is born closed, public ones included. The list holds only `GET` and `POST /contacts/searches`; a test refuses anything else.
2. **Permission** (`shared_kernel::Actor::new`): in this channel an actor keeps only `customer:read`, `customer:read_all` and `finance:access`, and only when the person has them. No code can build one with more.
3. **Change** (`AuditEntry::into_event`): every change writes its audit record in the same transaction, and this channel cannot produce one, so the change is refused with it. It is what protects finance, where `finance:access` both reads and writes. **A write that produces no audit record calls `actor.require_change()` itself**, before anything else: today the preview of a bank statement, and `EntryBatch::events`, which skips an entry saved without a difference.

`AuthContext::assistant_actor(&signed_in, workspace_id)` is the only way to get this actor. It reads session, active account and role again on every call: 401 when the session ended, 409 `workspace_changed` when the active account is another one.

`app/src/tests/assistant_locks.rs` sends each documented write as the chat, without lock 1, and compares the whole database before and after. A new write of finance needs a case there, or the test fails: it goes first as the chat (403) and then as the owner (2xx), which proves that the body was valid. A write that can be saved without a difference is also sent with exactly what is stored.
