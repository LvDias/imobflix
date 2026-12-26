# Verification (`/cadastro/verificacao`)

Uses `access-shared.md`. Criteria 3 to 9, 11, 12, 14, 17. The phone code goes only by WhatsApp; there is no SMS option.

## Purpose

Confirm e-mail and phone, with one code each, on the same step. Each channel is confirmed on its own, so half the work is never lost.

## Content

- `h1`: "Confirme seu e-mail e seu celular"
- Text: "Enviamos um código diferente para cada um. Cada código vale por 10 minutos."
- Two sections, in this order, each with an `h2`, the address as the person typed it, a `CodeField` and its buttons:

| | E-mail | Celular |
|---|---|---|
| `h2` | "E-mail" | "Celular" |
| Text | "Código enviado para {e-mail}." | "Código enviado por WhatsApp para {celular}." |
| Field label | "Código do e-mail" | "Código do celular" |
| `autocomplete` | `off` | `one-time-code` (only here, so the phone's suggestion does not land in the e-mail field) |
| Main button | "Confirmar e-mail" | "Confirmar celular" |
| Secondary | "Reenviar código" | "Reenviar código" and "Usar outro número" |

- Help in the phone section, always visible: "O número precisa ter WhatsApp."
- Help below both, always visible to everyone: "Não recebeu? Confira o spam e se os dados estão certos. Se você já tem cadastro, **entre** ou **recupere sua senha**."
- Link at the end: "Corrigir meus dados" → `/cadastro` with name, e-mail and phone filled in and the password empty. Submitting there starts the step again.

## Layout

- **360 px:** sections stacked, `space-y-6`. Field, main button (full width), then the secondary buttons, full width and stacked.
- **≥ md:** same stack in the `max-w-md` card. Secondary buttons side by side.

## Channel states

| State | What appears |
|---|---|
| Waiting for code | Field, "Confirmar…", resend timer |
| Confirming | "Confirmando…" on that section only; the other stays usable |
| Confirmed | Field and buttons give way to `CircleCheck` in `text-success` + "E-mail confirmado" / "Celular confirmado" |
| Wrong code | On the field: "Código incorreto. Confira e tente de novo." |
| Expired code | On the field: "Este código expirou. Peça um novo." |
| Too many wrong attempts | On the field: "Código bloqueado por excesso de tentativas. Peça um novo." |
| Resent | Field cleared; polite message: "Novo código enviado. O anterior não vale mais." |
| Send failed (502) | E-mail: "Não conseguimos enviar o código agora. Tente de novo em alguns minutos." Phone: "Não conseguimos enviar pelo WhatsApp. Confira se o número tem WhatsApp e tente de novo." "Reenviar código" available again |
| A lost answer (no answer, or another 5xx) | "Não deu para confirmar se o código foi enviado. Veja se ele chegou antes de pedir outro: só o último código vale." †; in "Usar outro número", "… Toque de novo em Enviar código; se chegar mais de um, use o último." †; on "Confirmar e-mail", "Não deu para confirmar se o e-mail foi confirmado. Toque de novo em Confirmar e-mail." † The state is read again, so a channel that was confirmed shows it |
| Daily sends used up (429) | "Você atingiu o limite de códigos de hoje. Tente de novo amanhã." Sending buttons hidden; a code already received can still be typed |
| Daily spending ceiling | "O envio de códigos está indisponível no momento. Tente de novo mais tarde." |
| Phone belongs to another login, **only after the right code** | Alert in the section: "Este celular já está em uso em outro cadastro." with "Entrar" and "Usar outro número" |

- Each channel has its own timer, 60 s between sends.
- An accepted send is not proof of delivery, so the page never says the message arrived.
- "Usar outro número" is available in every state before the phone is confirmed, since a number without WhatsApp has no other way out. It swaps the section for a `PhoneField` with "Enviar código" and "Cancelar". The confirmed e-mail stays confirmed.
- **Expired, wrong and blocked must behave the same for an e-mail that already has a login** (whose owner got a notice instead of a code). Otherwise the difference reveals it.

## Page states

- **Loading:** skeleton of the two sections, "Carregando…".
- **Resume, same browser:** the page opens in the real state of each channel. Nothing is sent again automatically. With a dead code, the field shows the expired message and the send button is available.
- **Resume, by sign-in** (only with the e-mail confirmed): the same page, e-mail section already confirmed.
- **No sign-up in progress:** title "Nenhum cadastro em andamento", text "Comece de novo ou entre, se já tiver cadastro.", buttons "Fazer cadastro" and "Entrar".
- **Load error:** shared error state with retry.
- **Both confirmed:** announces "Tudo certo. Abrindo sua conta…" and goes to `/criar-conta`, or back to `/convite` if that is where the person came from.

## Keyboard and screen readers

- Each section is its own `<form>` in a `<section aria-labelledby>`: Enter confirms only that channel.
- After a channel is confirmed, focus goes to the other code field if still pending. The confirmation is announced politely.
- After resending, focus stays on the button.
- Wrong or expired code: focus returns to the field, with its text selected.
