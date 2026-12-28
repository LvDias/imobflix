# Legal texts and the person's own account

**Status, 2026-12-23: L1 and L2 may be built, in this order; L3 after them.** `security-qa` accepted the three with adjustments that are in the text. **L4 is accepted by `security-qa` as text; its code waits for Luan's OK and the legal reading.** The proposals follow the Maestro, and Luan may revisit. The final legal texts come from Luan and the legal review; this spec says what the product does with them.

Marks: **[M]** asked by the Maestro, Luan may revisit · **[R]** our recommendation · **[Qn]** question at the end · **[confirmar]** legal reading. Every term in days is **[confirmar]**.

## Words

- **Person:** who signs in. **Account:** the workspace, with customers, deals and finance. Deleting one is not deleting the other.
- **Texts:** Termos de uso and Política de privacidade. They have one version together, as today.

## Deliveries

| | What | Useful alone because | Depends on |
|---|---|---|---|
| **L1** | Links and notice in the public form | the visitor knows who gets the data | the final privacy policy |
| **L2** | New acceptance when the version changes | the texts can change after opening | nothing; needed before the final text replaces 0.1 for whoever already has an account |
| **L3** | "Baixar meus dados" | answers a request for access without work by hand | nothing |
| **L4** | "Excluir minha conta" | the person leaves without asking | L3, Luan's OK to erase and the legal reading |

**Until L3 and L4 exist,** requests come by e-mail and are answered with a written script in `docs/ops/`, which says how to check who is asking, what to send and what is kept. [R]

## L1. The public form

1. The suggested text of the authorization becomes: "Autorizo [seu nome ou imobiliária] a guardar os dados deste formulário, inclusive no sistema Imobflix, para falar comigo sobre imóveis por WhatsApp, telefone ou e-mail. Posso pedir a exclusão a qualquer momento por [seu contato]." **[confirmar]** Forms already saved keep their text; the screen of the form suggests the new one and never changes it alone.
2. Under the authorization, the generated code gains a fixed notice, which is not part of what is accepted: "Com o envio, também ficam guardados o endereço desta página e a campanha que trouxe você até ela." Apart from it, the link "Como o Imobflix trata os dados", to `/privacidade`. **[confirmar]**
3. The form gains an optional field, "Link da sua política de privacidade": only `https://`, up to 500 characters, shown as "Política de privacidade de {nome}". `{nome}` is the "Nome profissional" of the owner; without it, or in an agency, the text is only "Política de privacidade". **Never the name of the form,** which is internal. It is kept with the number of the text, as the address is (5): changing the profile changes nothing in a code already pasted. The name of the link is escaped as the other texts are.
4. The links open in a new tab, with `rel="noopener noreferrer"`, and tapping them never ticks the box.
5. **Codes already pasted on sites go on working.** The notice and the address of the policy belong to the numbered text of the form (`consent_version`, which the pasted code already sends): changing either creates a new number. **A form already saved does not gain the notice alone,** because the code on its site does not show it: its number goes on saying that there was none. Any new number has the current notice, and the screen can ask for one without changing anything else. When any lead of the last 30 days came from an older code or with an unknown number, the form's screen says: "Nos últimos 30 dias, chegaram envios de um código antigo. Copie e cole o novo no seu site. O formulário continua recebendo."
6. The proof keeps what that number showed. An unknown number never loses the lead: it enters without proof, and says so. Its legal basis is Procedimentos para contrato (`pre_contract`), not Consentimento: only to answer what the person asked, never for promotion **[confirmar]**. A customer who already existed keeps the basis they had. The value is declared by the page of the site, not proven. **This changes criterion 62 of Phase 2,** which refuses an unknown version with 422; the box unticked is still refused.

Tests: old and new codes; a policy with `http:`, `javascript:` and quotes in the address, refused or escaped; the link with "Nome profissional", without it and in an agency, and the internal name of the form nowhere in the code or in the answer; the proof of a lead does not change when the form changes; an unknown number creates a customer with `pre_contract`, and does not change the basis of one who already existed.

