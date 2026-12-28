# Download of the whole account

**Status, 2026-12-28: written with its code for customers and deals, reviewed, not compiled nor run yet.** Behind `ACCOUNT_EXPORT_ENABLED`, on by itself in production. `false` turns it off in a hurry.

Marks: **[B]** in the request. **[R]** our choice, the most conservative one, for Luan to confirm. **†** a text that waits for his reading. **[confirmar]** a legal doubt.

## Goal

The holder of an account takes their work with them in one file, to keep a copy or to leave, without asking the support.

## Delivery

This delivery goes end to end for **customers and deals**. Properties and finance enter as more sheets: each module gives its own columns and pages (`Sheet`, in `shared_kernel`), and `app` lists them in `account_sheets.rs`. Nothing else changes for them. Until the four are there, the screen says "clientes e negócios" and never "conta inteira".

## Out of scope

What criterion 17 names; importing the file back; sending it by e-mail; an export for a member who is not the holder; an agency (criterion 2); one that repeats by itself.

## Threats

One file has everything, so each line below is a criterion or a limit that is written down.

| Threat | Answer | Criteria |
|---|---|---|
| A stolen session | The password and the second step, to ask **and again** to open. 24 hours of wait after the password was recovered or the e-mail or phone changed. An e-mail at the request, before there is a file, also to the address that was changed in the last 7 days | 4, 5, 6, 14 |
| A member who is not the holder | Only the role of holder, read in the database in the transaction of each step and not only in the session. The screen does not show the row | 1, 3 |
| An account being closed or suspended | Its routes are closed. The request is not prepared, one in progress is thrown away, and a ready file is erased by the routine | 3, 11 |
| A customer erased, or with an open request to erase | They are not in the file, nor their name in a deal. If it happens after the file was read, the file no longer opens, and is erased also when nobody tries to open it | 18, 19, 20 |
| Data of another account | Each query has the account, taken from the request in the database and never from what the browser sends. The path of the file starts with the account | 3, 21 |
| Formulas inside texts | Any text that a spreadsheet would run gets an apostrophe, as in the spreadsheets of the panels | 22 |
| A link that leaks | There is no link. The file comes in the answer to who confirmed who they are, and nothing about it is in the address, in the e-mail or in the log | 13, 14, 15 |
| A huge account | Read 500 rows at a time, one file at a time in the whole API, at most 32 MB and 15 minutes. Past that it stops and says so | 8, 9, 10 |
| The file staying behind | 24 hours, then the routine erases it. The daily copy outside the server leaves it out. A file without its row is erased after 2 days | 11, 12 |

**Limits that stay:** who knows the password and has the second step passes, as in everything else. Once downloaded, the file is out of reach: the screen says to keep it safe. For who has no second step the password is the only lock, besides the wait and the e-mail **[R]**: asking everybody for the second step first is a question below.

## Criteria

### Who

1. Only the **holder** of the account [B]. For the others the row does not exist, and the API answers 403.
2. Only in an **individual account** [R]. In an agency the customers belong to brokers, and who may take them is another decision. The API answers 403.
3. The role, the person, the account open and the kind of the account are read again in the database: in the transaction of the request, before the file is read, before it is ready and in the transaction of the download.

### Asking

4. In Configurações → Segurança, below "Baixar meus dados". It asks for the current password and, for who uses it, the second step [B]. Wrong attempts count in the same limits as everywhere else.
5. Refused for 24 hours after the password was recovered or the e-mail or phone changed, by the same rule of "Baixar meus dados" (criterion 17 of `legal-and-own-account.md`), and says until when.
6. An e-mail of the security notices says that it was asked, when, and what to do if it was not the person. It goes also to the address changed in the last 7 days.
7. **One at a time for each account**, also with two requests at once: a second one is refused while the first is being prepared. **At most 2 a day for each account** [R], counted only when the request is taken. A new request ends the file of the one before.

### Preparing

