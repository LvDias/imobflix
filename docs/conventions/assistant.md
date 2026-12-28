# Chat with Claude: what keeps it reading only

The chat acts as the signed-in person, in the channel `assistant`. Three locks, each enough by itself where it applies, so that one mistake does not open a write:

1. **Route** (`app/src/channel_routes.rs`): an `Actor` whose channel is not `web` enters only the method and route listed in `OPEN`. A new route is born closed, public ones included. The list holds only `GET` and `POST /contacts/searches`; a test refuses anything else. `http::closed_api` is the only way to build the API, always with this lock. The web goes through `auth::protect` around it; the chat calls it directly.
2. **Permission** (`shared_kernel::Actor::new`): in this channel an actor keeps only `customer:read`, `customer:read_all` and `finance:access`, and only when the person has them. No code can build one with more.
3. **Change** (`AuditEntry::into_event`): every change writes its audit record in the same transaction, and the only action this channel can record is `consulted`, so the change is refused with its record. **Every use case of finance that writes begins `handle` with `actor.require_change()?`**, before any reading, permission or repeated `action_id`: there `finance:access` both reads and writes, so lock 2 does not refuse, and the audit alone would refuse only at the end. `BookAccess::open` does not have it, because the readings use it. **Elsewhere, a write that produces no audit record calls it too**, before anything else: today the profile, which records a person event.

**Routes of the person have one lock, not three.** Password, two-factor, sessions, contact changes, active account, marketing consent, opening an account and accepting an invitation take `SignedInUser` and no `Actor`, so locks 2 and 3 never see them. The call the chat makes inside the server therefore carries only its `Actor`: no `SignedInUser` and no cookie. Without them these routes answer 401. `auth::protect` refuses (403) a request that arrives with an actor of another channel, so a cookie can never turn the chat into the web. `ONLY_THE_ROUTE_LOCK` in the test names each one; a new one fails the test until it is listed.

`AuthContext::assistant_actor(&signed_in, workspace_id)` is the only way to get this actor. It reads session, active account and role again on every call: 401 when the session ended, 409 `workspace_changed` when the active account is another one.

## Tools

`crates/assistant_tools` is the one catalog of what the assistant can do, for the chat and later the MCP: name, description, input, permission, the route it calls and the cut of the answer. It has no database and no business rule. `assistant_tools::call(api, actor, tool, input)` asks for an `Actor` of the channel `assistant` and sends nothing else of the person.

- `OPEN` is written by hand and a test compares it with the catalog, so a mistake in the catalog alone opens nothing. Every open route is called there with the whole database compared before and after.
- A cut names the fields that go out, one by one also inside `change`; a new field of the API stays in. Only groups of amounts (`statement`, `totals`) and `installment` go whole. `app/src/tests/assistant_fields.txt` has the exact list, compared with a full record made from the OpenAPI: change it only on purpose. Lists have 20 items and say whether there are more. `read_deal` gives the last 5 leads and how many there are: anybody with the number of a customer can send the form of the site, and would otherwise make each question more expensive.
- Every text of an answer goes through `hide_numbers`, which hides valid CPF and CNPJ numbers however they are written. A search refuses one, whether or not somebody has it. Known limits. These pass: RG, bank numbers, numbers in words, digits of other alphabets, a CPF with a colon in the middle or an extra digit glued to it, a CNPJ with letters glued to a word. About 1% of other sequences of 11 digits (a phone without parentheses, a date followed by a phone) are also a valid CPF: they are hidden in free text and refused in a search. The field `whatsapp` always goes whole.
- Number of files, commission of a deal and follow-ups without a person in charge do not appear: the answer always says "Isto não aparece no chat. Veja na tela.", with the link, whether or not there is something there. The list of follow-ups gives no total, which would count them; `has_more` still comes from that total, so a page may be short, or empty, and have more after it. Accepted, because the person sees them on screen. The next action of a deal stays out, because the API does not say whether it has somebody in charge.
- A personal book does not exist in the chat until the owner of the account turns it on, and then only in the conversations of the owner. `BookAccess::open` and `BookAccess::list` leave it out for this channel, also for who has access to it on screen, so it is in no list, total, notice or comparison, and its id answers as nonexistent. In the chat, half of a transfer never tells about the other book, personal or of the company, also when the person opens both: it is "Transferência com outro livro", with amount and category (`BookAccess::transfer_sides`). Otherwise the text would stay in a conversation linked only to the book that was read, after the access to the other one ends. So is an expense paid with personal money. Known limit: what the person wrote in the book of the company (description, category, account) goes out even if it speaks of private life. **A route of finance that reaches a book by another way must not be opened.** The choice is in `personal_book_choices`, where the last row of that membership counts; a new owner starts with it off, and an owner who stops being one and comes back finds the last choice again. Turning the chat off ends the choice: on again, it starts off. Known limit: turning the personal book on and the chat off in the same instant may leave the choice on. Finance asks through the port `PersonalBooksInChat`, and without an answer it is off. Its audit record has the finance prefix, so an administrator does not learn that a personal book exists.
- A link opens the screen where the number can be checked, with the book and the period that were asked.

