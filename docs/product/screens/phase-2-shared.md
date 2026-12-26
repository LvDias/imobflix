# Phase 2 shared patterns

Applies to every Phase 2 screen, on top of `access-shared.md` (voice, form behavior, shared copy) and `design-system.md`. The other Phase 2 files describe only what differs. Source: `../phase-2.md`; "C41" means its criterion 41.

## Vocabulary (pt-BR)

| Concept | Say | Never |
|---|---|---|
| `Contact` | "cliente" | "contato", "party" |
| `Deal` | "negócio"; its card on the board, "cartão" | "deal" |
| `Lead` | "interesse" ("Dados do interesse") | "lead" in screens; "leads" stays only in Plano e uso |
| `Stage` | "etapa" | "coluna", except in keyboard help |
| `FollowUp` | "follow-up"; the earliest open one, "próxima ação" | "ação" alone: it is also a source |
| `Label` | "etiqueta" | "tag" |
| Person in charge | "responsável" | "dono" |
| `fee` | "honorários" | "comissão" (that belongs to Financeiro) |

Party roles: `buyer` "Comprador", `co_buyer` "Outro comprador", `seller` "Vendedor". Profiles: "Comprador", "Vendedor", "Investidor". Sources: as in C17, empty is "Não informada".

## Formats

| Data | Display |
|---|---|
| Money | "R$ 350.000,00", `tabular-nums`, from cents. On the board card without cents when they are zero: "R$ 350.000" |
| Percentage | up to 4 decimals, no trailing zeros: "2,6%" |
| Date | "22/12/2026", in `<time>`; near dates in lists: "Hoje", "Amanhã", "Ontem" |
| Date and time | "22/12/2026 14:05", `America/Sao_Paulo` |
| Brazilian phone | "(62) 99999-0000" with no country code; others: "+351 912 345 678" |
| Empty value | "Não informado", `text-muted-foreground`, never a dash alone. A whole section of the customer without data: `phase-2-contacts.md`. In "Preços", "Características" and "Localização" of a property: `properties.md`. In "Imóvel e valores" of a deal: `phase-2-deal.md` |

Names wrap; they are never cut in a page heading. In cards and tables they are cut after 2 lines, and the full text stays available to screen readers.

## Navigation by permission

Items the person cannot open are not rendered: Clientes and Negócios need `customer:read`. Without it (Financeiro role), the phone bar shows the items that are left, with the same widths. Opening the address directly shows the shared 403 page. The rows added to Configurações are in `phase-2-settings.md`.

## Editing pattern