8. In the background, by a routine that starts within a minute. One account at a time in the whole API. The person may leave the page.
9. 500 rows at a time, each reading short, so that nobody waits for it. The sheets are not one instant: something changed while they are read may be in one and not in the other. The file says when it was made.
10. An attempt that the API left in the middle, because it stopped or started again, is taken up 20 minutes later, and counts as one of the 3. More than 32 MB, or more than 15 minutes in one attempt, ends it. Too large says so, and the support answers it. Any other failure is tried 3 times and then says that it failed, without the reason. The cause goes to the log with the id of the request, never with a name.

### Keeping

11. The file is in the private storage of the product, inside the folder of the account, and lives for **24 hours** [R]. The routine erases it then, or within a minute if the account closes or is suspended, the person is no longer the holder, a customer is erased or asks to be (20), or the switch goes off. While it prepares the file of another account it erases nothing, which takes at most 15 minutes: until then the file is there and nobody can open it. The routine always runs, also with the switch off, so that nothing is forgotten.
12. The copy of each day to outside the server leaves these files out. The copy of the storage made by hand (`rustfs.tar`, in `backup.md`) has the ones of that moment, and is private. A file that a restored database no longer knows is erased by the cleanup 2 days after it was asked.

### Opening

13. Only who asked, signed in, with the account open, and with the password and the second step **again** [B]. The code that asked does not serve to open: each one serves once.
14. It comes in the answer of a POST, piece by piece, with `no-store`. There is never an address that opens it, nor its name, size or content in the log.
15. The name of the file is always `clientes-e-negocios-imobflix.zip`, without the person or the account.
16. It may be opened again while it lives, each time with the password. After that, "Este arquivo não existe mais." †

### What is in the file

17. One `.zip` with `clientes.csv`, `negocios.csv` and `LEIA-ME.txt`, which says when it was made, what is in it, what is masked and what is left out. **Files and photos stay out** [B], and the screen says so before the password. Out too, each one named in `LEIA-ME.txt`: properties, rentals and developments, finance, contracts, history, follow-ups, visits, proposals, checklists, the labels and the link of the contract of a deal, what each customer looks for, who referred them, templates of contracts, forms and site, dashboards and the conversations with the AI. What is of the person and not of the account, such as the profile, the sessions and the devices that get the reminders, is in "Baixar meus dados", and `LEIA-ME.txt` says so. A test of the module of customers has every table of it as in the file or left out, and a new one fails until somebody decides.
18. **Customers:** name, kind, WhatsApp, e-mail, CPF or CNPJ and RG **masked as in the screens**, with only the 2 last characters [B], issuer of the RG, birth date, marital status, profession, address, profiles, labels, first contact, source, legal basis, reference and notes. Out: removed, erased, merged into another, passed on to somebody, and **any with an open request to erase**, whatever it asks to erase [R], also one recorded in the agency from which the customer came with the broker.
19. **Deals:** of both funnels, "Venda" or "Aluguel" †, each with its own stage, so a rental that ended well reads "Alugado"; property, development, floor plan, use, type, value, commission, dates, reason of a loss, reference, description, and the names of buyers and sellers, or of tenants and landlords: the headings name both †. In a rental the value is the rent of a month, as the heading says, and "Comprou com outra pessoa" reads "Alugou com outra pessoa". The rental deals go also with `RENT_FUNNEL_ENABLED` off. In place of a customer who is out by criterion 18, "Cliente fora do arquivo" †, and the title of the property, the reference and the description of that deal go empty, because they may say who they are.
20. `LEIA-ME.txt` says **how many** customers were left out by a request to erase, never who. If somebody was erased, or asked to be, after the file started to be read, the download is refused, the file ends at once and the person asks for another. The routine looks for it too, so that such a file does not wait for the 24 hours in the storage. What the holder already downloaded is theirs to handle, and the screen says so.
21. Every reading has the account in its condition.
22. As the spreadsheets of the panels (`frontend/lib/formula/csv.ts`): `;` between cells, comma in the decimals, every text between quotes, and an apostrophe before a text that a spreadsheet would run (`=`, `+`, `-`, `@`, also the wide ones and after spaces, tab and line break). A Brazilian phone goes as (62) 98765-0001, which is not a formula.

