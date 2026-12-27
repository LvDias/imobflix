# Developments (launches): P7

**Status, 2026-12-25: P7a and P7a2 are approved to build by the product owner.** P7a3 and P7a4 were added on 2026-12-27, and their texts and legal points wait for review. **P7b is approved to build since 2026-12-27, switched off by `DEVELOPMENT_UNITS_ENABLED` until the product owner approves what he sees.** It details P7 of `properties.md` and follows its rules: what is not said here is as there. `security-qa` read it on 2026-12-25: its conditions are here, and the ones of P7b come before any code of it. The product owner decided on 2026-12-25 what is at the end. Track: Full (migrations, isolation, and a deal that points to another module).

Goal: a broker who sells launches stops typing the development, the floor plan and the price in each deal, and does not quote a price list that is no longer valid.

Marks, as in `properties.md`: **[B]** in the brief. **[R]** our recommendation. **[M]** left to the Maestro, reversible. **[L]** decided by the product owner. **[confirmar]** legal or council reading. **†** a text of the screen that waits for review. "P 20" is criterion 20 of `properties.md`.

## The idea that decides the rest

**The stock belongs to the developer, not to the broker.** Several brokers sell the same units, and the official situation is in the system of the developer. Imobflix cannot know it, so it never says that a unit is free. It keeps what the broker was told, and when. So the first slice stops at the floor plan and the price list, and units come after it, only the ones that the broker is working on.

## Words

| Here | On screen | What it is |
|---|---|---|
| Developer | "Construtora" † | the company that builds or sells; "incorporadora" enters the same field |
| Development | "Empreendimento" † | a building, a condominium of houses or an allotment, sold by the developer |
| Floor plan | "Planta" | a type of unit in it: 2 bedrooms with 65 m², or a lot of 300 m² |
| Price list | "Tabela de preços" † | the prices of the floor plans that the developer gave, with the day they start |
| Unit | "Unidade" † | one apartment, house or lot: "Torre A, 1203" |
| Reservation | "Reserva" † | the unit that the developer is holding for a customer, until a day and a time |

**The screen never says "Lançamentos" for a development:** it is already the name of the entries in Financeiro. The page is "Empreendimentos", inside Imóveis.

A development is not a property: it has no owner, no authorization and no registry number of its own, and it does not enter the list of properties. A unit bought and offered again by its owner is a common property, registered as today.

## Slices

| | What | Useful alone because | Depends on |
|---|---|---|---|
| **P7a** | development, floor plans, price list, images, link with the deal | the broker finds what fits the customer, sees if the price is still valid and creates the deal without typing it again | P1c and P2a |
| **P7a2** | the price list read from a spreadsheet of the developer | nobody types dozens of prices again at each new list | P7a |
| **P7a3** | adjusting a price list by a percentage, and simulating installments | a new list of "+3%" takes one step, and the broker answers a buyer about down payment and installments on the spot | P7a |
| **P7a4** | files: book, price list in PDF, specifications | the broker opens what the developer sent from the page of the development, without looking for it in the phone | P7a |
| **P7b** | units and reservations | a reservation does not expire unnoticed, and nobody promises the same unit twice | P7a |
| **Later** | see "Left for later" | | |

**P7a is the smallest one that works in real life.** Without the price list it is only a catalog, and without the link the broker still types everything in the deal. The number of the unit stays, as today, in the description of the deal.

Journey of P7a: register a development with only what is required, add two floor plans, type the price list, send the images, find it by price and bedrooms, create a deal from a floor plan, and publish a new price list without changing that deal.

## Who sees and who changes

No new permission. Only individual accounts, until P3 opens properties to agencies (P 3).

| | Titular, admin | Broker | Assistant | Finance |
|---|---|---|---|---|
| See development, floor plans, price list, images, files, units | yes | yes | yes | no |
| Register and change them, price list included, and send and remove files (`property:write`) | yes | yes | yes | no |
| Remove and restore (`property:manage`, or who registered it) | yes | what they registered | what they registered | no |
| Reserve, renew and release (`property:write` and `customer:write`) | yes | yes | yes | no |

In an agency, to be confirmed with P3: the whole team sees; only titular and admin change the development and the price list; a colleague reads that a unit is reserved, until when and by which broker, **never for which customer**.

## P7a. Development, floor plans, price list

### Access and safety

