# New terms (`/novos-termos`)

Criteria 9 to 15 of `../legal-and-own-account.md`. API: `GET /api/me` (`pending_terms`, `terms_notice`), `GET` and `POST /api/me/terms-acceptances`. Without `TERMS_VERSIONS` on the server, nothing here shows.

## Before turning a version on

`legalVersions` in `frontend/lib/legal.ts` needs the version, its date and what changed, and `frontend/lib/legal-texts.ts` its two texts: `legal.test.ts` compares the two lists. They may be published before the date (`legal-pages.md`). A version that this list does not have is never offered for acceptance: the page says "Não foi possível carregar os textos."

## Page

The brand on top, no menu, `max-w-2xl`. "Novos Termos e Política de privacidade", the date, "O que mudou" (every version since the last one accepted, newest first), the two texts of the version asked in a new tab (`/termos/{versão}`), the box, not ticked, and "Aceitar e continuar". It sends the version it drew. Afterwards it opens the page the person wanted (`?voltar=`), with "Aceite registrado."

- Before the date: "Voltar". From it: "Se você não quiser aceitar", with "Suas contas ficam fechadas para você. Não aceitar não apaga nada." †, "Em Segurança, você cuida do seu acesso e baixa os seus dados." †, leaving an agency (below), "Suas conversas", "Abrir Segurança" and "Sair". An owner (`owns_an_account`) also reads that the others go on using, and "Quer excluir a conta? Fale com o suporte." †
- A newer version came meanwhile: "Os textos mudaram de novo. Leia antes de aceitar.", the box unticked and with the focus.
- A version that only tells has no box.

## Requests of customers (`/novos-termos/pedidos`)

A customer asks to have data erased or corrected, and silence erases: whoever did not accept the new terms sees and answers it all the same. API: `GET /api/me/requests-to-answer`, `POST /api/erasure-requests/{id}/contest`, `POST /api/departures/{id}/requests/{request_id}/answer`, `PUT /api/active-workspace`.

- Entry, in `/novos-termos` above the acceptance, only with something to answer: "Um cliente pediu para apagar ou corrigir dados. Você pode responder antes de aceitar." † and "Ver pedidos" †. When it cannot be read: "Não foi possível verificar se um cliente espera a sua resposta. Pode haver um pedido com prazo." † and "Tentar novamente".
- "Pedidos de clientes" †, "Você pode responder antes de aceitar os novos Termos." †, "Voltar" to the terms. No menu and no link to a record. Only what still waits, the nearest last day first; what is answered leaves the list, and the focus goes to the title. "Nenhum pedido espera a sua resposta." † Whoever opens the address with nothing to accept goes to the page they wanted.
- What the agency asks of who is still there says the account and is only contested. The contest belongs to that account: when another one is active, the row says "Para contestar, você passa para a conta {conta}." †, and "Contestar" changes the account first and opens the sheet afterwards. Nothing is typed before the change, and the other tabs change too. After it, "Voltar" and the acceptance lead to Início: the page that the person wanted was of the other account. When the request stopped waiting meanwhile: "Este pedido não está mais aberto.", only when the list fits in one page.
- What was asked of who left has the texts and the sheets of `phase-4-customer-ownership.md`, with the agency ("Você saiu de {imobiliária}." †), and changes no account.
- The customer is already in the account of the person. Whole: only "Contestar", with "Para apagar os dados, é preciso aceitar os novos Termos e usar Anonimizar no cadastro. Antes de aceitar, você só pode contestar." † One item: "Já apaguei" only records the answer, with "Para apagar este dado no cadastro, é preciso aceitar os novos Termos." † A correction, the same with "Já resolvi": "Para corrigir o cadastro, é preciso aceitar os novos Termos." †
- Nothing here says that a rental keeps the data of a customer. The sentence about rentals in the sheet to erase is the same for every customer of a departure that took properties.

Known limit: after the change of account, the sheet opens by itself only when the request is on the first page (20). Otherwise the person presses "Contestar" once more.

## Leaving an agency (`/novos-termos/sair`)

Criteria 11.1 to 11.9 of `../legal-and-own-account.md` [to confirm: legal review]. API: `pending_terms.agencies_to_leave` and `own_account_name` of `GET /api/me`, `PUT /api/active-workspace`, `GET /api/departure-preview` and its customers, `POST /api/member-departures/start`.

