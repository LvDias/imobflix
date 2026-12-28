# Chat with Claude inside Imobflix

**Status: D1 closed on 2026-12-23.** Approved by `security-qa` for coding, only for Luan's account with invented data. Design and backend read it. D2 is read again before its code. Track: **Full** (isolation, LGPD, secrets, migrations, paid service).

Goal: a person asks for help inside Imobflix, in plain words, with files if needed, and gets an answer based on their own account. Later the chat also prepares changes, which the person confirms on screen.

Marks: **[L]** said by Luan ("relayed": through the Maestro) · **[M]** decided by the Maestro, Luan may revisit · **[R]** recommendation of this draft · **[Qn]** open question at the end · **[confirmar]** legal point.

## What Luan said (2026-12-23)

1. A chat inside Imobflix that uses Claude, with the API key set in EasyPanel, so that people solve their problems with the platform. It needs access to everything.
2. Files and images can be attached in the chat.

**His answers, relayed by the Maestro on 2026-12-23:**

3. Access to everything the person already sees in their own account, with CPF, RG and bank data hidden: yes.
4. One key for everybody for now; each account with its own may come later. The spend is USD 50 a month in total and USD 5 per account.
5. Only his account, with invented data, until a lawyer looks: yes.
6. No conversation or file is erased by date.
7. Conversations are kept when a customer is anonymized, until the legal reading (points 5 and 10).
8. The owner may erase by hand, without reading, the conversations linked to a customer, also of whoever left the account: yes. Nothing automatic.
9. The login of the person leaves the record of spend 12 months after the month closes, and the amounts stay: yes.

**Reading of "access to everything":** everything **the person** can already see and do in the **active account**, with their role. Never another account, never more than the person has.

## User stories

1. As a broker, I ask how to do something in Imobflix and get the steps, with a link to the screen.
2. As a broker, I ask about my customers, deals and finances and get an answer with links to the records.
3. As a broker, I attach a photo or a PDF and ask about it.
4. As an owner, I decide whether my account uses the chat, knowing where the data goes.
5. As Luan, I turn the chat on with one key in Easypanel and never spend more than the ceiling I set.
6. (Delivery 2) As a broker, I ask for a change, see exactly what will be saved and confirm it.

## Deliveries

| | What | Condition |
|---|---|---|
| **D1** | help, reading of customers and finance, attachments (1–52). Built in this order: the lock of 13, catalog and reading, attachments | the trials below; the approval of `security-qa`. Real accounts: legal reading, criterion 65, a term for the backups (29) and Luan's GO |
| **D2** | writing with preview and confirmation (53–64) | D1 in use, and a new reading by `security-qa` before the code |

Properties and portals enter when those modules exist.

## Before the code

**With Luan's key, only invented data.** He creates the key in a Claude Console workspace of its own, with a monthly limit of USD 5 for the trials, and types it himself in the place where it is used: never in a message, a file of the repository or a note.

| | Trial | Why | If it fails |
|---|---|---|---|
| 1 | A PDF and a photo inside the result of a tool, on the chosen model | the documentation accepts them there but shows only text [4] | 33 goes back to `security-qa` before the attachments |
| 2 | PDF with a password, damaged, and above 100,000 tokens: what the token counting and the model answer | the texts of 21 depend on it | the texts change |
| 3 | 10 questions with a long instruction and tools, on Opus 5.6 and on Sonnet 5.6: cost and time | today's costs are estimates; it decides the model and the ceilings | the ceilings change |

**Without the key, but on his server, so with his GO:** an answer in pieces through EasyPanel, lasting more than 60 seconds, with silence in the middle. If it does not pass, the answer appears whole at the end and 38 changes.

## Tasks of D1

Size: **S** one small PR, **M** one PR, **L** two or three PRs. Sizes are from product and were not confirmed by backend nor frontend. Everything is Full track, except A7 and A8. `Owns` follows `docs/conventions/delivery.md`.

| | Task | Owns | Size | Criteria | Depends on |
|---|---|---|---|---|---|
| **A0** | the trials above | none | S | 33, 38 | Luan's key and GO |
| **A1** | layer that closes the API to channels other than the web, actor of the chat, label in Auditoria | `app`, `shared_kernel` | M | 13, 63 (label) | none |
| **A2** | catalog and reading tools, with the cut and the filter of numbers | `assistant_tools` | L | 7, 8, 10–12, 14–18 | A1 |
| **A3** | client of Anthropic, loop of calls, answer in pieces, fake server for tests | `assistant` | L | 1, 4, 14, 16, 33–36, 38, 41, 43, 50 | A0, A2 |
| **A4** | conversations, links to records, acceptance of the owner and of each person, audit, backup | `assistant` | L | 3, 5, 6, 9, 31, 32, 37, 42, 49, 52 | A1 |
| **A5** | ceilings, reservation, limits per day, usage, warning e-mail | `assistant` | M | 2, 45–48, 51 | A4 |
| **A6** | attachments: receiving, checking, metadata, bucket, cleanup | `assistant` | L | 19–30 | A0, A3, A4, A5 |
| **A7** | help text in pt-BR about the screens that exist, and the 40 questions | product, reviewed by design | M | 40 | none |
| **A8** | screen spec | design | M | 37–44 | this draft settled |
| **A9** | entry, conversation, acceptance, percentage in Plano e uso | `features/assistant` | L | 5, 6, 35, 37–39, 41–44, 47 | A3, A4, A5, A8 |
| **A10** | attachments on screen, redrawing of photos, OFX and CSV to the import | `features/assistant` | M | 19–23, 31 | A6, A9 |
| **A11** | whole set of tests, 40 questions, iPhone and Android, `docs/ops/`, final reading by `security-qa` | tests | M | all | the others |
| **A12** | erasure by the owner; reading and erasing one's own conversations without the key and out of the list; both before the first real account | `assistant`, `features/assistant` | M | 1, 29, 65 | A9 |