1. Same module and schema, `properties`. Every read and write is filtered by the `workspace_id` of the `Actor`. Tests for each new record: account B gets 404 by id, 422 inside a body, and nothing in lists, counts and suggestions.
2. **`DEVELOPMENTS_ENABLED`** [M], missing or empty is off, and a value that is not `true` or `false` stops the API at startup. It only counts with `PROPERTIES_ENABLED` on. Off: the routes answer 404, "Empreendimentos" does not appear, and the deal is the one of today. What was already stored is still erased and restored by the rules below. **Editing a deal meanwhile never drops its development in silence:** the link and the floor plan stay as they were, and linking that deal to a property is refused (409), without the name of the development. Test: edit the deal with it off, turn it on, and the link is there.
3. Every edit carries the version seen, and a conflict answers 409. Registering twice with the same key, after a lost answer, gives one record.

### Development and developer

4. **Required:** name, developer, category, state, city and neighborhood. The rest shows as "Falta preencher" and never blocks saving. [R]
5. **The developer is a name in a short list of the account,** chosen from the ones already used or typed there. The same name, ignoring case and accents, is the same developer. Renaming it changes every development of it. It is not a customer, and **it has no contact person:** name and telephone of who works there are personal data, and belong in a customer record. Beside the field: "Só o nome da empresa. O contato de quem trabalha lá fica em Clientes." †
6. **Other fields,** all optional: address; situation of the works, "Na planta", "Em obras" or "Pronto" [B, "Em obras" is R]; delivery, as month and year; up to three differentials, 120 characters each [B]; description, 5,000, with the warnings of P 9 and P 12; private notes, 2,000, which are never shown outside the account.
7. **Registration of the development ("registro de incorporação" or of the allotment)** is a field of its own. It belongs to the company and has to appear in the ads, so it is not a secret as the registry number of an owner is. Empty, the record says "Falta o registro de incorporação. Confirme com a construtora antes de oferecer." † It does not block registering nor the deal; publishing without it stays blocked, when required [B]. In P7b, reserving a unit without it asks for a confirmation first. **[confirmar]**
8. A development with the same name in the same city shows a warning with the link, and may be saved.
9. A delivery month that already passed, with the works not "Pronto", shows "A entrega prevista já passou. Confirme com a construtora." † Nothing changes alone.

### Floor plans

10. A development has up to 100 floor plans. Each one has a name ("2 quartos com suíte"), required and unique in the development, its category and the fields that "Fields by category" of `properties.md` gives to it. Another field answers 422. Only for sale.
11. **Availability,** changed by hand: "Disponível", "Poucas unidades" or "Indisponível" [B], with the day of the last check: "Conferido em 25/12/2026" †. "Conferi agora" † renews only the day.
12. "65 a 116 m²", "2 a 4 quartos" and "a partir de R$ 596.000,00" are calculated from the floor plans and never typed [B]. One that is "Indisponível", or without a price, does not count for the lowest price. **When the list expired, the lowest price goes on,** with the mark of 16. When there are prices and every floor plan is "Indisponível", the place of the lowest price says "Nenhuma planta disponível" †.

### Price list

13. **A price list is of the whole development:** first day, last day (optional), and for each floor plan the price, the down payment ("Entrada") and the monthly installment ("Parcela") [B]. Only the first day and one price are required. It is saved whole or not at all. The down payment is never above the price (422). With a list, the screen says "Valores cadastrados nesta conta. Confirme com a construtora antes de oferecer. O saldo pode ser corrigido até a entrega." † **[confirmar]**
14. **"Nova tabela"** † starts with the values of the last one, to be changed. It never erases the previous one.
15. **Which one is in force:** the last one that already started, by calendar days in `America/Sao_Paulo`. One with a future day waits, and the screen says "Nova tabela a partir de 01/02/2027." † Two with the same first day are refused (422).
16. **After its last day, a price list does not disappear:** the prices stay with "Tabela vencida em 31/01/2027. Confirme com a construtora." † on the development, the list and the deal being created. The earlier list does not come back. A floor plan that the new list left without a price shows "Preço não informado", never the old one.
17. Without a last day there is no expiry, and the screen shows "Tabela de 01/01/2027" †, so that its age is always seen.
18. **"Corrigir tabela"** † fixes a typing mistake, or gives the price of a floor plan added after the list. It serves every list, the earlier ones too. The history keeps who, when, the old and the new values: they are not personal data. A wrong first day can be corrected, never to the day of another list. A list that did not start yet can be removed, but never one that had already started when a correction moved its first day: its prices prove what was offered. **Limit:** when a list is removed and an old page sends it again, the answer is 409 and nothing comes back. When only removed floor plans have a price in it, its days are still corrected, because their prices stay: only a list that would be left without any price is refused.
19. **Who changes:** whoever has `property:write`. In a deal, nobody changes the price list: the value agreed belongs to the deal.
20. Notice on Início, from 5 days before the last day and after it, only while there is no newer list and some floor plan is not "Indisponível": "A tabela do Residencial Inventado vence em 31/01/2027." † No e-mail. [R]