- Entry, in "Se você não quiser aceitar", only with an agency to leave: "Você também pode sair da imobiliária sem aceitar. Antes de confirmar, você vê o que vai com você e o que fica." † and, for each one, "Ver a saída de {imobiliária}" †. It makes that account the active one and opens the page. When the change fails, the reason is above the buttons.
- The page is the one of `phase-4-customer-ownership.md` ("Starting a departure"), without a menu, with "Voltar" to the terms and "Você pode sair antes de aceitar os novos Termos. Confira o que vai com você e o que fica. Nada muda até você confirmar no fim." †
- Without an individual account, no link to create one: "Para criar, é preciso aceitar os novos Termos." †
- Done: the page of the terms, with "Você saiu de {imobiliária}. Para ver a sua saída, aceite os novos Termos." † Accepting there opens the page of the departure. It had been done before: "Você já não faz parte de {imobiliária}."
- The answer was lost: "Não deu para confirmar se você saiu. Se a imobiliária ainda aparecer nos novos Termos, você não saiu." † and "Ver os novos Termos" †. When `/me` shows that the agency is no longer one to leave, the page goes to the terms by itself, with "Você não tem mais acesso à conta {imobiliária}." An account changed in another tab, with the agency still in the list, goes to the terms without it.
- Whoever opens the address without being able to leave the active account reads that they cannot open the page. With nothing to accept, it is the page of Membros.

Known limit: after the change of account, "Voltar" and the acceptance lead to Início, as in the requests of customers.

## Who has to accept

With `outdated`, the API leaves the accounts out of `/me`. `useNewTermsFirst` looks at it before the app says that there is no account, and takes the person to the page. Segurança stays open. There, "Baixar meus dados" says that, for the data of a customer, the new version has to be accepted first †.

"Suas conversas" lists, reads and erases the person's own conversations of "Ajuda com IA", without `GET /api/assistant`, which is closed. It shows only when there is one. The writes carry `pending_terms.active_workspace_id`.

Known limit: with several accounts and none chosen, `active_workspace_id` is null and "Suas conversas" does not show. The person accepts, chooses the account and erases in "Ajuda com IA".

## Notice on Início

Above everything, neutral. A version that asks for acceptance: "Os Termos de uso e a Política de privacidade mudam em {data}." and "Ver o que mudou"; it cannot be dismissed. A version that only tells also has "Entendi" (`POST /api/me/terms-notices`), and goes away on every device. Without an answer: "Não deu para confirmar se o aviso foi dispensado. Toque de novo em Entendi." †

## A page open when the terms become required

`TermsWatch` (`components/shared/terms-watch.tsx`) holds what the page had when `/me` says `outdated`.

- Nothing typed: any reading or change of page goes to `/novos-termos`, and comes back after the acceptance. A departure on its way, and its answer, keep the page until the person goes to another.
- Something typed: the page stays and stops reading by itself. The form says "Os Termos de uso mudaram. Aceite a versão nova para salvar.", politely, with "Ver e aceitar" in a new tab. New forms outside `FormSheet` need `<TermsChanged dirty={…} />` above their button.
- The page stays and no form on the screen says it (a field already saved, a form without the notice, something typed in a page that Next keeps hidden): `TermsPageNotice`, on top, "Os Termos de uso mudaram. Aceite a versão nova para continuar." It follows the scroll only on screens of 600 px of height or more, where `scroll-padding-top` grows with it.
- `/criar-conta` and `/convite` go to the terms only on opening. Later they stay, and the refusal has the link.
- A refused save: `SaveFailure` says "Nada foi salvo. …", with the focus. When the other tab accepts and the person comes back: "Aceite registrado. Agora salve de novo." Only the click sends, with the same account and version. A password is cleared: "Digite a senha de novo."
- The account of the page is compared with `active_workspace_id`: whoever lost it meanwhile, or has another one active, loses the page at once, also with something typed, and so does the stopped copy. The next page says "O que você digitou não foi salvo."
- A refused reading is a `TermsOutdatedError`, not an `ApiError`: a page that takes 403 for a lost permission would drop what was typed.

## Segurança

Card "Termos e privacidade", always with the links "Termos de uso" and "Política de privacidade", in a new tab. From the first new version on, also the last version accepted, "Ver meus aceites" (version, date and time) and, while one waits, "Uma versão nova espera o seu aceite." Each version accepted links to its own texts.

## In the browser tests

`/componentes/novos-termos` shows the page with example lines, because the real list is empty.

Against the real API, `e2e-stack/new-terms.spec.ts` starts one more API with a version in force, over the same database: whoever signed up on the API of the web did not accept it. The version is added to `legalVersions` only in the files that the browser of the test receives, so its two texts do not open there.
