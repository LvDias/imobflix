# Agenda and Início (`/agenda`, `/`)

Uses `phase-2-shared.md`. Criteria 26, 50 to 55.

## Follow-up, in every screen

**`FollowUpItem`:** a "Concluir" button (`Circle` icon, "Concluir: {ação}"), the action, date ("Hoje às 14:00", "Amanhã", "20/12/2026"), customer and deal as links, person in charge when it is not the reader. Late, only of a day before today: `CircleAlert` "Atrasado", `text-destructive`. Of today with its time passed: `Clock` "Passou da hora" †, `text-warning`. The screen works the marks out when it draws: a page left open shows them at the next reading. "Editar" is beside the text, always visible, with the action in the accessible name; with very large text, below it. So "Concluir", "WhatsApp" and "Ligar" are one row from 360 px. Only "Concluir" has a background; the others are `ghost`, each with its icon (`MessageCircle`, `Phone`, `Pencil` in "Editar" and `UserRound` in "Passar para…"). "Remover follow-up" † is inside "Editar", after the fields. From "Para hoje", of Início, "Editar" does not have it: it stays in the agenda, in the customer and in the deal.

It is a button and not a checkbox, because it opens a step.

**`FollowUpSheet`** ("Novo follow-up" / "Editar follow-up"):

| Field | Notes |
|---|---|
| "O que fazer?" | required: "Escreva o que precisa ser feito." With properties on, the help "Em uma visita, escreva qual é o imóvel." †, except in a deal, which already says its property: a follow-up has no link to one |
| "Data" | required, `DateField` with "Hoje", "Amanhã", "Em 7 dias" |
| "Horário (opcional)" | help: "Só fica atrasado no dia seguinte." †; with a time of today that has passed, "Este horário já passou. O follow-up fica em Hoje." † |
| "Responsável" | the person by default |
| "Cliente" | `ContactSearch`; fixed when opened from a customer or a deal |
| "Negócio (opcional)" | the open deals of that customer |

A new one starts in "O que fazer?"; editing starts at the title, so a phone does not open the keyboard over what is there.

A past date is accepted, with the note "Esta data já passou. O follow-up vai aparecer como atrasado.". Toast "Follow-up salvo."; for a later day, in São Paulo, "Follow-up salvo. Ele aparece no Início em 26/12/2026." †, and with somebody else responsible, or nobody, "Follow-up salvo para 26/12/2026." †. No name in it.

† A new follow-up discarded while sending, when it is not known whether it was saved (no answer, or an error of the server): the toast is "Não deu para confirmar se foi salvo. Confira antes de registrar de novo.", and the lists are read again. A refusal keeps the text of `FormSheet`, with its reason. "Registrar contato" does the same. With the form in sight, both say "Não deu para confirmar se foi salvo. Toque de novo em Salvar, sem mudar nada: não vai repetir." †, and without any answer "… Verifique sua conexão e toque de novo em…" †: the same content repeats its code.

**Concluir** (`FormSheet`): "Como foi? (opcional)", radios for the kind of record ("Ligação", "Mensagem", "Visita", "Anotação", the last by default) shown once something is typed, and the checkbox "Criar o próximo follow-up". "Concluir" saves; ticked, the new follow-up sheet opens with the text, customer, deal and person already filled, and the text selected, so typing takes its place. The item leaves the list: toast "Follow-up concluído.", with "Abrir negócio" for 10 seconds when it has a deal, except in the page of that deal and when the next one opens. Closing the second sheet does not undo the first.

**Concluir without an answer:** it may have been completed, so the sheet says "Não deu para confirmar se o follow-up foi concluído. Verifique sua conexão e toque de novo em Concluir, sem mudar nada: não vai repetir." † and the list is read again. The API does not complete twice, and the next follow-up only comes from its own sheet, whose code keeps it single. The second try then answers 409: "Este follow-up já foi concluído ou mudou em outro lugar. Confira na lista." †, and the sheet of the next one still opens when it was asked for. The same sentence serves "Editar", "Passar" and "Remover".

