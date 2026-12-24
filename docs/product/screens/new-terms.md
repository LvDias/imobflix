# New terms (`/novos-termos`)

Criteria 9 to 15 of `../legal-and-own-account.md`. API: `GET /api/me` (`pending_terms`, `terms_notice`), `GET` and `POST /api/me/terms-acceptances`. Without `TERMS_VERSIONS` on the server, nothing here shows.

## Before turning a version on

`newTermsVersions` in `frontend/lib/legal.ts` needs the version, its date and what changed, and the texts have to be published. A version that this list does not have is never offered for acceptance: the page says "Não foi possível carregar os textos."

## Page

The brand on top, no menu, `max-w-2xl`. "Novos Termos e Política de privacidade", the date, "O que mudou" (every version since the last one accepted, newest first), the two texts in a new tab, the box, not ticked, and "Aceitar e continuar". It sends the version it drew. Afterwards it opens the page the person wanted (`?voltar=`), with "Aceite registrado."

- Before the date: "Voltar". From it: "Se você não quiser aceitar", with "Abrir Segurança" and "Sair". Downloading and deleting one's own data enter there with L3 and L4.
- A newer version came meanwhile: "Os textos mudaram de novo. Leia antes de aceitar.", the box unticked and with the focus.
- A version that only tells has no box.

## Who has to accept

With `outdated`, the API leaves the accounts out of `/me`. `useNewTermsFirst` looks at it before the app says that there is no account, and takes the person to the page. Segurança stays open.

## Notice on Início

Above everything, neutral. A version that asks for acceptance: "Os Termos de uso e a Política de privacidade mudam em {data}." and "Ver o que mudou"; it cannot be dismissed. A version that only tells also has "Entendi" (`POST /api/me/terms-notices`), and goes away on every device.