### Images

21. **Photos and perspectives of the development,** up to 40, and **images of each floor plan,** up to 5, with the preparation, the order, the cover, the captions, the signed addresses and the limits of space of P 36 and P 37. The same limit of the account covers properties and developments together. They use the same queue, one image at a time in the whole API.
22. The drawing of a floor plan is prepared with more quality, or without loss, because its measures have to be read (ADR 0002). One whose versions pass 6 MB together is made again with the quality of a photo, and fails if it still passes. Test: the text of a drawing in the 1920 px version. **The memory of the API is measured again, with these drawings, before `DEVELOPMENTS_ENABLED` is turned on** (`docs/ops/deploy.md`).
23. Beside the button: "Diga na legenda quando for perspectiva ou imagem ilustrativa." † and the warning of P 38. **[confirmar]**
24. Files (book, price list in PDF, specifications) are not in P7a. They are P7a4.

### List

25. "Empreendimentos" is a page inside Imóveis, paginated. A card shows cover, name, developer, neighborhood, works, delivery, area, bedrooms and lowest price. Filters: city, neighborhood, works, bedrooms, price range, and text over name and developer, in the URL and with the rule that keeps CPF and CNPJ out of it (P 23).
26. **Bedrooms and price have to match in the same floor plan:** with 3 bedrooms and up to R$ 600.000,00, a development whose 3-bedroom plan costs R$ 900.000,00 does not appear. "Indisponível" does not match. An expired list matches, with its mark.
27. An empty account sees what it is for and one button, "Cadastrar empreendimento" †.

### In the deal

28. A deal may be linked to a **development, and to one of its floor plans,** which may be chosen later. It is linked to a property or to a development, never to both (422). Linking is optional, and no existing deal changes.
29. **"Criar negócio"** on the floor plan, or searching inside the deal. It copies the title ("Residencial Inventado, 2 quartos com suíte"), development, floor plan, use and type, which the deal already has. The value is copied **only if it is empty and the price list is in force:** an expired price is shown with its mark, and the person types it. **Without a floor plan,** the title is only the name of the development, with its use and type, and a floor plan that was typed stays. **Whenever the floor plan changes, also to none,** the deal is copied again: the name copied from the floor plan it had goes, also when that one was already removed, and a text typed in its place stays. A name copied before the floor plan was renamed counts as typed. Nothing is copied from a removed development: the deal can only be unlinked from it, or linked to another one. The deal keeps 120 characters of the name of the development: a longer one is cut there.
30. **It is a copy.** A new price list, a new name or a removal never rewrites a deal, as in P 27. A closed deal stays locked. The deal shows "Na tabela atual: R$ 610.000,00." † when the price is not the one that it has.
31. The development shows its deals, only the ones the person may see. The others are not in any count either, also when removing it: "{N} negócios" is of the ones on the screen, and the refusal of 45 says only that there is a reservation. Closing one changes nothing in the development, not even the availability.
32. The developer is not added to the deal as a seller. Closing asks for what it asks today. The owners of P 20 are not recorded, because there are none.

## P7a2. The price list from a spreadsheet

The next slice after P7a. The developer sends the price list as a spreadsheet or a PDF. **Typing goes on as it is, always possible,** also after this slice. A PDF is still typed: each developer has a format of its own. Letters, so that the numbers of the criteria do not move.