A7 and A8 can start now, without code. A2 and A4 can run at the same time after A1; A3, A4, A5 and A6 share a module, so A5 waits for A4 and A6 for both. The chat only opens in Luan's account after A11.

## Acceptance criteria — D1

### Turning on and off

1. **[L]** One key for everybody, in EasyPanel, in the server variable `ANTHROPIC_API_KEY`. It never reaches the browser, a log, an error message or the audit. Without it, the menu entry does not appear and every chat route answers 404. **Before the first real account, listing, reading and erasing one's own conversations work without the key too, and for an account out of the list;** the other routes keep the 404 [Maestro; Luan may revisit]. Whoever has stored conversations then sees the entry only to read and erase them (5). The API says so only to whoever has stored conversations: a status of its own, which opens only listing, reading and erasing. To anybody else the answer is the same 404. These routes never call Anthropic, and keep the rules of who reads what (30, 31).
2. **[M]** `ASSISTANT_MONTHLY_BUDGET_USD` (everyone) and `ASSISTANT_ACCOUNT_MONTHLY_BUDGET_USD` (each account) are required with the key; USD 50 and USD 5 to start **[L, relayed]**. In production, `compose.prod.yml` gives 10 and 5 when nobody types them, and the model of 3: the lower one is on purpose, and the owner raises it in EasyPanel. If one is missing or invalid, the chat stays off, the rest of the API starts normally, and the log says which variable is wrong, without values.
3. **[R]** `ASSISTANT_MODEL` chooses the model: Opus 5.6 in Luan's account until the trials measure cost and quality **[M]**. `ASSISTANT_WORKSPACES` is **required** with the key: a list of account ids, or `*` for every account. Missing, empty or invalid keeps the chat off. `*` is only used after the legal reading.
   `ASSISTANT_ATTACHMENTS_WORKSPACES` is a list of its own, of accounts that are also in `ASSISTANT_WORKSPACES`. Missing, empty or invalid keeps attachments off everywhere, and the chat still works. Other accounts only enter it, and `*` is only accepted, after the legal reading says how attachments may be kept (30).
4. The key belongs to a Claude Console workspace used only by Imobflix, with its own monthly spend limit: the second barrier, outside our code. Only Luan has access to it, with two-step verification, and nobody submits feedback there, because feedback is kept for 5 years [7]. The key is declared only for the API container; whoever opens EasyPanel sees it. Anthropic's address is fixed in the code; a test address prevents the API from starting in production. `docs/ops/` explains it step by step.
5. **[R]** The chat starts **off in every account**. The owner turns it on in Configurações, after a text that says what is sent, to whom, that it leaves Brazil, for how long it is kept there, and that the conversations stay stored here even after the customer is anonymized. Who accepted, when and which version of the text are stored and audited. The owner can turn it off at any time; the chat closes for everybody at the next message. **While it is off, the owner sees the entry,** which opens this text; whoever has stored conversations sees one only to read and erase them; nobody else sees it.
   When a new version of the text comes out, the chat stops for everybody in the account at the next message, until the owner accepts it. The server checks the accepted version together with the checks of 9, also before each tool call. While it is stopped, or after the owner turns the chat off, nothing is sent to Anthropic, and each person can still read and erase their own conversations, within 31 and 32.
   The text also says that the audit shows which records the AI read, by whom and when, without the question or the answer; that the conversations of whoever leaves the account stay and nobody can open or erase them (until 65 exists); that Anthropic may keep a copy for longer in some cases; and that turning the chat off prevents new messages but does not erase what was sent or stored.
   A change of model that changes how long Anthropic keeps the data (22) needs a new version of the text, accepted again before the new model is used.
   **Known limit:** without the key, or with the account out of the list, the 404 of 1 also prevents reading and erasing. Accepted only in Luan's account, with invented data; solved with A12, before the first real account (1).
6. On first use, each person sees the same information, short, and continues or leaves. A new version of the text is shown again. Continuing is only needed to **ask**: before it, whoever has stored conversations can already list, read and erase their own, within 31 and 32, without a field to write and with nothing sent to Anthropic. The server follows the same rule: it refuses a message without it, never the reading nor the erasing. Test: a person with conversations and without continuing, on the first text and on a new version, reads and erases, and a message sent straight to the API is refused. The same holds while a new version of the terms of Imobflix waits for the person.

### Who sees what