## Asking

`AskUseCase` is the only loop of question, tools and answer. It has three ports, `Model`, `ChatTools` and `ChatSession`, implemented in `app`. `POST /assistant/messages` is the only route that calls it. `http::closed_api` gives the tools an API that is already closed and does not have this route, so the chat never asks itself.

- `sender` reads session, role, server, choice of the owner and acceptance again before the question, each tool and each send. Nothing is kept between them. Before the answer is stored, session, active account and role are read once more: when one of them ended, nothing is stored.
- `read_at` is taken before the tool is called. The links and the audit go in before the result reaches the model, and `ensure_open` reads the conversation again before each send: a customer anonymized in between stops it. A conversation that is not open takes no question.
- Only records that the person sees are linked, and only from calls that worked. A customer named inside a deal that this person cannot open is covered by the deal.
- A result goes as data, with its origin, never as something the person said. At most 8 calls for each question; then the model is told to answer with what it has.
- An answer keeps the id of its question (`answer_to`), because two asked at the same time may be stored before either answer. Nothing stops the second one. Only a question that has a stored answer goes back to the model. A refused one that stayed in the history would make it refuse every question after it, and Anthropic asks for it to be removed. One that was cut, stopped or failed stays on the screen and is not sent either.
- Question and answer pass through `hide_numbers` before being sent or stored. Results and reasoning live only during one answer.
- A book lost between the reading and the check ends the answer, and the result does not reach the model.

`Anthropic` is the only client of the model, over `reqwest` and against a server of the test: no test calls the real one.

- It sends each request once: each one may be charged.
- The key lives in a header marked as sensitive. The kind of an error goes to the log, never its message, which may repeat what was sent. The spend limit of the Console comes as a 400 like any wrong request, and only its message tells them apart: the log says `spend limit reached at Anthropic`, and the person gets the ordinary `no_answer`.
- Instructions and tools never change during an answer, because the model refuses its own reasoning when they do. The date goes as a message.
- A reply of more than 1 MB, also an error, is dropped there and counts as a failure.
- A tool runs only when the stop reason is `tool_use`. A reply without its last event is a failure, not an answer.
- `MODEL` has no fallback: another model would answer under terms that the accepted text does not describe.
- `app/src/assistant_chat.rs` joins the loop to the real session and tools. `assistant_config::chat` builds the client from the key, which goes nowhere else; the tests put an invented model in its place.

### What it costs

Every send reserves its highest cost in `assistant.model_calls` before it goes out, and settles after. Nothing is sent without a reserve.

