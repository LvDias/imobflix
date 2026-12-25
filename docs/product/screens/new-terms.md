# New terms (`/novos-termos`)

Criteria 9 to 15 of `../legal-and-own-account.md`. API: `GET /api/me` (`pending_terms`, `terms_notice`), `GET` and `POST /api/me/terms-acceptances`. Without `TERMS_VERSIONS` on the server, nothing here shows.

## Before turning a version on

`legalVersions` in `frontend/lib/legal.ts` needs the version, its date and what changed, and `frontend/lib/legal-texts.ts` its two texts: `legal.test.ts` compares the two lists. They may be published before the date (`legal-pages.md`). A version that this list does not have is never offered for acceptance: the page says "Não foi possível carregar os textos."

## Page

The brand on top, no menu, `max-w-2xl`. "Novos Termos e Política de privacidade", the date, "O que mudou" (every version since the last one accepted, newest first), the two texts of the version asked in a new tab (`/termos/{versão}`), the box, not ticked, and "Aceitar e continuar". It sends the version it drew. Afterwards it opens the page the person wanted (`?voltar=`), with "Aceite registrado."

- Before the date: "Voltar". From it: "Se você não quiser aceitar", with "Suas contas ficam fechadas para você. Não aceitar não apaga nada." †, "Em Segurança, você cuida do seu acesso e baixa os seus dados." †, "Suas conversas", "Abrir Segurança" and "Sair". An owner (`owns_an_account`) also reads that the others go on using, and "Quer excluir a conta? Fale com o suporte." † Before agencies and the departure of a broker are turned on, whoever did not accept has to be able to see and answer the request of a customer.
- A newer version came meanwhile: "Os textos mudaram de novo. Leia antes de aceitar.", the box unticked and with the focus.
- A version that only tells has no box.

## Who has to accept

With `outdated`, the API leaves the accounts out of `/me`. `useNewTermsFirst` looks at it before the app says that there is no account, and takes the person to the page. Segurança stays open. There, "Baixar meus dados" says that, for the data of a customer, the new version has to be accepted first †.

"Suas conversas" lists, reads and erases the person's own conversations of "Ajuda com IA", without `GET /api/assistant`, which is closed. It shows only when there is one. The writes carry `pending_terms.active_workspace_id`.

Known limit: with several accounts and none chosen, `active_workspace_id` is null and "Suas conversas" does not show. The person accepts, chooses the account and erases in "Ajuda com IA".

## Notice on Início

Above everything, neutral. A version that asks for acceptance: "Os Termos de uso e a Política de privacidade mudam em {data}." and "Ver o que mudou"; it cannot be dismissed. A version that only tells also has "Entendi" (`POST /api/me/terms-notices`), and goes away on every device.

## A page open when the terms become required

`TermsWatch` (`components/shared/terms-watch.tsx`) holds what the page had when `/me` says `outdated`.

- Nothing typed: any reading or change of page goes to `/novos-termos`, and comes back after the acceptance. A departure on its way, and its answer, keep the page until the person goes to another.
- Something typed: the page stays and stops reading by itself. The form says "Os Termos de uso mudaram. Aceite a versão nova para salvar.", politely, with "Ver e aceitar" in a new tab. New forms outside `FormSheet` need `<TermsChanged dirty={…} />` above their button.
- The page stays and no form on the screen says it (a field already saved, a form without the notice, something typed in a page that Next keeps hidden): `TermsPageNotice`, on top, "Os Termos de uso mudaram. Aceite a versão nova para continuar." It follows the scroll only on screens of 600 px of height or more, where `scroll-padding-top` grows with it.
- `/criar-conta` and `/convite` go to the terms only on opening. Later they stay, and the refusal has the link.
- A refused save: `SaveFailure` says "Nada foi salvo. …", with the focus. When the other tab accepts and the person comes back: "Aceite registrado. Agora salve de novo." Only the click sends, with the same account and version. A password is cleared: "Digite a senha de novo."
- The account of the page is compared with `active_workspace_id`: whoever lost it meanwhile, or has another one active, loses the page at once, also with something typed, and so does the stopped copy.
- A refused reading is a `TermsOutdatedError`, not an `ApiError`: a page that takes 403 for a lost permission would drop what was typed.

## Segurança

Card "Termos e privacidade", always with the links "Termos de uso" and "Política de privacidade", in a new tab. From the first new version on, also the last version accepted, "Ver meus aceites" (version, date and time) and, while one waits, "Uma versão nova espera o seu aceite." Each version accepted links to its own texts.

## In the browser tests

`/componentes/novos-termos` shows the page with example lines, because the real list is empty.

Against the real API, `e2e-stack/new-terms.spec.ts` starts one more API with a version in force, over the same database: whoever signed up on the API of the web did not accept it. The version is added to `legalVersions` only in the files that the browser of the test receives, so its two texts do not open there.