**Changed on another device while the sheet was open:** "Editar" and "Passar" send in `seen` what the sheet had when it opened, also after the list behind is read again. The API then saves nothing, and the sheet stays with its sentence, "Este follow-up mudou em outro lugar. Feche, confira e edite de novo." †, and, with something typed in "Editar", the one about copying below. To edit again the person closes the sheet and opens it from the list, which was read again.

**Completed or removed on another device, with something typed:** in "Concluir" with a text and in "Editar" with a change, the sheet stays open with the reason, "O que você digitou não foi salvo. Se precisar do texto, copie antes de fechar." † and the focus on it; the list behind is read again. With nothing typed, and in "Passar", the sheet closes with the toast. So does a second "Concluir" after a try without an answer, whose text may have been saved. **Limit:** the sheet kept open with a text that was not saved still shows the name of the customer after a 404, also when that customer was handed to somebody else or erased. It goes when the sheet closes.

**To write and to call** †, in "Para hoje" and in the agenda, right after "Concluir", which stays where it was: "WhatsApp" (read as "Escrever no WhatsApp: {nome} (abre em nova aba)") and "Ligar" ("Ligar: {nome}"). The conversation opens empty, because the text of the follow-up is a note of who made it. Neither completes the follow-up nor records a conversation: the system does not know if anybody answered. They show only when the API gives the number (`contact.whatsapp`): to who has full access, or access through the deal of this follow-up while the customer takes part in it; never of who was removed, anonymized or left with a broker. The screen looks only at the number, never at the access, and does not say why it is missing. Not in the record nor in the deal, which have the same buttons.

**Remover,** in "Editar": `ConfirmDialog` "Remover este follow-up?", "“{ação}”. Data: {data}. Depois de remover, você tem alguns segundos para desfazer." †. The toast "Follow-up removido." has "Desfazer" for 10 seconds: it registers an open follow-up equal to the one removed, with the same person in charge, and says "O follow-up voltou para a lista." †. Refused: "O follow-up não voltou." † and the reason. No answer: "Não deu para confirmar se o follow-up voltou. …" † with "Tentar de novo", which sends the same `action_id`. "Cancelar" goes back to the sheet, with what was typed. "Remover" closes it, and what was typed goes. It removes also when the list was read again behind the sheet. Without a person in charge, whom the API asks for, there is no "Desfazer" and the question says "Não dá para desfazer.". 404 (someone already completed or removed it): "Este follow-up já foi concluído ou removido." 409 (someone changed it or handed it over in the meantime): "Este follow-up já foi concluído ou mudou em outro lugar. Confira na lista." † In both, in every action, the list reloads.

## Visit, with `VISITS_ENABLED`

`../visits.md`. The same item and the same sheets, with these differences. Every text here is new and waits for Luan.

- **Item:** the mark `MapPin` "Visita", the place as the title, and the note at the end. The names of the buttons for who hears them are the ones of a follow-up, "Concluir: Visita: {lugar}". A property that the reader can open has the link "Ver imóvel IM-0042".
- **"Marcar visita"** beside "Novo follow-up", here, in the customer and in the deal. The sheet is called "Marcar visita" or "Editar visita":

| Field | Notes |
|---|---|
| "Imóvel ou lugar" | required: "Escolha um imóvel ou escreva o lugar da visita." With access to properties, the button "Escolher um imóvel cadastrado" opens the search below the field; choosing fills the field and shows "Imóvel cadastrado: IM-0042" with "Tirar o vínculo", or "O imóvel ligado não está mais disponível." Typing over it takes the link away. In a deal, it starts with the property of the deal |
| "Data", "Horário" | both required. "Informe o horário da visita." |
| "Responsável", "Cliente", "Negócio (opcional)" | as in a follow-up |
| "Observação (opcional)" | up to 500 characters. "Por exemplo: pegar a chave na portaria." |

  Under the day and the hour: "Esta data já passou. A visita vai aparecer como atrasada." and "Este horário já passou. A visita fica em Hoje." Toasts "Visita salva.", and "Visita salva para 26/12/2026." for a later day. Without an answer, or already completed elsewhere, the texts of the follow-up.