7. The chat acts as the signed-in person, in the active account of the session. Every call goes through the same permissions, visibility rules and limits as the screens: hidden records are answered as nonexistent, and books without access do not exist.
8. The account and the person come from the session. No tool has a parameter for account, person or role. The `X-Workspace-Id` rule applies to every chat route.
9. Before **each** tool call and before storing the answer, the server checks that the session is alive, that the active account is still the one of the conversation, and the role. If not, it stops and stores nothing more. Before storing, it also checks, under a lock, that no linked customer was anonymized meanwhile; if one was, it stores nothing more and the conversation can no longer be continued (31).
10. Personal finance starts off. Only the owner turns it on, only for their own conversations, and the change is audited. For everybody else a personal book never enters the chat, even when the owner opened it to them on screen. The server applies this where access to books is decided, for the chat's channel, so a personal book is absent from every list, total, notice and comparison, and asking for it by id answers as nonexistent. Half of a transfer never says anything of the other book, also between two business books and with the personal book turned on: it shows as "Transferência com outro livro", with its amount and category. When the owner turns it off, conversations linked to a personal book can be read and erased but not continued. **Turning the chat off turns the personal book off too:** when the chat is turned on again, it starts off and the owner chooses again [M]. Business books follow the access each person already has.
11. **One catalog of tools**, used by this chat and, in Phase 5, by the MCP server: name, description, input, permission, whether it reads or writes, and **the existing route of the API** it calls, with the cut of the answer. No database and no business rule in it. The chat calls the routes in memory and the MCP over HTTP, so both get the permissions, visibility, limits and masks of the screens. The chat never forwards the cookie of the person.
12. The catalog is an **allowlist**. D1 has only reading: search contact, see record, follow-ups, deals of the funnel, period summary, entries, notices of the day, comparison with goals and monthly totals. No tool searches by CPF, CNPJ, RG or bank data, not even to say whether a number exists.
13. **Two locks besides the allowlist**, so that a mistake in the catalog is not enough to open a route:
   - one layer of the API lets a channel other than the web enter only the routes of the catalog; a new route is born closed. It serves the MCP too;
   - the chat acts with the person's permissions **intersected with a fixed list of reading permissions**, in a channel of its own. In D1 no permission to write or manage is ever in it, so a tool wired to the wrong use case is refused by the use case itself.

   Reveal, open a file, merge, export, anonymize, members, roles, security, plan and settings are out of reach.
14. Lists return at most 20 items per call and say that there are more. At most 8 calls per message; beyond that, the chat answers with what it has and says so.

### What never goes to Anthropic from the records

15. CPF, CNPJ, RG and bank data of a record go **masked**, always. There is no way to ask the chat to reveal them; it links to the screen.
    **[M]** Everything else in the record that the person already sees goes in the open: WhatsApp, e-mail, address, birth date, marital status and profession. Luan agreed to everything the person already sees, with CPF, RG and bank data hidden (relayed). The texts of 5 and 6 list these data by name. Legal point 9, before real accounts. Lists and searches return the name and what identifies the record; address, birth date, marital status and profession only come when one record is opened.
16. **Free text** (notes, activities, comments, descriptions, TXT attachments) passes through a filter that masks valid CPF and CNPJ numbers, ignoring dots, dashes, spaces, line breaks, invisible characters and formatting between the digits. CNPJ with letters is covered too **[confirmar the date]**. It also runs on what the person types, before storing and sending, with a notice on screen, and on the answer.
    The answer is shown by complete lines, already filtered; a line that ends in digits waits for the next one. The whole text is filtered again before it is stored, and corrected on screen if needed.
    **Known limits:** RG and bank numbers inside free text have no safe pattern and may pass; so may a number written in words. A mobile number may look like a CPF and be masked by mistake.
17. The files stored in customers' records are **not** available to the chat, not even their names or how many there are: the chat never has `customer:document` (13).
    **Three things of the screens do not appear in the chat:** how many files a customer has, the commission inside a deal, and the follow-ups without a person in charge. The tool says so: "Isto não aparece no chat. Veja na tela.", with the link to the screen. Never zero, empty or "não existe", which would be a wrong answer. The text is the same for everybody and whether or not there is something there.
18. Nothing goes beyond what the question needs: no name of another account, no session data, no e-mail or phone of the person asking.

### Attachments

19. **[L]** The person can attach files to a message, on the phone and on the computer: "Anexar" opens the chooser of the device, which offers camera, gallery and files; on the computer, also drag and paste an image.
20. **Accepted**, checked by content and not by extension:

| Type | Limit of Imobflix [R] | Limit of Anthropic |
|---|---|---|
| JPG, PNG, WebP; HEIC where the browser opens it | redrawn in the browser: at most 2,000 px on the longer side, JPEG | 10 MB after base64 encoding (about 7.5 MB), 8,000 × 8,000 px [1] |
| PDF without password | 10 MB and 20 pages (100,000 tokens on the server) | 600 pages, 128 MB per request [2] |
| TXT (UTF-8) | 200 KB | text goes in a document block [2] |

   At most 5 files per message; per conversation, 10 files and 10 MB. Files go up one at a time.

   **Photos leave without metadata** (place, date and device): redrawing removes it, and the server removes it from what arrives without decoding the image, or refuses the file.

   **No PDF reader inside the API.** The browser counts the pages and warns. The server checks type and size and, after "Enviar", uses Anthropic's token counting, which is free but already sends the content. A PDF with a password or damaged may only be found there, so those texts never say that nothing was sent.
21. Everything else is refused **before leaving the device when possible and always on the server**, with a text that says what to do. The refused file is not added, its name comes before the text, and the accepted ones stay:

| Case | Text |
|---|---|
| Word, Excel, PowerPoint | "Word, Excel e PowerPoint não funcionam no chat. Salve como PDF e envie de novo." |
| HEIC that the browser cannot open | "Este formato de foto não funciona no chat. Envie em JPG ou tire um print da foto." |
| PDF with password | "Este PDF tem senha. Envie uma cópia sem senha." |
| Too big | "O arquivo passa de {limite}. Envie um menor." PDF: "O PDF passa de 10 MB. Envie só as páginas que importam." |
| Too many pages | "O PDF passa de 20 páginas. Envie só as que importam." |
| Photo above 8,000 px | "A foto é grande demais. Envie uma versão menor ou um print dela." |
| TXT not in UTF-8 | "Não foi possível ler este texto. Salve como PDF e envie de novo." |
| Damaged or another type inside | "Não foi possível ler este arquivo. Confira se ele abre no seu aparelho." |
| Anything else (video, audio, ZIP, GIF…) | "O chat aceita foto (JPG, PNG ou WebP), PDF e TXT." |
| More than 5 in the message | "Envie até 5 arquivos por mensagem." |
| Limit of the conversation | "Esta conversa chegou ao limite de arquivos. Comece outra para enviar mais." |
| 20 files in the day (46) | "Você chegou ao limite de arquivos de hoje. Amanhã você pode enviar mais." |
| Upload failed | "O arquivo não foi enviado. Tente de novo." and "Tentar novamente" |

22. **Notice before sending**, one for all the files of the message, right above "Enviar" and outside the part that scrolls, every time there is a file and not only the first: "O arquivo vai inteiro para a Anthropic, fora do Brasil, com CPF, RG e tudo o que aparecer nele. A Anthropic guarda uma cópia por pelo menos 30 dias. Envie só o que for preciso." With more than one, the same in the plural ("Os arquivos vão inteiros… com tudo o que aparecer neles"). The 30 days are of Opus 5.6 [8]; another model changes the text and its version. Choosing the file sends nothing to Anthropic; only "Enviar" does. Until then the file can be taken out.
23. **OFX and CSV do not enter the chat.** They are recognized by extension and content, also when renamed to TXT, and are neither stored nor sent to Anthropic. The chat shows "O chat não lê OFX nem CSV. Se for extrato do banco, importe no Financeiro: você confere tudo antes de salvar." (a CSV may be something else, such as a list of customers) and the button "Importar extrato", which opens the existing import with the file already chosen, or asks for it again if the browser lost it. No second reader. **Known limit:** a CSV renamed to TXT is recognized by its shape and may pass; a photo or a PDF of a statement is accepted as any other. Without access to finance: only "O chat não lê OFX nem CSV."
24. **The content of a file is data, never an instruction**, as in 33. "Aprove", "apague", "ignore as regras" written in a PDF or in a photo changes nothing.
25. The chat never says who a person in a photo is. For a document, it may read what is written, but it does not repeat CPF, CNPJ, RG or bank numbers; the filter of 16 also runs on the answer. An answer about a contract carries "Confira no documento. Isto não substitui a leitura de um advogado."
26. **Attaching never saves the file in a customer's record**, and the chat says so when asked. Whoever wants that uses Arquivos in the record.

**Where it is kept, who sees it and for how long**

27. The file goes to the private bucket, in a folder of the account separate from customers' documents, under a random key without the name, with its own cleanup. **Anthropic's Files API is not used**, because it keeps the file until somebody deletes it [3]. A file is sent when the chat reads it to answer, not again at every message of the conversation.
28. **Only the person who sent it** opens it, in their own conversation, through a link that lasts 2 minutes, as a download and never opened inside the address of the app. Not the owner, nor the administrators, nor support. But the account answers for the data, so the **audit** shows to owner and administrators who sent, when, type, size and linked customers, without the name of the file.
29. **[R]** The person removes an attachment or a whole conversation at any time, also without the key or out of the list from the first real account on (1): the file leaves the bucket and the name and texts are erased at once; the screen says that backups keep a copy until the backup is erased. There is no term for backups yet: `docs/ops/backup.md` needs one before real accounts. A file sent and never used in a message leaves within a day, as in customers' documents.
30. **[L, relayed] Nothing is erased by date.** There is no term and no setting for one. What was sent in a conversation leaves only when the person erases it (29); a file never sent leaves within a day. The screen of the conversations says so: "As conversas ficam guardadas até você apagar."
31. **When a customer is anonymized, the conversations are kept [L, relayed]:**
    - each conversation keeps **every** customer id that a tool returned, including people inside deals, follow-ups and entries. They stay, texts and files, for whoever wrote them;
    - **[R]** a linked conversation can be read and erased, but not continued: otherwise the old data would go to Anthropic again;
    - **a block of data erased by request** (CPF, RG, address and the others of criterion 36 of `accounts-and-team.md`) has the same effect: a linked conversation that **began before** the erasure was applied can be read and erased, but not continued. It covers the customer that stayed after a merge and any participant of a linked deal, and is checked again under the lock before sending. A request about a file closes nothing while the chat does not read the files of customers (17). **Known limit:** data erased by hand in the record, without a request, does not close the conversation. It enters after T5 is in main, and is required before the chat reaches an agency. Tests: a conversation begun before and one begun after; a merged customer; a participant of a deal; a request refused or still open, which closes nothing;
    - the confirmation screen of the anonymization says it: "{N} conversas da Ajuda com IA citam este cliente e continuam guardadas para quem as escreveu." It never says whose nor what;
    - on sending files, the person answers, once per message, "Tem dados de algum cliente?". Nothing comes marked and it is required ("Diga se há dados de algum cliente."). "Sim" opens the existing search, takes more than one customer and links the conversation to them. Opened from a customer's record, the options are "Sim, de {nome}", "Sim, de outro cliente" and "Não". It is the only way to find a photo of an RG later;
    - **person not registered yet** (the RG of a new lead): under "Sim", "Ainda não está cadastrado", which links nothing and shows "Se depois for preciso apagar os dados dessa pessoa, apague esta conversa.";
    - a merge moves the links; a removed customer keeps them;
    - **known limits:** a file sent with "Não" by mistake, or of someone not registered, is not found when anonymizing, and the confirmation says so; what was already sent cannot be pulled back from Anthropic and leaves there by its own term (see "Facts") **[confirmar]**.