a. **"Importar planilha"** † beside "Nova tabela", with the same permission (`property:write`), only when there is a floor plan. The person chooses the file, XLSX or CSV, and the sheet when there is more than one.
b. **The person connects.** Which row has the titles, and which column is the floor plan, the price, the down payment and the installment. The last two are optional. Then each row, or group of rows, to a floor plan of this development, or "Não usar" †. The screen may suggest by the same name, ignoring case and accents, and **a suggestion is marked as one and never confirmed by itself.** No floor plan is created here.
c. **A spreadsheet often has one row for each unit.** When several rows go to the same floor plan with different prices, the screen says how many and the lowest and the highest, and the person chooses the price: nothing is averaged or picked in silence. **No unit is stored,** nor its number.
d. **Everything is checked on the screen before saving,** in the form of "Nova tabela", already filled: first and last day, each floor plan with the row that the value came from, "Antes: R$ …", and the counts of what changed and of what has no price. Every value can be corrected there. **Nothing is stored before "Salvar tabela".**
e. **It is saved as a new price list,** by the same route and the same rules of 13 to 20, whole or not at all. It never corrects an existing one, and the first day is always typed or confirmed by the person, never taken from the file alone.
f. **What is not understood is said, never guessed:** a cell without a number, a down payment above the price, a formula without a result, or a value that could be read in two ways ("1.234" or "1,234") and was not settled by the question below, shows its row and stays empty until the person fills it.
g. **The file is not kept,** and neither are its other columns, which may have names of buyers: they do not reach the history, the audit nor the log. A file above the limit, with a password, with macros or that is not what its name says is refused, and says why.
h. **Checks:** a spreadsheet with one row for each floor plan, one for each unit, titles in the third row, merged cells, two sheets, amounts as text and as numbers, and an empty one. Leaving in the middle stores nothing. The same file twice gives two lists only if the person saves twice, and two with the same first day are refused (15).

**How it is read,** with `security-qa`: in the browser of the person, without a library and without a new route. Nothing of the file goes to the API; "Salvar tabela" is the route of 13, which has no field for a name or a unit.

- **By what is inside,** and the extension has to agree: XLSX, or CSV in UTF-8 or Windows-1252, separated by semicolon, tab or comma. Refused, with the reason: the old Excel and a password, macros, and anything else.
- **Limits, counted while reading,** never by the size that the file declares: 5 MB; 2,000 parts; 20 MB unpacked in one part and 40 MB in all; 50 sheets; 5,000 rows and 100 columns with something written; 500 characters of a cell; 10 seconds. Only the workbook, its links, the shared texts and the chosen sheet are opened. An XML with a document type is refused before it is read.
- **It lives only in the memory of the sheet,** and leaves with it, when the page is left, and in the still copy of the page. After the columns are connected, only those stay, for who goes back from the prices, and the file itself, to read the columns again. The form gets values and numbers of rows, no text of the file. Messages say the row and the problem, never what is written in the cell nor the name of the file.
- **"596.000" as text** is 596 thousand or 596 with three decimals. The person says which once for each spreadsheet, and nothing is guessed. The answer is about that separator: when the same spreadsheet also has "596,000", those stay empty and are pointed out.
- **More than two decimals:** a number of the spreadsheet is rounded to the cent, half up, as Excel shows it, and the row says so. A text is refused.
- **Limits accepted:** a CSV separated by commas whose amounts have cents without quotes breaks them into two columns, and the person sees it in the first rows. The format of a cell is not read, so a date stored as a number looks like an amount (46388 is R$ 46.388,00), and so does a percentage of 100% or more; below 1, a number is refused: "Antes: R$ …" and the check of the person are the defense. The result of a formula is the one that the file keeps, which may be old. The 10 seconds do not interrupt the XML reader of the browser, so a part close to 20 MB may freeze the tab for longer than that. A browser without `DecompressionStream` reads only CSV. More than 200 different texts in the column of the floor plan are refused, because it is the one of the unit.

Left for later: remembering how the columns of a developer were connected, and reading a PDF.

## P7a3. Adjusting by a percentage, and simulating installments

Only the screen: no migration, no new route and no new field in the API.

### Adjusting