- **With visits on,** the form of a follow-up loses the help "Em uma visita, escreva qual é o imóvel.". The form of a visit never has it, also with visits off.
- **Editing** has "Cancelar visita" in the place of "Remover follow-up". It opens "Como foi a visita?" with "Foi cancelada" chosen. What was typed in the edit is not saved.
- **"Como foi a visita?":** "O que aconteceu?", radios "Aconteceu", "Não aconteceu", "Foi cancelada", none chosen ("Diga o que aconteceu com a visita."; "Aconteceu" before the day: "O dia desta visita ainda não chegou. Se ela já aconteceu, corrija a data antes."); "Conte em poucas palavras (opcional)"; "Criar o próximo follow-up". Saves with "Salvar resultado". Toast "Resultado da visita salvo.", and without an answer "Não deu para confirmar se o resultado da visita foi salvo. … toque de novo em Salvar resultado…". The next follow-up is a plain one, with an empty text.
- **In the timeline:** "Aconteceu. Visita: {lugar}, 22/12/2026 às 10:00." and, below, what was typed.

## Agenda (`/agenda`)

- `h1` "Agenda", action "Novo follow-up". Three links switch the view: "Calendário" † (the first one, without anything in the address; see "Calendar" below), "Follow-ups" (`?ver=follow-ups`) and "Aniversários" (`?ver=aniversarios`). What sends to the list of follow-ups, as "Ver agenda" of Início and the links of the chat, carries `ver=follow-ups`.
- "De quem" (`responsavel`): "Meus" (default), each member, "Todos", and, for owner and admin, "Sem responsável" with the number when there is any. In an individual account of one person it is not there; it shows when there is somebody else, when something was left without a person in charge, when the address asks for others, or when the people, or the number of what was left, cannot be read, and it stays after being used. Limit: with somebody else in an individual account, it comes after the list of people, and moves the list down once.

**Follow-ups:** three groups with `h2` and number: "Hoje", "Atrasados", "Próximos". With late ones, a button above the groups says "6 atrasados" † or "1 atrasado" † (the whole count, with the icon and the colour of a late follow-up; heard as "6 atrasados, ir para a lista" †). It takes the focus to the heading "Atrasados", and changes no address. "Hoje" is the whole day, also what its time has passed, with "Passou da hora" †. Oldest date first; on the same day, those with a time first. A group with nothing is not rendered, except "Hoje": "Nada para hoje.". Today comes whole. "Atrasados" and "Próximos" have 20 and a button ("Carregar mais atrasados", "Carregar mais"). Of "Próximos", only the first five show, until "Mostrar mais 15" †, which reads nothing new. Their numbers are the whole count, from the server.

**Sem responsável:** text "Estes follow-ups eram de quem saiu da conta.". In an agency, where a merge or a change of the person in charge also leaves them there, "Estes follow-ups eram de quem saiu da conta ou deixou de ver o cliente ou o negócio.", and a help text says who can receive it (`phase-4-customer-ownership.md`). Each item has "Passar para…" (`MemberPicker`, one). Toast "Follow-up passado para {nome}.".

**Aniversários:** next 30 days, grouped by day: "Hoje", "Amanhã", "25/12, sexta-feira". Each: name (link), WhatsApp, "faz 42 anos". A person born on February 29 shows "nasceu em 29/02" in common years. Empty: icon `Cake`, "Nenhum aniversário nos próximos 30 dias", "Preencha a data de nascimento dos clientes para ver aqui.".

**Layout.** 360 px: one column, cards with full-width targets, "Concluir" 44 px. ≥ md: rows, `max-w-3xl`. The calendar takes the whole width.

**States.** Loading: 6 rows. Empty: icon `CalendarCheck`, "Nenhum follow-up", "Crie um para não esquecer a próxima conversa.", "Novo follow-up". **No customer at all:** "Comece pelo primeiro cliente", "Um follow-up é sempre de um cliente.", "Cadastrar cliente" → `/clientes?novo=1`. Error: "Não foi possível carregar sua agenda.".