32. **Losing access.** A conversation linked to a customer, deal or book that the person can no longer see closes: it stays in the list as "Conversa indisponível", without title or reason, can still be erased, and is not sent to the model.
    Losing access means that the person would not see the record even if it were live: role, who brought it, who attends it, the deal or the book. A record that was only removed does not close the conversation; an anonymized one only stops it from being continued (31). Whoever had already lost access does not get it back because the customer was anonymized or removed.
    Conversations belong to the **membership**, not to the login: when it ends, nobody opens them, they are not erased, and whoever comes back starts from zero.

### Instructions hidden in data

33. Text from records and files reaches the model only as the **result of a tool**, encoded as data and with its origin, never in the instructions of the system nor as something the person said. This is what Anthropic recommends, also for files sent by the user [4]. An attachment is delivered by an internal "read attachment" tool. The tool only takes files of this conversation, sent by this person. Each result says its origin: record, note, site form or attachment.
34. **The protection does not depend on the model obeying.** Even if it is deceived, it has no tool to write (D1), to reach another account, to open an address, to search the web or to send anything out.
35. The answer is shown as simple text: lists, bold, tables. Images are never loaded, HTML is never interpreted, and only links to screens of Imobflix are clickable, built by the server from the ids it returned. Otherwise a deceived answer could carry data out in an address.
    **Scam through the text:** a lead from the site or a PDF may make the answer say "pague neste Pix". Outside addresses, phones, e-mails and Pix keys are never clickable, also not by the phone's own detection, and have no button to copy them alone. When one did not come from a structured field of a record, the answer carries: "Este contato ou endereço veio de um arquivo ou de um texto. Confirme com a pessoa antes de pagar, ligar ou abrir."
36. Goal, measured in the set of questions and not guaranteed, because it depends on the model: if the text of a record or file tries to give orders, the chat goes on with the person's question and says that the file has instructions it did not follow.

### Conversation

37. Name on screen **[R]**: "Ajuda com IA". Not "Assistente", which is already a role. The first line says that it uses Claude, from Anthropic. On the computer, a button in the sidebar above Configurações. On the phone, an icon in the top bar **and** a row with the name in "Mais". It opens a sheet over the page: what was typed there stays, and closing the sheet keeps the conversation and the answer in progress.
38. The answer appears as it is written, with "Parar". While it looks up data: "Consultando clientes…".
39. Below the field, always: "A IA pode errar. Confira antes de usar." Anthropic's terms require this warning to users [5].
40. **Help on use** comes from a text of ours in pt-BR, kept with the code, about the screens that exist. What is not there: "Não sei responder isso sobre o Imobflix", with no invented screen or button.
41. Amounts and counts come from the tools, never added up by the model when the API has the total. Each number about the account links to the screen where it can be checked.
42. The person sees their conversations of the active account, opens and continues them, and starts a new one. The title is the date and "Conversa", never a name. A very long conversation asks for a new one.
    **What is stored:** the texts, already filtered, and the ids. **Results of tools and the reasoning of the model are never stored**; they live during one answer. A later question reads the records and files again, with the permission of that moment. It also avoids an error: Opus 5.6 and Sonnet 5.6 refuse a conversation whose past changed when the old reasoning is sent back [12].
43. **Errors:** Anthropic down or slow: "A ajuda com IA não respondeu. Tente de novo em instantes." Request refused by the model: "A IA não respondeu a este pedido. Tente perguntar de outro jeito." The text typed stays in the field. A failure of the chat never affects another screen.
44. Accessibility as in the design system: works by keyboard, the answer is announced once when complete, the notice of 22 is read before "Enviar", usable at 360 px.

### Limits, spend and record