51. **In "Nova tabela", when the last list has a price,** "Reajustar por percentual" † changes many prices at once. It is not in "Corrigir tabela", which fixes a mistake and would rewrite what was offered, nor in the import. Same permission as 13 (`property:write`).
52. **The percentage** goes up or, with a minus sign, down, as in "Reajustar" of a rental: up to four decimal places, up to 100%, a reduction below 100%, and never 0%.
53. **Rounding:** each amount alone, once, to the cent, half up, in whole cents and never in floating point. R$ 596.000,00 with 3% is R$ 613.880,00; R$ 100,50 with 0,5% is R$ 101,0025, saved as R$ 101,00; R$ 1,00 with 0,5% is R$ 1,01.
54. **Which floor plans:** all the ones with a price start chosen, and the person takes out or puts back any of them. One without a price never gets one. Only the price changes, unless the person also asks for the down payment and the installment. [M]
55. **Before and after of each chosen floor plan, side by side, before applying.** "Before" is what is in the form now, so a second percentage counts over the first. After applying, no floor plan stays chosen, so that a second press does not adjust twice.
56. **Applying only fills the form. Nothing is stored before "Salvar tabela",** which is the route of 13 with its version (409), its rules and what it says after a lost answer. The first day is still typed. Every price can still be corrected by hand. An adjusted price is a calculation of the broker, while 13 and the message of WhatsApp say that the prices are of the developer: so the screen asks to check them with its price list before saving. **[confirmar]**
57. **"Desfazer reajuste" †** gives back the values from before the last one applied, except where the person typed another value since. **After "Recarregar" of a conflict every adjustment is taken back,** because its base may have changed: each adjusted price, down payment and installment takes the value of now, and what was typed by hand, before or after adjusting, stays. When a value was taken back, the screen says "A tabela mudou e o reajuste foi desfeito. Confira os preços antes de aplicar de novo." †; when all of them had been typed over, it says nothing. The percentage is still there, and only the floor plans whose price was taken back are ticked, so nothing is adjusted twice: one that somebody else added meanwhile comes unticked. Once saved, the earlier list is still there, as in 14.

### Simulating

58. **"Simular parcelas" †, for one floor plan with a price, for whoever sees the development.** It starts from the price, the down payment and the installment of the price list. The person may change the last two and says how many installments there are, from 1 to 600. The price is not changed there.
59. **The balance is what the price leaves after the down payment and the installments.** Without an amount for the installment, what is left after the down payment is divided by them, and the last one takes the cents that remain: R$ 100,00 in 3 is two of R$ 33,33 and one of R$ 33,34. Down payment, installments and balance always add up to the price. What does not fit in the price is refused.
60. **No interest, no index and no date,** because the price list has none, and nothing about financing nor approval of credit. The screen says that it is a simulation, that the price list of the developer is what counts, and, when the list is not in force any more, that too. **[confirmar]**
61. **It lives only on that screen:** nothing goes to the API, the address, the deal, the history nor a message, and closing it forgets everything. No name of a buyer is asked for.

Tests: the numbers of 53 and 59; one installment; the most there may be; who only reads simulates and does not adjust; 100 floor plans; 320, 360 and 1280 px, by keyboard, with axe, and with the text at 200%.

## P7a4. Files

What the developer sent: the book, the price list in PDF, the specifications ("memorial descritivo"). Under `DEVELOPMENTS_ENABLED`, with no variable of its own: off, its routes answer 404 as the others. It reuses what a file of a property has.

62. **"Arquivos" †, in the page of the development, after "Imagens".** Each file has a kind: "Book" †, "Tabela de preços" †, "Memorial descritivo" † or "Outro" †. PDF, JPG, PNG or WebP, up to 20 MB, checked by its content and not by its name. Newest first, with the name, the size and the day it was sent, so the age of a price list is seen.
63. **Who:** whoever sees the development lists, previews and opens (`property:read`); whoever changes it sends and removes (`property:write`), also a file that a colleague sent, as with an image. `customer:document` is not asked for: these files have nobody's data. [M]
64. **No data of a customer.** Before the button: "Só material da construtora. Proposta, contrato e documento de cliente ficam no cadastro dele ou no negócio." † and "Se enviou um por engano, remova aqui: apagar o cliente não apaga este arquivo." † **Limit:** nobody reads the file to check, so anonymizing, exporting and joining customers do not look there. **One sent by mistake** is removed here, by hand, as in 67. In a development that was already removed: restore it, remove the file, and remove the development again.
65. **A price list in PDF changes no price.** Before the button too: "A tabela em PDF não muda os preços daqui: eles ficam em Plantas e preços." †
66. **Opening** gives a signed address that lasts 2 minutes, in a new tab. Opening, preview, sending and removing go to the audit, "Arquivo de empreendimento" †, with the kind and the id of the development, never the name of the file. They count in the same limits as the ones of the other files: 60 openings and 300 previews in an hour.
67. **Removing** asks first and erases for good, from the storage too: there is no restore. Nothing is edited: whoever chose the wrong kind sends it again.
68. **Removing the development** takes its files out of sight, and restoring brings them back, as in 45. A removed one takes no file (409). **It also keeps its files in the storage,** so the question of the removal says: "Se algum arquivo tem dados de cliente, remova o arquivo antes: apagar o cliente não o apaga." † After it, the path is the one of 64.
69. **Space:** at most 50 files per development, also when two arrive together, and the limits of every other file: 200 in a day per person, 1,000 per account, and none while the disk of the server has less than 20% free. As the files of properties, they are outside the 10 GB of photos of the account. [M]
70. **Nothing that nobody points to stays:** the hourly cleanup of the files of properties takes them too, also in an account that has a development and no property. Closing the account erases them with everything else.
71. **Backup.** Complete return: the files are as they are now, and an erased one does not come back. Simple return: one sent after the copy is lost, and one erased after it may be back, and the guide says to remove it.
72. **Departure of a broker:** nothing to do. Developments are only in individual accounts, and none leaves with a broker.