**In the follow-up form,** "Nenhum cliente encontrado." is followed by "Cadastre em Clientes antes." with a link to `/clientes?novo=1` that opens in a new tab, and says so in its accessible name, so that nothing typed is lost. While the deals of the customer load, "Negócio (opcional)" shows "Carregando…", is not the answer "Nenhum", and saving waits for them. If they fail, the message below the field says so and saving without a deal is allowed.

### Calendar

Every text here is new and waits for Luan †. It only reads what the lists already show, so it has no switch.

1. **Views:** "Mês", "Semana" and "Dia", with "Hoje", the one before, the next one and the title of the period ("dezembro de 2026", "27 de dezembro de 2026 a 2 de janeiro de 2027", "terça-feira, 22 de dezembro de 2026"). The view and the day live in the address (`visao=mes|semana|dia`, `data=2026-12-22`). Without them: today, in Semana from 48rem of width and in Dia below it. The week starts on Sunday. "De quem" is the one of the list; the birthdays are always all the ones that the reader sees.
2. **Semana and Dia:** a column for each day, with each event at its time, and a line for now. The hours go from 7:00 to 21:00, and further when an event, or now, is out of them. On a computer the page does not scroll: only the hours do, starting one hour before now, and the days and "Sem horário" stay above them (in Dia, "Sem horário" with more than 4 goes along). "Sem horário" has the birthdays and what has no time. A week on a phone scrolls to the side in its own region.
3. **Height:** a follow-up has no end, so every one has the same height, which says nothing of how long it takes. The ones that would cover each other are side by side. In Semana, up to 3, or 2 and "+N"; in Dia, all.
4. **Mês** on a computer: the weeks share the height of the window, so that the whole month is seen at once. Up to 3 for each day, or 2 in a window lower than 56rem, and "+N". "De quem" is beside the tabs. A very low window may still scroll. On a phone: each day has its number and up to 3 dots, and choosing it shows its list below, with the same items of the lists ("Concluir", "WhatsApp", "Editar"). The number of a day in Mês and in Semana, and "+N", open that day.
5. **Kinds:** `CalendarCheck` a follow-up, `MapPin` "Visita: {lugar}", `Cake` "Aniversário: {nome}". State, with icon and text: `CircleAlert` "Atrasado", `Clock` "Passou da hora", and `Check` with the text crossed out, "Concluído", or "Encerrada" for a visit, because a visit that was cancelled or did not happen is closed too and the calendar does not know which. The accessible name starts with what is on the screen, in the same order: hour, state, text and customer; then "Follow-up", when it is one, person in charge when it is not the reader, and day.
6. **Pressing an event** opens what the app already has: "Editar follow-up" or "Editar visita"; of a completed one, which cannot be edited, the deal, or the customer without a deal; of a birthday, the customer. **To complete,** the lists, or the list of the day in Mês on a phone.
7. **Pressing an empty hour or an empty day** opens "Novo follow-up" with the date and the hour filled. By keyboard, "+" of each day does it with the date, in "Semana" and "Dia" (from "Mês" on a computer, the day opens first), and the hour is typed in the form: 24 more stops of Tab for each day would make the page slower for who uses it.
8. **Out of this delivery:** dragging to change the date (it is changed in "Editar"), a duration, events that are not of a customer, repetition, and sending to other calendars.
9. **States.** The grid stays while it loads, with "Carregando…" beside the title. Failure: the message above the grid and "Tentar novamente". After each change of period, who hears the page gets the title and "5 compromissos.".
10. **API:** `from` and `to` in `GET /api/follow-ups` and `GET /api/contacts/birthdays`, both or none, at most 42 days, or 422. With them the follow-ups bring the completed ones too, with `is_completed`. Who sees what does not change. One whose text went with the erasure of its customer never comes.

## Reminders

`../reminders.md`. Every text here is new and waits for Luan †.