- `Model::most` counts one token for each byte of the request, plus the output of the earlier steps, whose reasoning costs more than its bytes, plus 4,000 tokens of answer. Known limit: near a ceiling a long conversation may be refused when a short one would still fit, because a byte counts much more than it costs. A block that is not text has no such count, so it is refused: images and PDF need their own formula (A6). The prices are beside `MODEL`; change them together. The test of the request forbids what would make it dearer (`ttl`, `speed`, `inference_geo`).
- `reserve` adds and stores in one short transaction, under one lock for everybody, never held during the request to Anthropic. Without the lock in 2 seconds it refuses.
- Ceilings of the calendar month in São Paulo: everybody (`ASSISTANT_MONTHLY_BUDGET_USD`), the account (`ASSISTANT_ACCOUNT_MONTHLY_BUDGET_USD`) and the person, who has the same as an account, added across all of theirs. The three answer with the same `monthly_limit_reached`: a difference would tell somebody else's spend. Only the log says which.
- `GET /assistant` gives the owner `used_percent`: what this account spent and reserved in the month over its ceiling, rounded down, at most 100. It never adds another account, not even of the same person, and everybody else gets null. No answer has an amount in money.
- `assistant::warn_of_spend` checks every 5 minutes, only with the chat configured: at 80% of the ceiling of everybody it writes an error to the log and sends one e-mail to `ASSISTANT_ALERT_EMAIL`, if there is one, with no account and no amount. `spend_warnings` keeps the month already warned of, so a restart does not repeat it; a failed e-mail goes again. Raising the ceiling in the same month does not warn again.
- 30 questions a day for each person, in all their accounts (`daily_limit_reached`). A question refused by a ceiling does not count; one that Anthropic refused does, and so does one whose reserve was given back because the chat or the conversation closed before the send. The number is a constant.
- 60,000 stored characters close a conversation to new questions (`conversation_too_long`, 409, because waiting does not help). Two questions at the same time may pass it by a little.
- What is charged: the real cost when the reply ends; the real input plus the longest answer when it stops halfway and Anthropic had told the input; zero for a 4xx, except 408, and for what never left: a reserve that was not sent, or no connection to Anthropic; the whole reserve otherwise, also when the server dies before settling. Known limit: 5xx and 529 stay charged, so an outage at Anthropic spends the ceilings. **To confirm in the Console with the first real refusal:** that every 4xx is free, which the documentation does not say.
- `settle` counts once, in the day and month of the reserve. Failing to settle leaves the reserve charged and never loses the answer. A cost above the reserve is an error in the log: the count above is wrong.
- The row has the login of the person, to add their spend across accounts, and no text. Erasing a conversation keeps it. `assistant::clean_up` takes the login out 12 months after the month closed (`LOGIN_KEPT_MONTHS`), at startup and every 6 hours, also while the server has no chat; the amounts stay. **Whoever builds the deletion of an account must take the login out too, but only after the month turns,** or the ceiling of that person would start again.

### The answer by lines

`POST /assistant/messages` takes `question` and, to go on with a conversation, `conversation_id`. `answer_lines` turns it into `application/x-ndjson`: one JSON object in each line, with `type`. What fails before the question is stored is an ordinary error of the API, with its status. After that the status is always 200, and the last line is `done` or `error`. A response that ends without either was cut.

| `type` | Fields | What the screen does |
|---|---|---|
| `started` | `conversation_id`, `question` (a message, already filtered) | shows the question as it was stored |
| `consulting` | `subject`: `contacts`, `deals`, `follow_ups`, `finance`, `charges`, `budgets` | "Consultando …", and erases the lines shown so far: they were a step |
| `lines` | `text`, one or more whole lines with their breaks | adds to the end |
| `done` | `answer` (a message), `is_stored` | replaces every line by `answer.text`, with links and warnings |
| `error` | `code`, `message` | keeps the lines and shows the error; after `answer_refused` it erases them |