**Out of it:** sending a file to a buyer, a link to share, reading prices from the PDF, and files of a floor plan or of a unit.

Tests: another account gets 404 in the list, the opening, the preview and the removal, and so does a file asked through another development; who only reads opens and does not send; two sent together with 49 there, one stays; the file that is refused leaves nothing in the storage; the cleanup without any property; both returns; 320, 360 and 1280 px, by keyboard, with axe, and with the text at 200%.

## P7b. Units and reservations

Only with `DEVELOPMENT_UNITS_ENABLED` on, which counts only beside `PROPERTIES_ENABLED` and `DEVELOPMENTS_ENABLED`. Off, nothing of it shows and its routes answer 404; a deal that already has a unit keeps it, and what erases, exports and comes back goes on as below.

**The name of the customer never appears** in a 409, on Início, in the history of the unit, in the audit nor in the refusal to remove. Who may see the deal opens it from there.

### Units

33. **Only the units that the broker is working on,** typed one by one: block or tower (optional), number, floor (optional), floor plan, and a price of its own (optional). Without it, the price is the one of the floor plan. Block and number are unique in the development. The page always says "A situação oficial é a da construtora." †
34. **Situation:** "Disponível", "Reservada" or "Vendida". "Disponível" shows the day of the last check, as in 11. "Reservada" only exists with a reservation, and nobody chooses it by hand. "Vendida" is for a unit sold by anybody, and may be undone by hand. The history keeps who and when.
35. A unit may be linked to the deal, with its floor plan. **The number of the unit is not copied to the title,** because the title is read where the customer is no longer known (41).

### Reservations

36. A reservation is of **one unit and one open deal,** and through the deal it has the customer: there is no name, telephone nor free text in it. A deal has one at a time. It says what the developer confirmed: the screen warns "Isto não reserva na construtora. Registre aqui depois que ela confirmar." †
37. **The end is required:** day and time, in the future, in `America/Sao_Paulo`, with no suggested term, because each developer has its own [L]. "Renovar" † gives a new end, and the history keeps both.
38. **Two at the same time:** the database accepts one open reservation per unit. The second person gets 409, "Esta unidade acabou de ser reservada." †, with nothing written and the current situation on the screen. Test: 20 simultaneous requests give one reservation and 19 refusals. Other interested deals may stay linked to the unit, without a queue and without an order. Before the registration of the development is typed, the reservation asks for one more confirmation (7) **[confirmar]**.
39. **At the end, nothing is released in silence** [R, Q2]. The unit shows "Reserva vencida" † and asks for "Renovar", "Liberar" or "Vendida". Meanwhile it does not block: a new reservation for another deal is accepted and closes the expired one in the same write. No routine is needed, because expired is read from the time.
    - The same happens when the deal was lost, removed or left without that unit: "O negócio desta reserva não está mais aberto." †
    - **When the deal was closed, it does block,** also after the end: its customer bought the unit, and nobody marked it yet. A new reservation is refused (409), "O negócio desta reserva foi fechado. Marque a unidade como vendida ou libere a reserva antes." †
    - Notice on Início from 24 hours before the end, and after it until somebody answers. No e-mail.
40. **Selling.** Closing the deal does not change the unit: the page offers "Marcar como vendida" †, as in P 30. It closes the reservation of that deal. With a reservation in force for another deal, it is refused (409) until that one is released. Closing a deal whose unit is reserved for another one warns and does not block, because it records what already happened. The warning does not say whose it is.

**Who may do what:** seeing units asks for `property:read`; registering, correcting, checking and selling, `property:write`; removing and restoring, as a development; reserving, renewing and releasing, `property:write` and `customer:write`, with a deal that the person sees. Releasing one of a deal that the person does not see is refused (409), "Esta reserva é de um negócio que você não vê. Só quem vê o negócio pode liberar." † When the deal was removed or erased, whoever may reserve releases. The reservation shows its deal only to who may see it, and to the others only that it exists and until when.