- **Button "Avisos da agenda"** †, an icon beside the views of "Calendário": `Bell` when the sound or the notices with Imobflix closed are on in this device, `BellOff` when not, with "Avisos da agenda: ligados" † or "Avisos da agenda: desligados" † as its name. It opens a popup: "Avisos com som" †, "Com o Imobflix aberto, um aviso com som aparece 10 minutos antes e na hora de cada follow-up seu que tem horário." † and "Ativar avisos com som" †.
- **Turned on,** the popup says "Ligados neste aparelho. Deixe o Imobflix aberto. Depois de abrir ou recarregar a página, toque nela uma vez: sem isso, o navegador mostra o aviso sem o som." †, with "Testar o som" † and "Desligar avisos" †.
- **Always there:** Configurações → "Avisos da agenda" † (`/configuracoes/avisos`, icon `Bell`, "Um aviso com som antes e na hora de cada follow-up." †), for who has `customer:read`.
- **Result of the press,** in a polite message: "O som tocou agora. Se você não ouviu, confira o volume do aparelho e se esta aba está sem som." †; refused, "O navegador não deixou tocar o som. Os avisos aparecem na tela mesmo assim. Libere o som deste site nas configurações do navegador e teste de novo." †; not kept, "Este navegador não guardou a sua escolha." †
- **The notice** is the toast of the house, in any page: "Daqui a pouco, às 14:30" † and then, in its place, "Marcado para 14:30" †, with the action and the name of the customer below, "Ver na agenda" † and "Fechar". It stays until it is closed, until the follow-up is completed, moved or erased, or until 30 minutes after the hour. It never takes the focus.

**With Imobflix closed,** only while the server has it on: "Com o Imobflix fechado" †, below the sound in the same popup and in "Avisos da agenda". Nothing of it shows on the page of the Agenda.

- **Text:** "Este aparelho avisa 10 minutos antes de cada follow-up seu que tem horário, sem o nome do cliente. No iPhone e no iPad, só com o Imobflix aberto pela tela de início (iOS 16.4 ou mais novo)." †
- **Button** "Ligar neste aparelho" † / "Desligar neste aparelho" †. A browser that cannot has, in its place, "Aberto assim, este navegador não recebe esses avisos. No iPhone ou iPad: no Safari, toque em Compartilhar e em Adicionar à Tela de Início, abra por lá, entre e ligue. Se você já tinha o ícone, remova e adicione de novo." †
- **Result,** in a polite message: "Avisos ligados neste aparelho." †, "Avisos desligados neste aparelho." †, "O navegador não permitiu os avisos. Libere as notificações deste site nas configurações do navegador e tente de novo." †, "Este navegador não conseguiu ligar os avisos. Verifique sua conexão e tente de novo." † or, from the API, "Este navegador usa um serviço de avisos que o Imobflix não conhece." †
- **The notice** is of the system, with the title "Imobflix" and "Você tem um compromisso às 14:30" †. A touch goes to the tab that is already in the Agenda, or opens it.

## Início (`/`)

Replaces the placeholder. `h1` "Início", with today's date as the description ("terça-feira, 22 de dezembro").

**Blocks.** Each is a `Card` with `h2`, up to 5 items, and its own request, loading, empty and error. They share only the frame, `HomeBlock` (title, number, content, link), and a list with order and permission; a new module adds one entry. **The order is by what cannot wait:** "Para hoje", "Aluguéis em atraso", "Repasses para fazer", "Cobranças a vencer", "Propostas abertas" † (only with `PROPOSALS_ON_HOME_ENABLED`), "Aniversários de hoje", "Negócios parados", and then what is of the next weeks: authorizations, rentals, price lists, and the deals of others in the properties of the reader. The same on the phone, on the computer and for who hears the page. One block failing never affects another.