- **Read first, edit by section.** Each section of a record shows its data and an "Editar" button (accessible name "Editar {seção}"). It opens a `FormSheet`.
- **`FormSheet`** (exists in `features/workspace`): from the bottom at 360 px, up to `100dvh`, content scrolls, title and buttons stay visible; from the right, 480 px, from `md`. Buttons "Salvar" and "Cancelar". Esc, outside tap and "Cancelar" with something typed ask: "Descartar o que você digitou?", "Continuar editando" / "Descartar". If it is discarded while sending and the request fails, a toast gives the reason and "O envio de “{título}” falhou depois que você fechou." If the page was left instead, "… falhou depois que você saiu da página.", and the form keeps the failure too: on the way back it is there, with the focus, which goes to the field when the API refused one. If the form went away with the person still on the page, only "… falhou." When the answer is lost and repeating the request blindly would be wrong, the notice and the form say the same "Não deu para confirmar…". A success with the page left behind only says so: the page on screen keeps its address and its sheets, and the sheet that was left closes when the person comes back, without opening the new record. If the person comes back by a link that asks for a new record, the sheet starts over, empty. A step of "Perfil" that was saved this way is there again, as saved. A form that another one replaced in the same sheet closes nothing. The same goes for the comment and the description of a deal, which are not in a sheet. A new follow-up and "Registrar contato" say something else when it is not known whether it was saved (`phase-2-agenda.md`).
- **Coming back to a page that the app left behind with a sheet open:** what was typed is there, and the focus goes to the title of the sheet, or to the failure that arrived meanwhile, so that a key pressed erases nothing. In "Mover", whose first field is a choice, it goes to the choice. The question to discard is still there if it was open. No field shows an error because of the return, and a number that was revealed is masked again. A sheet of a hidden page never holds the focus or Esc of the page on screen.
- **404 on "Remover"** (customer, deal, property, development): never "removido.". A notice that stays until it is closed, "Não encontramos este {cliente}. Ele pode já ter sido removido ou ter saído da sua lista." †, and then the list. The API does not say which of the two, and neither does the screen. Nothing of the record is kept, as after a removal. Whoever already left the page gets the notice and stays where they are. **No answer** (none, or an error of the server): the record is read again. Not found, the same notice; still there, or not read, "Não deu para confirmar se o {cliente} foi removido. Confira o {cliente} antes de repetir." † For a deal, a property and a development this notice stays until it is closed, or until another try is answered; the buttons of a deal that save at once say their doubt in the same way, and any change saved in that deal takes it away. The page of a customer keeps the sentence itself.
- **Removing an item of a list, without an answer** (none, or an error of the server): a file, a follow-up, a record of the timeline, a label, a stage, an owner of a property, a conversation of Ajuda com IA. The list is read at that moment, whole. Of a file and of a follow-up, the customer or the deal is read too: who does not see them any more gets an empty list, and that is a doubt. Without the item, it was removed, and the screen says so as usual. Still there, or not read in 10 seconds: "Não deu para confirmar se o arquivo “{nome do arquivo}” foi removido. Confira a lista de arquivos antes de repetir." † (without connection, "Verifique sua conexão e confira…"). Each notice says which one, by what tells it apart in its list: the name of the file, stage or label, the text of the follow-up, the day of the record, the day and time of the conversation, the name of the owner. It stays until it is closed, or until another try is answered; one with a name or a text that somebody wrote also leaves when the access changes, or when the customer or the deal is refused. Limit: the list does not say who took the item out; a follow-up that somebody completed at that very moment counts as removed.
- **404 on an action** (removed, or no longer seen by this person): the text of that screen, or "Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista." †; never the one about the connection.
- When someone else removed the row that has the focus, the focus goes to the next row, or to the title of the section.
- Every save sends the version. **409:** form alert with the shared text; "Recarregar" fetches the current data and discards what was typed, and the button's description says so: "O que você digitou será perdido.".
- **409 on a long text:** "Anotações" of the customer and "Descrição" of the deal come back over what was read again, with "O que você digitou continua aqui.", and the focus goes to the field. In "Perfil e origem", with something else changed too: "As anotações que você digitou continuam aqui. As outras mudanças serão perdidas." †. When the other place changed that same text, the field says "Este texto mudou em outro lugar. Ao salvar, o seu fica no lugar do que está abaixo." † and what is saved now is below, under "Salvo agora" †; erased there: "Este texto foi apagado em outro lugar. Ao salvar, o seu volta a aparecer." †
- Fields in a `fieldset disabled` until hydration. Requests go through `api`, never a raw `fetch`.
- Success closes the sheet, returns focus to the trigger and shows a toast.

## New components