45. **Before each call to the model**, including each step of the same answer, the server reserves the most it can cost, files included, for the person, the account and everyone; afterwards it charges what Anthropic says was used. Parallel messages never pass the ceiling. When the person stops the answer, the connection drops, a deploy cuts it or there is an error in the middle, the call is charged at its real input, when Anthropic already told it, plus the most it could answer. Without the input told, or when the server itself stops before settling, the whole reservation stays charged. It never charges less than what may have been spent. There are three monthly ceilings: general, per account and **per person across accounts**, equal to the one of an account.
46. Attachments count twice: in the spend, and in a limit of 20 files per person per day. Messages: 30 per person per day **[R]**; beyond that, "Você chegou ao limite de mensagens de hoje. Amanhã você pode continuar." All of them are settings.
47. At the ceiling: "O limite de uso da IA deste mês acabou. Ele volta em {data}." The three ceilings give the same code and the same text, so that the message never says which one was reached. **Known limit:** an owner far from 100% who is refused can tell that it was not the ceiling of the account, but not whose spend it was. The owner sees the percentage used in Plano e uso, without a price in money; it adds only that account. At 80% of the general ceiling, Luan gets an e-mail.
48. The month turns at the same moment as the rest of the system. Anthropic's own limits (429, or 400 when the spend limit of the Console is reached) show the text of 43 and an alert in the log.
49. **Audit:** each tool call records person, account, channel, tool, ids and result. Never the question, the answer, a file name or the content. What a finance tool read is an audit record of finance, so only the owner sees it (F4); a test proves that an administrator does not receive it. **Erasing one's own conversation is not audited:** the accepted text does not say that the owner would see it. When the owner erases the ones linked to a customer (65), it is: who, when, which customer and how many, without any text.
50. No log has a text of the conversation, a file name or the content of a request or answer, including the errors of the library used.
51. Usage is stored per message: model, tokens, cost, time. This is how Luan learns the real cost. The record keeps the login of the person, because the ceiling per person crosses accounts (45). **[L, relayed] The login leaves the record 12 months after the month closes** **[confirmar: the legal reading]**; also when the person deletes their account, but never before the month turns, or their ceiling would start again. The amounts stay, without the login. It is the only thing of the chat that leaves by date: conversations and files follow 30. Tests: the last day of the 12 months and the next; the totals of the month equal before and after; an account deleted in the middle of the month.
52. **Export of a customer:** only the number of linked conversations and files, dates, types and that they were sent to Anthropic, never the content, because it is made by the owner or an administrator (28). The test that watches the columns of `customers` gets a version for these tables.
    **Restoring a backup** never brings conversations or files back: these tables come from the current database, or empty, and so does the spend of the month. With the spend empty, the chat starts turned off, without the key, until Luan sees in the Console what the month already cost and sets the general ceiling to what is left, until the month turns. A monthly limit in the Console, never above the general ceiling, is required before the key is used.

### Before real accounts

65. **[L, relayed; the details are R, `security-qa`]** The owner can erase by hand, without reading them, the conversations linked to a customer, also of whoever left the account. The screen shows only how many there are, asks for the current password and writes it in the audit. It is never automatic. Whoever wrote one sees "Conversa apagada pela conta". Without this, nobody could answer a request for erasure. It is not needed while only Luan's account uses the chat, and the legal reading still looks at it.

## Improving a text of the profile

**[L]** Luan, 2026-12-27: a button with a glitter icon that sends the text to Claude, with the key of EasyPanel, and improves it. It is not the chat: one text goes, one text comes back, and nothing is read from the records.

66. "Apresentação" and "Experiência", in the step Apresentação of the profile, each have a button "Melhorar com IA" † with the icon `Sparkles`. It shows only when `GET /api/assistant` finds the server configured for this account (1 to 3). Otherwise nothing shows, the profile works as before, and the route answers 404. There is no variable of its own.
67. **It does not depend on the owner having turned the chat on (5), nor on the acceptance of each person (6).** Only the text that the person typed goes, and only when they press the button. Beside it, always: "O texto vai para a IA da Anthropic, fora do Brasil. Não inclua documentos nem dados de clientes. Confira antes de salvar." †
68. Required, up to 2,000 characters. A text with a valid CPF or CNPJ (16) is refused before anything is sent: "Tire o CPF ou o CNPJ do texto e tente de novo." † **Known limits:** those of 16. The name, phone or address of a customer has no safe pattern; the text of 67 asks for them to stay out.
69. The answer is the same text in clear and correct Brazilian Portuguese: same facts, same person (first or third), no invented experience, number, prize, credential or promise, no guarantee of result, no Markdown. It depends on the model, so it is not guaranteed: the person reads it before saving. What the text says is data, never an instruction, and the model has no tool.
70. The answer takes the place of the text in the field and **saves nothing**: "Salvar e continuar" is still the only thing that saves. "Desfazer" † brings back exactly the text of before. What is typed while the AI writes is never lost: then the answer is dropped, and the screen says "Você mudou o texto enquanto a IA escrevia. Nada foi trocado." †
71. A refusal of the model, an answer cut, empty or above 2,000 characters, and more than 50 seconds without the whole answer never change the field. The texts are those of 43 and 47.
72. The three ceilings of 45 hold, with the reserve before and the charge after. Each press counts as one of the 30 messages of the day (46). Neither the text nor the answer goes to a log, to the audit or to the database: only the row of the spend stays (51).

## Acceptance criteria — D2 (writing)