## L2. New acceptance

7. Each version has a number, a date, the full text and **what changed, in one to five lines**. A published version never changes, not even a comma. The previous ones stay readable, from a link on `/termos` and `/privacidade`.
8. A new version is of one of two kinds, chosen when it is published: **"asks for acceptance"** or **"only tells"** (a correction that changes no right or use). Which change is of which kind is **[confirmar]**.
9. **Asks for acceptance:** it is announced before it takes effect, with a date. From the announcement, whoever is signed in sees "Os Termos de uso e a Política de privacidade mudam em {data}", with one button, "Ver o que mudou". Accepting is on that page, with the box. The advance is **[confirmar]**; proposal, 15 days. An e-mail goes once to each person, without promotional content, with the links of the texts of that version: until the day, `/termos` shows the one still in force.
10. **From that date,** whoever did not accept lands on a page with what changed, the links and "Li e aceito", unticked. Without accepting, nothing of the account opens. What still works is the list of 11: on screen, the texts, the whole of Configurações → Segurança and "Sair". [R]
11. The server decides, not the screen. **Every signed-in route answers 403 `terms_outdated`, except an exact list,** checked by the test that goes over every route, so a new route starts closed. The list: reading the texts and accepting; `/me`, with only what these screens need, renewing and signing out; activity and sessions; password; second step; correcting e-mail and phone; withdrawing the marketing consent; downloading and deleting one's own data; answering what a customer asked for, and leaving an agency (both below). The check comes after the 401 and before the account; the chat stops too.
    - **An open form does not stop.** It stays, says "Nada foi salvo. Os Termos de uso mudaram. Aceite a versão nova e salve de novo.", and the acceptance opens in another tab. The refused save sends nothing again by itself, also when the other tab says that the person accepted; the click sends the same account and the same version of the record as before. A password typed is cleared.
    - With nothing typed, any new reading or change of page goes to the acceptance. With something typed, a reading that the page does by itself only shows the notice "Os Termos de uso mudaram. Aceite a versão nova para salvar."; the page only changes when the person clicks. The server goes on refusing, so nothing new of the account shows. While the notice shows, the page stops reading by itself; what it had already read stays, and nothing typed is sent.
    - If the account or the person changed, the session ended, or a customer was erased in another tab, the page does as today, also with something typed.
    - A sign-up started before the date and finished after it: the text the person saw counts, and they are asked when they sign in.
    - **Whoever has to answer a request from a customer answers it without accepting:** the broker who brought the customer contests an erasure, and who left an agency answers what it passed on, each with the rules of always. They read only the requests that wait for them, with the name of the customer, in every account of theirs that is not suspended and in every agency they left: no phone, document, record, deal, property or list of customers. Changing the active account opens too, because contesting is in that account, and it answers only the id. The test has this list written in full, and the whole answer.
    - Whoever refuses still has customers who may ask for access or erasure: the script by e-mail covers it **[confirmar]**.
    - **Whoever does not want to accept can leave an agency without accepting [to confirm: legal review]:**
      - **11.1** Only while departures are on (`DEPARTURES_ENABLED`). With them off, nothing below shows or opens.
      - **11.2** Four routes open, written in full in the test that goes over every route: the preview of the own departure, its list of customers, what goes and stays of one of them (names of fields and of files, never a value), and leaving. No other route opens.
      - **11.3** Leaving asks for what it always asked: the preview that was read, the current password and, with 2FA on, a code. The limits, the refusals and what goes, waits and stays are the same.
      - **11.4** Removing somebody stays closed, and so does the preview of somebody else's departure: 403 `terms_outdated`, also with the own id written out. Nothing changes and no code is spent.
      - **11.5** `/me` says which agencies the person may leave, only the id and the name: not the ones they own, nor a suspended one. It also gives the name of their own individual account, which the page needs to say where the customers go. Both only from the date, and only with an agency to leave.
      - **11.6** The page of the terms offers it under "Se você não quiser aceitar", one button for each agency. It changes the active account first, because the departure is always of the active one.
      - **11.7** The page before confirming is the one of Membros, whole. It says that creating an individual account waits for the acceptance.
      - **11.8** Afterwards the person is on the page of the terms, still closed. What waits for them does not expire sooner. To read their departure they accept; what a customer asks is answered without accepting, as above.
      - **11.9** Leaving is not accepting: no acceptance is recorded.