**Out of P7b: a second buyer in the reservation.** The deal already takes several buyers, but the unit has no buyer of its own, and what to do when only one of two asks to be erased is for the lawyer (41) **[confirmar]**. Nothing about it is built.

**Not reachable today:** developments are only in individual accounts, so no other person of an agency sees a unit, no broker leaves with one and no request of T5 finds one. The code asks who sees the deal all the same, and opening developments to agencies has to look at it again.

## What erases, exports, joins and comes back

41. **Anonymizing a customer.** No field asks for personal data. Free text may name somebody, and anonymizing does not look there: the screen of the notes says not to write about customers. **Limits:** the title of a deal stays when its customer is anonymized, and the description goes; so the screen asks for the number of the unit in the description, never in the title nor in the name of a floor plan. The private notes of a removed development stay in the database, until somebody restores it, corrects them and removes it again. A person who asks to leave the name of a developer is served by renaming the developer, which also changes the removed developments; the copies in the deals are corrected by hand. So nothing in P7a changes. **In P7b, these are conditions, written in ADR 0004 before the code:** the number of a unit leads to its buyer through the registry office.
    - **The deal leaves every reservation, open or closed, and the whole history of the unit,** in the same transaction and under the same condition that erases the deal today. The unit leaves the deal. The unit, its situation and the dates stay.
    - **With another buyer in the deal, the unit stays.** It is a limit, written here. **[confirmar]** While a closed deal is kept for 5 years, its unit is kept with it.
    - **The audit never leads from a deal to a unit,** because it is not erased: the line of a deal says only that its unit or reservation changed, with no id of either, and the lines of a unit and of a reservation never have the id of the deal. To review again before the first real customer. **[confirmar]**
    - **The preview brings the ids of the units and reservations that leave, and the request sends the ones that the screen showed.** Anything else to erase answers 409 and erases nothing, as with authorizations and properties.
42. **Request to erase (T5):** the same path, on its own day, with what exists on that day. The preview says which unit leaves, and that it may change until then.
43. **Exporting a customer** adds to each deal the development, the developer, the floor plan and, in P7b, the unit and every reservation of that deal, closed ones too, with their dates. Never the private notes, of the development nor of anything else here, and never another customer interested in the same unit: a reservation whose place another deal took is exported as released.
44. **Joining two customers** moves nothing here, because no table has the id of a customer. The reservation follows the deal. A test proves both.
45. **Removing a development** is a soft delete, with "Empreendimentos removidos" † and restore. Its floor plans, price lists, images and files leave and return with it. The deals keep the copied text and lose the link while it is removed. With a reservation in force it is refused (409), without saying whose. One that ended is closed with it, and the history of its unit says that it was released, and by whom. While the deal of a reservation was closed and nobody answered it, also after its end, neither the unit nor the development is removed (409), because after restoring it the unit would say "Disponível": "O negócio de uma unidade deste empreendimento foi fechado. Marque a unidade como vendida ou libere a reserva antes de remover." †, and for the unit, the text of 39. **Removing a floor plan is not undone:** it leaves the development and the price list in force, and also the one that waits; its images are erased as in 46. No price is erased: a list that started while it existed goes on showing its name and price once it is an earlier one. The deals keep the copied text and lose the link. **Known limit:** the name of a removed floor plan can no longer be corrected, and stays in the history and in the earlier lists. To take the name of a person out of it, rename it before removing it. In P7b, the floor plan of a unit is not changed while an open deal has the unit (409): "Um negócio aberto está com esta unidade. Tire a unidade do negócio antes de trocar a planta." † With the deal lost or closed it is changed, and a deal opened again after that keeps the old floor plan until somebody chooses again. A unit in a deal may be removed and restored as a development, and a floor plan with a unit is not removed (409).
46. A photo removed is erased for good, as in P 37. Every new table with images enters the cleanup of files that no row points to.
47. **Coming back from a backup.** The migration only adds. The new tables enter `grants.sql`, `restore-keep.sql` and its rehearsal: what was removed after the backup stays removed, erased images do not return, and the unit of a customer anonymized after the backup leaves again.
    - **Complete return** (`docs/ops/restore-after-changes.md`, with the current database read): price lists and prices stay as they are today, not as in the backup. In P7b, so do reservations and the situation of the units, and the unit of whoever was anonymized also leaves the old reservations and the old history that the backup brings.
    - **Simple return** (`docs/ops/backup.md`): what was recorded after the backup is lost, and the guide says to check price lists, and in P7b reservations, with the developer before offering.
    - The rehearsal proves both: an old price never comes back as the one in force after a complete return.