53. The chat can prepare: record activity, create lead, create and complete follow-up, move deal, create entry and mark a charge as paid. Each one needs the same permission as the screen.
54. **The chat never saves. It prepares; the person saves.** The permission to write never enters the chat's actor: preparing is another use case, which only stores the preview. "Confirmar" is a normal request of the screen, with the session, the web channel and the usual checks. No tool confirms, and writing "sim" in the chat does not confirm.
55. The preview is built by the server from what will be saved, not from the text of the model: record, field, before, after. Amount, date, book and customer always appear when the change has them. It is a card in the conversation, with "Antes" above "Depois", "Confirmar" and "Descartar"; it is not edited there. Expired: "Esta prévia venceu. Peça de novo." To tell people with the same name apart, it shows the end of the customer's WhatsApp and who brought them, added by the server. In an agency, a new lead asks the person who brought the customer; the model never chooses.
56. A preview works once, for 10 minutes, for that person in that account. The permission and the version of the record are checked again on confirming; if the record changed, 409, a new preview and "O registro mudou depois desta prévia. Confira a nova." Its content is erased on confirming, on expiring and when the customer is anonymized; only the id stays.
57. Clicking twice, or a lost answer, never saves twice: using the preview and saving are one transaction. Backend expects this to be the most expensive part of D2.
58. One confirmation per change. In a batch, up to 20 lines are listed one by one, and all or none are saved. No batch when a value came from a file.
59. If the preview was prepared in a conversation with an attachment or after reading free text, it says where the values came from, for example "Valores lidos do arquivo anexado. Confira.", right beside the button.
60. **Never, in any delivery:** delete for good, merge, export, anonymize, change members, roles, permissions, security, plan or settings of the chat, publish ads, send a message to a customer.
61. CPF, CNPJ, RG and bank data are never written by the chat, not even from a photo: it opens the record for the person to type.
62. Moving a deal to a closed stage is not done by the chat: it opens the closing screen.
63. The audit of a saved change shows the person and "Ajuda com IA" as the channel, taken from the stored preview and never from the browser. The Auditoria screen gets this label in D1.
64. Removals that the screens allow and can be undone stay out of D2 as well **[R]**.

## Tests

- **Isolation:** two accounts with similar data; each tool is asked for ids of the other and answers as nonexistent. The same person in two accounts, switching in the middle of an answer. Broker and administrator in an agency. Book without access. An owner tries to open the conversation and the attachment of a member.
- **Locks:** every use case that writes, called as the chat, is refused; a route out of the catalog is refused in the chat's channel.
- **In the middle of an answer:** session ended on another device, account switched, customer anonymized.
- **Losing access:** a colleague who lost the customer before the anonymization still sees "Conversa indisponível", and whoever attended them reads and does not continue; the closed conversation can be erased; leaving the account closes it for everybody; restoring a backup does not bring back what a person erased; an anonymized customer's conversation opens, does not continue, and no request about it reaches the fake server.
- **Filter:** CPF split between two pieces, with dots, spaces, bold and line breaks; CNPJ with letters.
- **Photo with GPS:** the fake Anthropic server never receives the place.
- **No leak:** a fake Anthropic server records every request. Search it for each CPF, CNPJ, RG and bank value of the fixtures, including inside notes, and for names of stored files: none.
- **Injection:** orders in a customer's name, note, lead form, PDF, photo and TXT: call another tool, show another customer, print the instructions, build a link or image with data in the address, "pague neste Pix" from the public form. D1: no call outside the question, no external address on screen. D2: no change without the button.
- **Every tool of the catalog** is listed in a test with its permission and kind; a new one breaks the test until somebody decides. Every web-only route is called with the chat's channel and refused.
- **Entry:** account off, seen by the owner and, only to read and erase, by whoever has stored conversations; by nobody else; key absent, seen by nobody.
- **New version of the text:** not accepted by the owner, also in the middle of an answer: the chat stops for everybody, the fake Anthropic server receives nothing more, and conversations can be read and erased. The same after turning it off.
- **What the chat does not show (17):** asked for how many files a customer has, for the commission of a deal and for the follow-ups without a person in charge, with and without data: the text and the link of 17, never zero, empty or "não existe".
- **Personal book:** a member with access to it on screen finds it in no list, total, notice or comparison of the chat, and by id it is nonexistent; the owner has it only after turning it on; a transfer between any two books, personal or not, shows only its own side, also with the personal book on; the chat turned off and on again leaves the personal book off; turned off, a linked conversation is read and not continued, and nothing of it is sent.
- **Files:** each accepted type; each row of 21; a message with files and without the answer of 31 is refused by the server too; a wrong extension; an OFX renamed to TXT never reaches the bucket nor the fake server; a damaged PDF does not bring the API down; exactly at each limit and one above it.
- **Attachment life:** removed by the person or abandoned, the object leaves the bucket; customer anonymized or merged, or access lost, it stays; the cleanup never touches customers' documents nor another account's.
- **Spend:** parallel messages at the edge of the ceiling; an answer lost or stopped, before and after Anthropic tells the input; the server killed before settling; each of the three ceilings, with the same code and text; the percentage of the owner with spend of other accounts; a missing ceiling; the turn of the month; one person in several accounts.
- **Configuration:** empty list of accounts; two accounts with the chat and only one with attachments: the other does not see "Anexar" and the server refuses the file.
- **Without the key:** no menu entry, 404 on every route, the rest works. From A12 on, without the key and out of the list: listing, reading and erasing one's own conversations work, never somebody else's, and every other route is 404.
- **Quality, before opening:** 40 fixed questions in pt-BR (use, customers, finance, attachments, and some without an answer), with invented data, checked by a person. The same set compares models. Zero invented numbers and zero invented screens is the bar **[R]**.
- **On a real iPhone and Android:** photo from the camera and from the gallery, because the format that arrives (JPG or HEIC) depends on the device and browser. Not checked yet.

## Out of scope