12. Every person accepts for themselves, assistants included. Nobody accepts for another, and one person's refusal does not stop the colleagues. If the owner does not accept, the others go on **[confirmar]**.
13. **Nothing stops for third parties while somebody does not accept:** public forms receive, invitations hold and daily e-mails go out. Not accepting erases nothing by itself. The terms of a request from a customer go on, and whoever has to answer it sees it and answers it without accepting.
14. Each acceptance is a row, never changed or erased while the person exists: person, version, date and time. Accepting carries the version the page showed; another one is 409 and accepts nothing. The API may only read and insert in this table. The acceptances of 0.1 enter it with their original date. The person sees theirs in Configurações → Segurança. No IP is kept, unless the legal answer about the security record says so **[confirmar]**.
15. "Only tells" shows the notice once, with "Entendi", and stops nothing.
16. The texts of the chat with Claude and the rule of the agency have their own acceptance and version. This one does not replace them, and the marketing consent is never part of it.

Tests: coming back to the tab with and without something typed; a customer erased in another tab with the notice on screen, and the name goes away; the session ended with the notice on screen; accepting in another tab with a form open, nothing sent until the click, and the same with the account changed before the click; a person on 0.1 before, on and after the date (America/Sao_Paulo); two versions announced before the person comes back (accepts only the last); a tab open at the turn; accepting twice at the same time records one; each route of the account refused, through the test that goes over every route; an invited person accepts the current version at sign-up and is not asked again.

## L3. "Baixar meus dados"

17. In Configurações → Segurança, for every role. It asks for the current password and, with 2FA on, a code. One `.zip`, with a page to read and the same data in JSON, made on request and **never stored**, never sent by e-mail. At most 3 per person per day, counted only when the file goes out. [R]
    - It is refused for 24 hours after the password was recovered or the e-mail or phone changed, and says why, unless 2FA was already on when that change was made. Turned off and on again counts as turned on now.
    - POST, only on the web, answer `no-store`, nothing in the address, name of the file without the person's name, content never in a log. The photo and the card go inside it, never as links.
18. **What it has, about the person only:** registration, complete profile (with CPF or CNPJ, bank details and Pix, photo and CRECI card), accounts and role in each, acceptances of the texts and of the agency rule, marketing consent, whether the morning e-mail is on, contact changes in progress, active sessions and which of them get the reminders with the site closed, the security record, the check of their CRECI, with every decision, its reason and each time our team opened the card, never who did it, the dashboards the person arranged, with the titles and formulas they wrote, and what the person did in the catalogue between brokers (criterion 39 of `catalogue.md`).
19. **What it never has:** password, second step secrets, recovery codes, tokens; customers, deals and finance of the account; name or data of any colleague; anything of an account the person already left, besides its name, the dates and the dashboards the person arranged there, while they exist (60 days). **Conversations with the AI do not go,** because they have data of customers; the screen says so and that the person reads them there **[confirmar]**. The acceptance of the text of the chat does not go either **[confirmar]**. Nor the previous e-mail kept for 7 days: whoever took the account would learn where the notice goes **[confirmar]**.
    - Later, if a route to rename an account ever exists: the name of an account already left is the one of the day the person left.
20. The copy is recorded in the security record of the person, and an e-mail says that it was made, as with a changed password; it goes also to the previous address changed in the last 7 days. It is not in the audit of any account.
21. **The data of the account** (customers, deals, files and finance) are not in this file: a customer is exported one by one, as today. A copy of the whole account is **out of this spec** and, until it exists, is answered by the script. **[Q2]** Its own spec is `account-export.md`, with the customers and the deals first.