- `action_id` is optional and made by the page for each question. It becomes the id of the question, and is repeated only until `started` or an error arrives: after `started` the question is stored, and asking again is another question, with another id. A repetition never calls the model and spends nothing, also with the limit of the day reached:
  - answered: `started` and `done` with what is stored, or `answer_cut` when the first one was interrupted;
  - without an answer yet: 409 `answer_in_progress`. Nobody can tell an answer still being written from one that stopped without storing anything, so it is not asked again. The message says so: look in "Conversas" in a few minutes and, without an answer there, ask again, which counts as another question. The page reads the conversations and offers no "Tentar novamente";
  - with another text or another conversation: 409 `conflict`, and nothing is given back;
  - of somebody else, of an answer, or of a question erased today or yesterday: 404. The limit of the day counts each id once and adds every account of the person, so an erased one cannot be asked again in any of them.
- `answer_to` of a message is the id of its question, null in a question. Messages come in the order they were stored, so after two questions at the same time the screen puts each answer under its own.
- A message is the one of `GET /assistant/conversations/{id}`: `links`, `has_outside_contact` and `is_interrupted` are stored, so it looks the same on returning.
- A line that ends in a digit waits until the next one begins with something else, and each batch passes through `hide_numbers`. The whole text is filtered again for `done`, which is the correction.
- `error.code`: `answer_refused`, `answer_cut`, `no_answer`, or the code of an ordinary error. A ceiling can also be reached halfway, between two steps. After `conflict` or `not_found`, read `GET /assistant` and the conversation again: the chat was turned off, the text changed or the conversation closed.
- "Parar" is closing the response. The question goes on in a task of its own, stops the model and stores only the lines that had been shown, with `is_interrupted`. A lost connection looks the same. Without any line, nothing is stored. A server that is asked to stop does the same to every answer and ends each one with `answer_cut`: a deploy never waits for the model, and never leaves the whole reserve charged.
- The text of an answer may have only these marks: paragraphs, `**bold**`, lists of one level with `- ` or `1. `, and tables with `|`. The model is told so and may still disobey: a line that begins with `#` is drawn as bold, and anything else as plain text.
- `answer_refused` can come after lines were shown. They are what Anthropic stopped, so the screen erases them and shows only the message; the question stays.
- Links come from the `link` of what the tools answered, never from the text of the model, and only to our own screens. A row of a list has one only when the answer writes its whole name, as whole words. At most 10.
- `has_outside_contact` marks a phone, an e-mail, an address of the internet or a random Pix key that is not in `email` or `whatsapp` of a record read for this answer. Known limits: a landline without the area code passes; a sequence of 10 digits that is not a phone, or a contact repeated from an earlier answer, is marked by mistake.
- The link of `list_entries` has the same filters. Without a year the tool reads every period and the screen opens on the current month: known limit.

## Improving a text

`POST /assistant/text-improvements` (`improve_text.rs`, criteria 66 to 72 of `assistant-chat.md`) sends one text of the profile and answers the improved one. It is not a conversation:

- It asks only for the server to be configured for the account (`AssistantConfig::require`), never for the choice of the owner nor for the acceptance: nothing is read from the records. **Whoever makes it read a record must ask for both.**
- `Anthropic::for_texts` is the same client with `text_instructions.txt`, low effort and no tools. The text goes inside a JSON, as data.
- One call, with the reserve, the settling and the limits of the chat (`ask/spend.rs`). Each one has an `answer_id` of its own, so it counts as a question of the day. No `action_id`: a lost answer asked again is charged again.
- It ends at 50 seconds, because Caddy waits 60 for the headers of an answer, and also when the server is asked to stop. It runs in a task of its own, so a page that closes still settles the real cost.
- Only a whole text of 1 to 2,000 characters comes back. A refusal is 409 `answer_refused`; anything else is 502.
- A valid CPF or CNPJ is refused with 422, with the known limits of `hide_numbers`: some phones without parentheses are refused too.

On the screen, `ImproveText` of `features/assistant` enters the profile through `app/(app)/configuracoes/perfil/profile-with-ai.tsx`. It reads the same `GET /assistant` as the entry of the chat, with no request of its own.