### Record, copy, erasure and restoring

23. In the audit of the account: "Criou" when it was asked and "Consultou" at each download, of "Arquivo de clientes e negócios" †, with nothing about customers.
24. The table keeps who asked, the account, the state, the hours and the number of customers left out. Nothing of the content. It is not in "Baixar meus dados": it is of the account, and the audit has it.
25. Erasing an account erases its rows, and its file is gone since the closing. Restoring with `restore-after-changes.md` keeps the rows as they are now, with the file that is in the storage. Merging customers changes nothing. The holder never leaves the account, so there is no departure.

### Switch

26. With `ACCOUNT_EXPORT_ENABLED` off: the row is not on the screen, `/api/me` has no `account_export_enabled`, the three routes answer 404, nothing is prepared, and what was ready is erased. The table exists and stays empty.

## Texts †

The row, "Baixar clientes e negócios": "Um arquivo .zip com as planilhas de clientes e negócios desta conta. Fica pronto em alguns minutos e vale por 24 horas."

Before the password: "**Não inclui** imóveis, finanças, arquivos, fotos, histórico, follow-ups, visitas e propostas. O LEIA-ME.txt do arquivo tem a lista completa. CPF, CNPJ e RG vão com só os 2 últimos caracteres. Quem pediu para ser apagado também fica de fora." "O arquivo tem dados pessoais dos seus clientes. Guarde em um lugar seguro e apague quando não precisar mais."

| When | Text |
|---|---|
| Buttons | Pedir o arquivo · Baixar o arquivo · Pedir outro |
| Asked | Pedido feito. Avisamos no seu e-mail. |
| Being prepared | Estamos preparando o arquivo. Você pode sair desta página e voltar depois. |
| Ready | Pronto. Disponível até 25/12/2026 14:05. |
| Failed | Não foi possível preparar o arquivo. Peça outro. |
| Too large | Seus clientes e negócios não cabem em um arquivo só. Fale com o suporte. |
| Already one | Já estamos preparando um arquivo de clientes e negócios. |
| Third of the day | Esta conta já pediu 2 arquivos hoje. Tente de novo amanhã. |
| Gone | Este arquivo não existe mais. Peça outro. |
| Opened | Arquivo baixado. |
| No answer to the request | Não deu para confirmar se o pedido foi feito. Verifique sua conexão e toque em Cancelar para ver a situação antes de repetir. |
| No answer to the download | O arquivo não chegou. Tente de novo. |
| The hours of wait | Disponível a partir de 25/12/2026 14:05. Sua senha, e-mail ou celular mudou há pouco, e esperamos um dia para proteger os seus dados. |
| Somebody erased since | Um cliente foi apagado, ou pediu para ser, depois que este arquivo foi feito. Peça outro. |

The e-mail: subject "Alguém pediu um arquivo com os seus clientes e negócios no Imobflix"; "Um arquivo com os clientes e negócios da sua conta no Imobflix foi pedido em {when}. O arquivo só abre com a sua senha."; the same advice as in "Uma cópia dos seus dados foi baixada".

## To confirm with Luan

- CPF, CNPJ and RG masked (18). Whole, the file is worth more to who leaves, and much more to who steals it.
- Files and photos out (17).
- Agencies out (2).
- Properties and finance as more sheets, for the file to be of the whole account.
- The second step required to ask, for who does not use it yet. Here it is not.
- 24 hours and 2 a day (7, 11).
- **[confirmar]** whether the customer who asked to be erased may be left out of the holder's own copy, and whether the holder needs to accept anything before taking the data of their customers.