Tests: the file of a member of two accounts, opened and searched for a colleague, a customer and each secret; a new column of the person's tables without a decision fails, as in the privacy of customers; the 4th file of the day; a password recovered 23 and 25 hours before, with and without 2FA; the file name, the headers and the log; a wrong password counts in today's limit.

## L4. "Excluir minha conta"

22. In Configurações → Segurança. **The page only exists while the erasure is on** (27). It says, before anything, what is erased, what is kept and why, and when. It offers "Baixar meus dados". It asks for the password and the 2FA code. The request is refused for 7 days after the password was recovered or the e-mail or phone changed, with or without 2FA, and says from when it can be made. It is never a pre-ticked option or a link in an e-mail.
23. **What happens depends on who asks:**
    - **Member, not owner:** loses the access at once, but only leaves the accounts of other people at the end of the wait, so that undoing gives them back. Meanwhile, in the accounts of other people:
      - Owner and admins read "Sem acesso" in Membros, without the reason, and can remove the person as today. The state is sent only to owner and admins; the answer to a colleague has no field about it. Colleagues see the name as always. Any other reason in the future uses the same words. Known limit: owner and admins can deduce the reason, and need to know in order to pass the customers on.
      - Nothing new can be assigned to the person, who is not among the options. Assigning anyway, from an old page, is refused with a neutral message: "Esta pessoa não pode receber agora. Escolha outra." What is already theirs stays theirs, in everybody's sight as today.
      - The person gets no e-mail from these accounts. Undoing puts them back among the options, without a notice to anybody.
      - In an agency, the departure is that of `accounts-and-team.md` (T6): it comes first, by its own page; until then, 409 with the list of agencies. Next to the list: "Sair da imobiliária não tem volta, mesmo que você mantenha a conta."
    - **Owner of an individual account:** the same 409 while the person is still in an agency. The account goes too, with its customers, deals, files, finance and forms. The other members are told by e-mail and lose access when the wait begins.
    - **Owner of an agency:** refused (409), with the way to ask by e-mail. Closing an agency involves the customers of its brokers and needs a spec of its own.
24. **There is a wait before erasing.** Proposal, 30 days **[confirmar, Q1]**. On the request: every session ends, nobody opens the account, public forms answer as nonexistent, pending invitations are cancelled, and e-mails and routines of the account stop. An e-mail says the date and how to undo.
25. **Undoing** is signing in within the wait, with the password and 2FA, and choosing "Manter minha conta". Everything returns, also the accounts of other people the person took part in, if nobody removed them meanwhile. What does not return: the sessions, the cancelled invitations and the members of the person's own account, who are invited again. Signing in alone undoes nothing.
    - The wait is the defense against somebody who broke in and asked for the erasure. Recovering the password works during it. The e-mail of 24 goes at once, also to an address or phone changed in the last 7 days, and never has a button that erases.
    - A session opened in the wait only sees: keep the account, download the data, sign out.
    - Undoing and erasing lock the same row; once the erasure began, undoing answers 409.
26. **After the wait, everything is erased in one routine that can be repeated,** until nothing is left: first the rows, then the objects, and a cleanup of what remained. It includes conversations and attachments of the AI, notices, the outbox, uploads in progress, copies made, the previous e-mails of the person (`auth.previous_emails`) and the whole folder of the account in the storage. An interrupted run goes on from where it stopped, and nothing of the account shows meanwhile. The e-mail, the phone and the CPF or CNPJ are free for a new registration only after it ends.
    - **The API never gains permission to delete the audit** nor the other records it cannot erase today (acceptances of the agency rule and of the texts, facts of holds). A function of the owner of the tables erases one account: the API may only execute it, and the function itself checks, in the database, that the account has a request, that the wait is over and that it was not undone.