## Turning it on

- The server decides first: without `ANTHROPIC_API_KEY`, with a wrong variable or with the account out of `ASSISTANT_WORKSPACES`, every route of `crates/assistant` answers 404, "Melhorar com IA" of the profile included. A new use case starts with `AssistantConfig::require`.
- Then the owner, with the current text: `account_choices` only grows and the last row counts. A higher `TEXT_VERSION` stops the chat for everybody (`new_text`) until the owner turns it on again. Then each person, in `person_acceptances`.
- The text speaks of one model and how long Anthropic keeps the data. Another model in `ASSISTANT_MODEL` keeps the chat off: change `MODEL_OF_THE_TEXT`, the text, `TEXT_VERSION` and `assistantTextVersion` of `frontend/features/assistant/text-version.ts` together, and the default of `deploy/compose.prod.yml`. A test fails when only one of the two versions changes; it cannot see a text that changed without a new version.
- The words are in `frontend/features/assistant/components/acceptance-text.tsx`, with a snapshot. The screens send `assistantTextVersion`, never the `text_version` of the answer: when they differ, the page asks to reload and accepts nothing. A 404 of `GET /assistant` means that nothing about the chat appears.
- Turning it off stores the version of the last choice, never one that nobody accepted. Known limit: two requests to turn it on at the same time leave two equal rows and two audit records.
- On a development machine, an `ANTHROPIC_API_KEY` already exported in the terminal wins over `.env` and enters the container.

## Tests

`app/src/tests/assistant_locks.rs` sends each documented write as the chat, without lock 1, and compares the whole database before and after. A new write of finance needs a case there, or the test fails: it goes first as the chat (403) and then as the owner (2xx), which proves that the body was valid. A write that can be saved without a difference is also sent with exactly what is stored. A write that names a personal book goes twice, with it off and with it on, and both are 403: with it off, a 404 would mean that something was read before the refusal. Another test sends every write of finance with ids that do not exist and expects 403, so one that forgets `require_change` fails.

## Conversations

- A conversation belongs to the membership, not to the login. Somebody else's answers 404, also to the owner. While the chat is off, or before the person accepts a new text, each person still lists, reads and erases their own: only asking needs the acceptance.
- `conversation_records` keeps the ids of customers, deals and books. Link them **before** the result of a tool goes to Anthropic, and only the ids of calls that worked and that the person sees at that moment.
- Each call of a tool leaves an audit record (`Consultation`): person, account, channel, tool, result and the ids asked for or answered, never the question, the answer nor what was read. `link` stores it in the same transaction, also when the call failed: then the ids asked for go only to the audit, with no record to link, or when the conversation was erased meanwhile. The ones of finance have `FINANCE_ENTITY_PREFIX`, so an administrator does not see them.
- The status is computed at each read, never stored, so a merge, a removal or an anonymization writes nothing here. The most closed record decides: `unavailable` (the person no longer sees it: erase only) wins over `read_only` (anonymized, or a personal book turned off: read and erase, never continue). `read_only_reason` says which, and anonymized wins.
- Each link keeps `read_at`, when the call that read the record **began**. Only an anonymization after it closes the conversation, with 5 minutes of slack, because `anonymized_at` is when the request came and not the commit. A deal that already showed "Pessoa removida" closes nothing. Linking again keeps the oldest time.
- A deal answers for everybody who is or was in it: its timeline still names who left, and the person may not see that customer, so there is no id to link.
- A merged customer answers as the one that stayed. A removed record counts as live. An unknown id is hidden, like the one of another account.
- `ConversationRepository::add` is the only way to store a message in an existing conversation. It locks the people that stayed after a merge, in order of id, reads every link again, and only then locks the conversation. Order: people, then conversation, never deals. Anonymized or erased meanwhile: nothing is stored.
- Erasing deletes the rows, and it is not audited: the audit shows the owner what the chat read, not what a person did with their own conversations.