48. Free text never goes to the audit, the outbox, a log, a database error or a URL. "Auditoria" gains the names Empreendimento, Planta, Tabela de preços, Unidade and Reserva, with no id that leads from a deal to a unit (41).
49. Developments stay out of the chat and of the MCP, their ids included, as properties do.

## Quality

50. Screens at 320, 360, 768, 1024 and 1280 px, by keyboard and with axe, with loading, empty and error states. The price list is typed by keyboard alone, floor plan by floor plan, also at 320 px.

**Tests with numbers:**

- Floor plans of 65 m² (R$ 596.000,00), 116 m² (R$ 1.050.000,00) and 48 m² (R$ 540.000,00, "Indisponível"): "a partir de R$ 596.000,00" and "48 a 116 m²".
- A price list from 01/01/2027 to 31/01/2027 is in force all day on 31 January and expired on 1 February. With another one from 01/02/2027, there is never a day without one nor with two.
- A deal created on 31 January at R$ 596.000,00 keeps it after the list of 1 February says R$ 610.000,00. One created on 1 February from an expired list has the value empty.
- A down payment of R$ 600.000,00 for a price of R$ 596.000,00: 422.
- A reservation until 14:00: in force at 13:59:59, expired at 14:00:00, renewed at 14:10, and refused to another deal after the renewal.
- An expired reservation taken by two other deals at the same instant: one wins, and the other gets 409.
- A customer alone in a deal with one open and two closed reservations, anonymized: no unit, reservation nor line of history points to that deal. With a second buyer in it, they stay.
- A reservation made in another tab after the preview: anonymizing answers 409 and erases nothing.
- Selling, releasing, renewing and taking an expired reservation at the same time as anonymizing, 20 times each round: no deadlock, and nothing left behind.
- A second open reservation of the same unit, or of the same deal, written straight in the table: refused by the database.
- A closed deal that is opened again has its reservation in force again. A lost one whose place another deal took does not.

## Left for later

In no fixed order: sending a file of a development to a buyer; typing many units at once, or the whole table of the building; reading the price list from a PDF; the installments one by one with their dates, intermediate payments, interest and indexes, and the simulation of financing; the fee agreed with the developer; a video; the developer with CNPJ; map; agencies (with P3); sharing with other brokers (P5) and publishing (P8 and the site); a text to send to the customer. The system does not talk to the developer, reserve there, receive a deposit or sign anything.

## For the backend

- `development_id` and `floor_plan_id` in `customers.deals`, empty and without a foreign key between schemas, checked by the port that P1c already has (`PropertyLock`). `unit_id` only in P7b. The database refuses a deal with a property and a development.
- **Locks,** after the ones of ADR 0004: developments, floor plans and units, by id, after properties. Reserving, selling, releasing and renewing hold the deal first and then the unit. The deal of an expired reservation, which another one is taking the place of, is only read, never held. Anonymizing holds its units in one `SELECT` ordered by id.
- Whether the deal of a reservation is still open is known only by `customers`. The port answers it by id, without a name, in the page of the unit and when somebody else reserves.
- The situation of a unit and which price list is in force are read from the dates, never stored, so a restore or a stopped routine cannot leave them wrong.
- Photos are of a property today. Whether the table of photos also serves developments, or each has its own, is decided before the code, with the anonymization test that looks at every table.

## For the legal review [confirmar]

What may be offered, proposed or reserved before the registration of the development (7); what the screen has to say beside price, down payment and installment (13), beside a simulation of installments (60), whether an adjusted price may be shown as one of the developer (56), and beside a perspective (23); the confirmation before reserving without the registration (7); the unit that stays when the deal has another buyer, and during the 5 years (41).

## Decisions of the product owner, 2026-12-25

1. **The floor plan and the price come first (P7a),** without following unit by unit. The units come in P7b, only the ones being negotiated.
2. **The end of a reservation is typed by the person** (P7b). Imobflix says one day before, and at the end asks whether it was renewed, released or sold. It never releases a unit by itself.
3. **The price list arrives as a PDF or a spreadsheet.** In P7a it is typed. Reading a spreadsheet is the slice after it (P7a2), always checked by the person before saving. A PDF comes later. How often the list changes was not said: its first and last day answer for it.