| Order | Block | Items | Link | Empty |
|---|---|---|---|---|
| 1 | "Para hoje" | the reader's follow-ups: up to 5 of today, then up to 3 of the days before, the oldest first, as `FollowUpItem`. The number is of all of them | "Ver agenda" → `/agenda?ver=follow-ups`, or "Ver agenda (mais 4)" † with how many are not there | "Tudo em dia. Nada para hoje." and, below, "O próximo:" † with the next follow-up of the reader, as `FollowUpItem`; or, for a reader without any open follow-up, "Nenhum follow-up marcado. Anote a próxima conversa e ela aparece aqui no dia." † with "Novo follow-up", which opens the form right there |
| 2 | "Aniversários de hoje" | name (link to the customer), WhatsApp, "faz 42 anos" | "Ver próximos" → `/agenda?ver=aniversarios` | not there |
| 3 | "Negócios parados" | customer, property, stage, "Parado há 9 dias", longest first; link to the card | "Mostrar mais" (5 at a time) | not there |

- **"Propostas abertas"** † (`../proposals.md`, 30 to 37): customer, link to the deal, "Proposta do comprador: R$ 400.000,00" † and "Aberta. Prazo: até 10/01/2027" †. An expired one has the badge "Prazo vencido em 10/01/2027" †, with the icon and the colour of a warning. "Mostrar mais" (5 at a time). Not there when empty.
- Follow-ups can be completed right here.
- **Today before late.** With `VISITS_ENABLED`, the visits of today come first and all of them show, also past the 5. A visit of today never leaves the block because of old ones. "Of today" is by the day: one at 10:00 stays among them after 10:00, with "Passou da hora" †. The block reads all the late ones and today's, 100 at a time, because the API gives the oldest first.
- **"Clientes que chegaram ({N})"**, above the blocks, only in an individual account and only while there is one (`arrival=pending`): "Avise cada um e confira o cadastro." and "Ver clientes" → `/clientes?chegada=pendentes`.
- **Layout.** 360 px: one column. ≥ lg: two columns, "Para hoje" on the left at full height, the others stacked on the right. With nothing on the right, "Para hoje" takes the width, up to `max-w-3xl`. It keeps to its half until every block on the right answered, and then grows once, to the right.
- **"Contatos novos pelo site ({N})"** †, at the top, right after the requests to erase data: see "New leads" below.
- **Only "Para hoje" says that it is empty.** Birthdays, stopped deals and charges are there only with something to say, or when their reading failed, as the blocks of properties. The next birthdays stay in Agenda. A block that leaves gives the focus to the title of the page only when the focus was in it.
- **Nothing jumps.** A block that shows only when it has something may arrive late. Until its first answer, the blocks after it wait; a failure does not hold them. At the top of the page, only "Contatos novos pelo site" makes the rest wait, for 1 second at most, also with reduced motion: a slow answer must not leave Início blank. After that the rest shows, and the block pushes it down if it still comes. The other notices there are rarer, and can still push the page down when they arrive.
- **How many are not there.** The link to the whole list says it: "Ver imóveis (mais 4)" †.
- **Loading:** 3 rows per block. **Error in a block:** "Não foi possível carregar." + "Tentar novamente", small, inside the card.
- **New workspace, no customer at all:** the blocks of this file are not rendered. In their place, "Comece pelo primeiro cliente", "Com nome e WhatsApp, você cadastra o cliente e abre o primeiro negócio dele." †, "Cadastrar cliente e negócio" † → `/negocios?novo=1`, which opens the form. Limit: the sheet is still called "Novo negócio", because other places open it too. Below, as lines with a link, only what is still missing:
  - with properties turned on, the lines of properties and developments, as in "Próximos passos" below. **The customer comes first,** with the only button: on the first day the broker already has people writing on WhatsApp, a name and a number are enough to register one, and the deal and the follow-up start there. A property asks for more, and its owner is a customer too. Who came for the properties finds the line in the same card. The first owner registered in a property is also the first customer, and closes this card;
  - for who can create books and sees none: "Para receber as suas comissões e controlar o dinheiro" † → "Criar livro" (`/financeiro/ajustes?secao=livros&novo=1`). With one book, and no entry in it of any year: "Seu livro ainda está vazio" † → "Novo lançamento" (`/financeiro/lancamentos?livro={id}&novo=1`). With two books or more there is no line;
  - "Complete seu perfil quando puder" → `/configuracoes/perfil`, while there are items missing.
  **After the first customer,** below the blocks of the day, a card "Próximos passos" † with only what is still missing, and no card when nothing is. It shows when all the blocks of the day are there, so that they do not move it. The notices at the top, which show only when they have something, can still push the page down when they arrive. Limit: it cannot be dismissed; it goes when each step is done. The profile is not here: it has its own reminder.
  - with properties turned on, for who has `property:write`, until the first property or development of the account: "Imóvel para vender, para alugar ou já alugado" † → "Cadastrar imóvel" (`/imoveis?novo=1`) and, with developments turned on, "Lançamento de uma construtora, com plantas e preços" † → "Cadastrar empreendimento" (`/imoveis/empreendimentos?novo=1`);
  - first of all, for who has `customer:write`, until the first deal that they see, open or closed: "Para acompanhar uma compra ou uma venda" † → "Novo negócio" (`/negocios?novo=1`). It is for who registered a customer in Clientes, without a deal;
  - the line of the book, as above.

  The deals and the entries are asked with one row each. Once there is one, they are not asked again until something is saved. A reading that fails gives no line.

  The block of charges stays for who has a book. While it is not known whether there are customers, the page shows the skeleton, not the empty blocks.