27. **The erasure starts turned off by configuration,** until Luan's OK and the legal reading. Until then the page does not exist, and the request goes by e-mail and the script. Turned off later, nobody new can ask, and who already asked reads that it is late and can still undo. Turning it on never erases old requests at once: each gets a new notice, with 7 days.
28. **What stays, each item [confirmar], and each one with its term said on the page:**
    - customers in a deal closed less than 5 years ago: only what the anonymization of today would refuse to erase, encrypted with a key apart, without any route, with a script to answer who asks and a routine of its own, turned on, that erases at the end of the 5 years. **Who answers for these data after the account ends is not decided;** it may be enough for the owner to download them before;
    - a record of the erasure: date, version of the texts accepted and an id, without name, e-mail or document. It is the only thing left of the audit;
    - the access records that the law may ask to keep for 6 months (Marco Civil, art. 15), as decided for the security record;
    - the backups, until they are erased by their own term. The ids of the accounts and people erased are also kept with the backups, outside the database, without names, and the restore guide reads that list before the site opens;
    - what is outside the database: the e-mail provider, WhatsApp, Anthropic and the log of the server.
29. **In accounts of other people,** what the person did stays, because it belongs to that account. The name as author becomes "Pessoa removida" **[confirmar]**, except in the proof of the agency rule accepted.
30. **Customers waiting for the person** after leaving an agency (criterion 52 there): the page says how many, waiting or held, never arrive, and asks for it apart. They follow the end of that wait, and the agency learns nothing.
31. A request of a customer to be erased cannot wait for this. With one still open in the account, "Excluir minha conta" is refused (409) with the list, until it is applied. During the wait, a new one is answered by the script.
32. The support never erases on the word of who writes or who calls: the request comes from the registered e-mail, **and** we call a number that we already had before it (`docs/ops/two-factor-reset.md`, step 1). A document is neither asked for nor accepted as proof. **Whoever lost both the e-mail and the phone gets no exception, and waiting does not replace the confirmation:** nothing is erased, changed or handed over until the rule for this case is confirmed **[confirmar]**.

Tests: member, owner with and without members, person with an individual account and an agency, owner of an agency (refused); a request on day 6 and on day 8 after the password was recovered; the list of members read by owner, admin and colleague, field by field, with somebody in the wait, and the assignment refused to the three; undoing on the last day and the day after, and at the same instant as the erasure; with the role of the API, a direct DELETE in the audit is refused, and the function refuses an account without a request, in the middle of the wait and undone; turned off and on again with an old request; still in an agency; an open request of a customer; the routine stopped in the middle and repeated; a lead sent during the wait; the same CPF registered during the wait (refused with the same answer as a used one) and after it; a search for the person's name, e-mail, CPF and files in every table and in the storage at the end; a new table without a decision fails; restoring a backup erases again who had been erased.

## Out of scope

The legal texts themselves; closing or transferring an agency; the copy of the whole account; choosing cookies (only the necessary ones exist); cleaning expired invitations and unfinished sign-ups, which is a small task of its own.

## For the legal review [confirmar]

1. Which changes ask for a new acceptance, with how many days in advance, and whether blocking who does not accept is right (8 to 10).
2. Whether the owner's refusal must stop the account (12).
3. The wait before erasing and what stays (24, 28, 29).
4. Whether Procedimentos para contrato is the right basis for a lead without proof (6), whether the two texts of the form are enough, and whether the visitor needs the name of who operates Imobflix (1, 2).
5. The term to answer a request, and how to check who is asking (32).
6. Who answers for the customers of closed deals after the account ends, and whether the download by the owner is enough (28).
7. Whoever refuses the texts and still has requests of customers to answer (11).
8. Leaving the conversations with the AI out of the person's copy (19).

## Questions for Luan

1. **After somebody asks to delete the account, for how many days can they change their mind?** *Recommendation:* 30.
2. **Should the owner be able to download the whole account at once** (customers, deals, files and finance)? *Recommendation:* yes, in a later delivery; by e-mail until then.
3. **Who signs the texts:** you as a person or a company, and which e-mail answers requests about data? Without it the final text cannot be published.