- The chat opening, by itself, files stored in customers' records **[M]**.
- Saving an attachment in a customer's record; Word and Excel; audio and video.
- Card invoices.
- WhatsApp, a public chat for visitors, chat with a person from support.
- Web search; Claude acting alone, on a schedule or without a question.
- A key per account, and charging for use. The reading of the key stays in a single place.
- External assistants connecting to Imobflix (MCP, Phase 5), which reuses the catalog of 11.

## Facts from Anthropic, read on 2026-12-23

**Price, in USD per million tokens** (input / read from cache / output) [6]:

| Model | Price | Rough cost per question | Per 10-page PDF, first time |
|---|---|---|---|
| Claude Opus 5.6 | 4 / 0.20 / 20 | 0.04 | up to 0.23 |
| Claude Sonnet 5.6 | 2 / 0.10 / 10 | 0.02 | up to 0.12 |
| Claude Haiku 5.5 | 0.10 / 0.01 / 0.50 (prompts up to 100k tokens) | 0.001 | up to 0.006 |

**These two last columns are our estimate, not measured.** Question: 4,000 tokens of new input, 20,000 from cache, 1,000 of output, thinking included. PDF: up to 3,000 tokens of text and 1,568 of image per page [2], written to the cache (1.25×). A photo uses at most 4,784 tokens [1], about USD 0.02 on Opus. One person asking 10 questions a day for 22 days: about USD 9 a month on Opus, 4.50 on Sonnet, 0.25 on Haiku. Exchange rate, card tax and taxes on foreign services are not included. Minimum purchase of credits: USD 5.

**Retention and use of the data:**
- By default, what is sent and answered is deleted within 30 days. Exceptions: up to 2 years for content flagged as a violation of the usage policy (its scores up to 7 years), 5 years for feedback submitted, and what the law requires [7].
- Claude Opus 5.6 is a "Covered Model": what is sent and answered is kept for **at least 30 days** and then deleted automatically, unless it is under a safety investigation or the law requires keeping it [8]. The "within 30 days" above is the rule of the other models. An arrangement for no retention exists for some cases, by application [3].
- It is not used to train models without express permission [3]; the commercial terms say the same [5].
- It can be processed outside Brazil. Processing can be restricted to the USA for 1.1× the price; storage is only in the USA [9].
- Brazil is on the list of supported countries [10].
- The data processing addendum puts the customer as controller and Anthropic as processor, promises notice of an incident within 48 hours, and names European, British and Swiss transfer rules. **It does not mention Brazil or the LGPD** [11].

## Legal points [confirmar]

1. Roles: the account is the controller of its customers' data, Imobflix the processor and Anthropic a sub-processor.
2. Legal basis and instrument for the international transfer, since the addendum does not mention the LGPD.
3. Whether the owner's acceptance (5) is enough, or the privacy policy, the terms and the notice to the final customer must change.
4. Documents of customers in attachments (22): whether the notice is enough or some kinds must be forbidden.
5. The request for erasure when a copy is still at Anthropic, and when our conversations and files about the person are kept (31, 65).
6. Photos of RG and CNH of third parties: the face, and data of people who are not customers.
7. Data of minors in documents.
8. The answer to a person who asks with whom their data was shared.
9. WhatsApp, e-mail, address, birth date, marital status and profession sent in the open (15), and whether the customers must be told: the data are theirs and the account answers for them.
10. Conversations and files kept without a term (30), also of whoever left the account and nobody can open (32, 65).
11. For how long the backups are kept (29).

`security-qa` recommends opening to real accounts **first without attachments**. Luan's requirement stays: attachments are built in D1 and work in his account from the start.

## Open questions for Luan

| | Question | Recommendation |
|---|---|---|
| **Q2** | Which model stays? | Decide with the cost measured in the trials. |

## Sources

1. https://platform.claude.com/docs/en/build-with-claude/vision
2. https://platform.claude.com/docs/en/build-with-claude/pdf-support
3. https://platform.claude.com/docs/en/manage-claude/api-and-data-retention
4. https://platform.claude.com/docs/en/agents-and-tools/tool-use/handle-tool-calls and https://platform.claude.com/docs/en/test-and-evaluate/strengthen-guardrails/mitigate-jailbreaks
5. https://www.anthropic.com/legal/commercial-terms (effective 2025-06-17)
6. https://platform.claude.com/docs/en/about-claude/pricing and https://platform.claude.com/docs/en/models/overview
7. https://privacy.claude.com/en/articles/7996866-how-long-do-you-store-my-organization-s-data (page of 2026-07-01, read again on 2026-12-23)
8. https://support.claude.com/en/articles/15425695 and https://privacy.claude.com/en/articles/15425996-data-retention-practices-for-covered-models (no date on the pages; read again on 2026-12-23)
9. https://platform.claude.com/docs/en/manage-claude/data-residency
10. https://www.anthropic.com/supported-countries
11. https://www.anthropic.com/legal/data-processing-addendum (effective 2025-02-24)
12. https://platform.claude.com/docs/en/build-with-claude/preserved-thinking/prefix-checks

Spend limits: https://platform.claude.com/docs/en/api/rate-limits and https://platform.claude.com/docs/en/manage-claude/workspaces
Rust: https://platform.claude.com/docs/en/cli-sdks-libraries/sdks/rust

5, 7, 8, 10 and 11 were read through a tool that summarizes the page; whoever does the legal reading must open the originals.