- **No block for the role** (Financeiro, until Phase 3): shared empty state, "Disponível em breve", as in the placeholders.

### New leads

Who wrote through a form, the one that the broker pasted in their own site or the one of the site that we host, is seen first, with how long they have waited.

1. **What is new:** a deal in an open stage with an entry from a form that nobody has acted on. Any open stage, because who already has an open deal joins it, wherever it is. A lead typed by a person, also with the source "Site", is not of this list: only a form gives an entry.
2. **What ends it,** when it was recorded after the person wrote: a call, message, visit, proposal or note, on the deal or on the customer; a move to another stage, or the reopening of the deal; a follow-up created or completed, for the deal or for the customer without a deal. What is of another deal of the same person does not end it: the two may have different brokers. It counts by when it was recorded, not by the date typed in it. Opening the deal, or changing its value, people, labels or data, does not end it: the person still has no answer. Removing that record brings the lead back.
3. **It also ends by itself** after the days that make a deal stopped (7). From there it is in "Negócios parados", which is where a deal without movement already goes, so nobody is lost and an old request does not stay forever before the ones of today. Who writes again starts again.
4. **Out of the list:** a closed, lost or removed deal, and a customer who was erased, removed, or left with a broker.
5. **How long:** since the first entry that nobody acted on, also when the person wrote again later: "Espera há 3 horas" †, in minutes, then hours, then days, always rounded down, and "Espera há menos de 1 minuto" †. The time is the one of the last reading of the list.
6. **The block:** up to 5, who waits longest first, with the name of who wrote, who may be a seller or a second buyer, the link to the deal and how long, and "Mostrar mais", 5 at a time. Below the title, how it ends: "Anote a conversa ou marque um follow-up, e a pessoa sai daqui." † It is there only with somebody in it, or when the reading failed, because a silent failure would hide who waits. One person with two deals, to buy and to sell, is in two lines.
7. **Who sees it:** the same as the list of deals. In an individual account, everyone with `customer:read`. In an agency, a broker sees only the deals in which they are in charge, and the owner and the admins see all.
8. **No switch and no new table:** it only reads what is already kept, in a list that the person already sees, and without an entry from a form nothing shows. The site that we host keeps its own switch.
9. Limit: writing on WhatsApp is not recorded by itself, so who answered there stays in the list until something is noted.

## Keyboard and screen readers

- After completing or removing, focus goes to the next item, or to the heading of the group. The numbers in headings update without being announced.
- Switching the view or the person moves nothing: focus stays on the control, and a polite message gives the result, "4 follow-ups.".
- On Início each block is a `<section aria-labelledby>`.