| Component | Behavior |
|---|---|
| `MoneyField` | Text input, `inputmode="decimal"`, fixed "R$" prefix (`aria-hidden`; the label says "em reais"). Dot is always thousands and comma is always decimal: "350.000" is 350 thousand. Accepts pasted "R$ 350.000,00". Formats on blur, never while typing. More than 2 decimals, letters, or dots out of place ("1234.56", "1.25,00"): "Informe um valor em reais, como 350.000,00." Sends cents |
| `DateField` | Native `input type="date"`, optional `time` beside it. The phone's own picker, no calendar library. Error: "Informe uma data válida." With `shortcuts`, buttons below: "Hoje", "Amanhã", "Em 7 dias" |
| `InternationalPhoneField` | `native-select` "País" (Brasil +55 first and default, then alphabetical) + number. Brasil formats as `PhoneField`; other countries take digits only. A pasted number starting with "+" picks its country. Labels: "País" and "WhatsApp" |
| `Combobox` | Text field that offers what may be meant, in an ARIA list below it. The first one is marked; arrows change it, Enter or a touch chooses, and the first Escape closes only the list. The list may be wider than a narrow field, up to 24 rem and the screen. Leaving the field keeps what was typed |
| `StateField` | `Combobox`, "Estado (UF)". Found by the name or the code, without accents ("goias", "GO"); a click opens the 27. The form gets only the code. What is not a state is refused when the field is left, and before "Continuar": "Escolha um estado da lista." What the city fills, or what was chosen, is selected while the field has the focus, so typing replaces it; what the person already began is never replaced. |
| `CityField` | `Combobox`, "Cidade", with the municipalities of the IBGE (`lib/cities-list.ts`, written again by `scripts/cities-list.mjs`; the site never calls the IBGE). They load when the person enters the field; without them it is a text field. Accents, capitals, spaces, hyphens and apostrophes do not matter. With a state, only its cities; without one, all of Brazil with the code beside, and the choice fills the state, where the form asks for it. The same name comes first, then the ones that start so, with the capital before, then the ones that have it. The cities the account already wrote come before all. "goiania" becomes "Goiânia" when the field is left. It never holds: a city that is not in the list is saved as typed, with "Não achamos esta cidade. Você pode usar o que digitou." † Another state keeps the city and says: "Goiânia não é uma cidade do estado escolhido (SP). Confira a cidade ou o estado." † Where only the city is asked, as when closing a deal, it follows the state on the record, which it does not write: "Goiânia não é uma cidade do estado que está no cadastro (SP). Confira a cidade." † |
| `ContactSearch` | Search input, label "Buscar cliente", with results in a list of buttons **below** it, not an ARIA combobox. Starts at 2 characters, waits 300 ms, at most 5 results. Each: name, WhatsApp, main profile. Polite message: "3 clientes encontrados." / "Nenhum cliente encontrado." "Cadastrar novo cliente", where the form can create one, is always below the field: before typing, with no result, when the search fails and when the text is refused as a CPF. What was typed goes along: a name to "Nome", a mobile number to "WhatsApp"; a CPF, CNPJ or e-mail goes nowhere |
| `PossibleMatches` | See below |
| `LabelBadge` | Name on the label's color. Always with the name, never a colored bar alone. Up to 40 characters, cut with an ellipsis; with large text it wraps, and is whole |
| `LabelPicker` | List of checkboxes with `LabelBadge`, a search input from 8 labels on, and the link "Gerenciar etiquetas" → `/configuracoes/funil#etiquetas`. Empty: "Nenhuma etiqueta criada." with the same link |
| `MemberPicker` | List of checkboxes (several) or radios (one) with member names, the person first as "{nome} (você)" |
| `DocumentUpload` | See "Documents" in `phase-2-contacts.md` |
| `Timeline` | See below |
| `FollowUpItem` and `FollowUpSheet` | See `phase-2-agenda.md` |

`SensitiveField`, `TagField`, `RadioField`, `FormSheet` and the option select of the profile move from their features to `components/shared`, because features do not import each other. The behavior does not change.

### PossibleMatches

Shown when a new person looks like someone registered (C5), inside the form, between the fields and the buttons:

- Heading "Esta pessoa já está cadastrada?", then up to 5 rows: name, WhatsApp, e-mail, and why: "Mesmo WhatsApp", "Mesmo e-mail" or "Nome parecido". Button per row: "Usar este cadastro" (accessible name with the person's name).
- Below: "É outra pessoa: cadastrar mesmo assim" (`variant="outline"`).
- It appears on the first submit, not while typing. Focus goes to the heading. Changing name, WhatsApp or e-mail removes the list, and the next submit checks again.
- No match: the form saves at once, with no extra step.
- After a lost answer of a new deal, a line under the heading says that the deal may have been created too (`phase-2-board.md`).
- If the check fails, nothing is saved: form alert with the shared network text.

### Timeline

`<ol>`, newest first, grouped by day (`h3` "Hoje", "Ontem", "20/12/2026"). Each entry: icon by kind, title, author, time and text (`whitespace-pre-wrap`, plain, links not clickable).

| Kind | Icon | Title |
|---|---|---|
| Call | `Phone` | "Ligação" |
| Message | `MessageCircle` | "Mensagem" |
| Visit | `MapPin` | "Visita" |
| Proposal | `FileText` | "Proposta" + amount, when there is one |
| Note | `StickyNote` | "Comentário" on a deal, "Anotação" on a customer |
| Automatic | `History` | the change: "Etapa: Visita → Proposta", "Responsável adicionado: Ana", "Valor: R$ 340.000,00 → R$ 350.000,00", "Negócio fechado", "Negócio perdido: Preço", "Negócio reaberto: {motivo}", "Pedido para passar o cliente para a imobiliária", "Pedido para passar o cliente para o responsável: aceito" (or "recusado", "cancelado"; the reason never appears) |
| Site form | `Globe` | "Novo interesse pelo site" + form name |

- Someone who left keeps the name. A change with no person: "Sistema".
- "Editar" and "Remover" appear only on entries the person may change (C49). Removing asks with `ConfirmDialog`: "Remover este registro?", "Ele sai da linha do tempo. Não dá para desfazer.". Automatic entries have neither.
- "Carregar mais" at the end (20 per page); focus goes to the first new entry. No infinite scroll.
- **Registrar** (`FormSheet`): radios "Ligação", "Mensagem", "Visita", "Proposta", "Anotação"; "Data e hora" (now by default; in the future: "Use uma data que já passou."); "Valor da proposta (opcional)" only for Proposta; "Detalhes (opcional)", required for Anotação. Toast "Registro salvo.", for 10 seconds after a new one, with "Marcar follow-up" †: it opens "Novo follow-up" with the customer or the deal of the page, and closing it gives the focus back to "Registrar contato". With another sheet open, nothing is opened over it: "Salve ou feche o que está aberto antes de marcar o follow-up." †, and the first notice stays for the rest of its time. It leaves with the page. Both need the same permission, `customer:write`.
- Empty: icon `History`, "Nada registrado ainda", "Ligações, visitas e mudanças aparecerão aqui.". Error: the shared state, only in this block.

## Common states

- **Removing and deleting:** the question always says whether there is a way back and, when the person can know it before, what would be refused. "Excluir" in Financeiro and "Remover" in customers stay as they are: the sentence tells what is final, not the verb.

- Loading, empty and error belong to each block; one failing block never takes the page down. Lists say when a filter hides everything: "Nada encontrado com estes filtros" + "Limpar filtros".
- **404 of a record:** title "Não encontramos este cliente" / "Não encontramos este negócio", text "Ele pode ter sido removido ou unido a outro cadastro." for a customer and "Ele pode ter sido removido." for a deal, button back to the list.
- **Refresh that fails** on the page of a customer or of a deal: what was read and what was typed stay, with "Não foi possível atualizar." and "Tentar novamente". Without network there is no button: the notice of `app-shell.md` says it, above the page, over the loading when nothing was kept. A page left behind is kept for at most 1 hour.
- **Everything read of customers and deals, and the commissions,** leaves at once from the pages left behind when the person loses a permission or changes role in the same account, when a reading is forbidden, or when the account is gone from this tab. After a change of access, what is on the screen is read again, and so is what is of Imóveis and Financeiro. Known limit: if that reading fails without a refusal, the page on the screen keeps what it had, with "Não foi possível atualizar.".
- **The page of a property** follows the same hour, only for the property, its owners, its rentals and the months of them, and so does **the page of a development**, for the development, its floor plans and its price lists. The registry number, the files, the authorizations, the photos and the images leave after 5 minutes, as before: a sheet of the authorizations, of the registry number or of a caption that was open closes when the person comes back, with "O que você digitou não foi salvo." if there was text. Everything read of properties leaves at once, also what is in pages left behind, when a reading is forbidden, or when the person loses a permission or changes role in the same account, or when the account is gone from this tab: "O que você digitou não foi salvo.", if there was text.
- **Financeiro** follows the same hour: the books, the catalog, who may see a book, the starting categories and opening balances, and the list or the record that a sheet hangs from (entries, charges, debts, assets, budgets, reserve, card and invoice). The sheet comes back with its book and its period, whatever page was open meanwhile. A transfer, the commissions, an imported statement, the reports and the notices keep the time of before. Everything read of Financeiro leaves at once, also what is in pages left behind, when a reading is forbidden, or when the person loses a permission or changes role in the same account, or when the account is gone from this tab. A book that is not found, or that the new list does not bring, leaves by itself. "O que você digitou não foi salvo.", if there was text.
- **Membros** follows the same hour, only for the list of members, and leaves at once in the same cases; the invitations keep the time of before. When a member is removed, every tab forgets the team, who may see a book, and the customers. When the answer to the removal is lost, the lists are read again, and the tabs only forget once the member is not in them.
- **The page itself is not of this person any more,** such as Financeiro after a change of role: "Acesso não permitido", or "Página não encontrada" for a part that was turned off, takes its place, and with "O que você digitou não foi salvo." if there was text in it or in a page left behind. In "Aluguéis do mês" and in the developments, only the text of the page on the screen counts, because the other areas stay, with theirs. Known limit: when the developments are turned off, the text in another page of them, left behind, goes without a notice. The focus goes to the title.
- **A form in sight whose answer was lost** says "Não deu para confirmar se foi salvo. Confira antes de repetir." † (without any answer, "Verifique sua conexão e confira…" †), or its own sentence, and never that it failed. A form that saves nothing, such as a search or the reading of a statement file, keeps the usual failure. When the sheet of a customer, a deal, a property, the rule of the agency, a label or a form of the site goes away after that, what is behind it is read again, and not before: under the open form it would take what was typed. Limit: the stage for who takes in a property is not read again.
- **In the sheets of a customer and in the prices of a property,** after a lost answer, or a 409 of the next try, the record is read again and compared with what was sent: when it has all of that, it is the usual success, and nothing says by whom. That reading has 10 seconds in all: after them it is the usual doubt. Limit: a document or an RG comes masked and cannot be compared, and neither can a value that the API stores in another form, so the doubt or the 409 stays.
- **What was typed had been sent, and the answer was lost** (no answer, or a failure of ours): nobody knows whether it was saved. When the page, the sheet or the documents leave after that, "O envio de “{formulário}” pode ter sido salvo. Confira antes de repetir." (†, new text) takes the place of "O que você digitou não foi salvo." in the notices above, and in the ones of a deal that changed or is gone. A comment and the description of a deal, typed on the page itself, follow the same rule as a sheet, and so does what is sent while a month of rent is read again: one notice, of the page. When the answer is lost after the sheet was closed or the page was left, the notice stays until "Fechar", because who closed it is not looking. When the form edits something that exists, the notice also leaves with the next answer to the same form about it; for something new, it stays. A refusal because the data changed, after a try of the same form on the same record without an answer, with the form not on the screen: the notice says again that it may have been saved, never that it was not, because the first try may be what changed the data. It ends with a save that has an answer. A form with its own words for a lost answer says those, with where to check. The notice says only what the screen knows, and never leaves out a text: with another text that was not sent, in another form, or typed or chosen after that sending, it goes on with "O que você digitou depois não foi salvo." (†, new text); a refusal of the next try does not undo the doubt about the first one; and when what failed was only the search for a repeated record, before anything was sent, it is "O que você digitou não foi salvo.". The notice stays after the access ends, so a sheet whose title has the name of a customer or of a colleague, or a text that somebody wrote, goes by a fixed name in it, and the title on the screen does not change: "Papel do participante", "Fechar negócio", "Marcar negócio como perdido", "Reabrir negócio", "Mover negócio", "Gerenciar pessoa", "Cobrança", "Registrar pagamento", "Lançamento", "Empréstimo", "Registrar parcela paga", "Bem", "Dívida de cartão", and in Ajustes "Livro", "Conta bancária", "Cartão", "Categoria" and "Subcategoria" (†). For the same reason, a buyer who is gone while the deal is closed is "Este cadastro não está mais disponível." (†). Known limits: in the sheet of a request to erase, in the caption of a photo and in the data of the buyer inside "Fechar negócio", the notice is still the old one.
- **Limit without network:** when the customer left this account on another computer and the reading fails for lack of network, the page already open in this tab stays until the network is back, for at most 1 hour, with the notice above.
- **The person does not see documents any more, with the page open:** the documents, the files, and the registry number, the authorizations and the rentals of a property leave the page, with their sheet if it is open, the request to erase a file included: "Você não tem mais acesso aos documentos." (†, new text), and then "O que você digitou não foi salvo." when it had something typed that was not being sent. The focus goes to the title of the page. The other sheets and their text stay.
- **Known limit:** after a departure or a merge in another tab, what was typed directly on the page, such as a comment, may be lost without a notice when the app opens the next page as a new document.
- **403 workspace or permission:** shared copy. **429:** shared copy.
- Without `deal:close`, the screen says nothing about honorários anywhere except on the refused close (`phase-2-closing.md`). Without `customer:document`, file sections are not rendered, and CPF, CNPJ and RG stay masked with no buttons.
- Page titles follow the pattern "{Página} · {brand}". A customer's name never goes in the document title, only "Cliente" or "Negócio": titles stay in browser history on shared computers.
