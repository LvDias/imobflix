# Connected devices (section of `/configuracoes/seguranca`)

Uses `access-shared.md`. Criteria 26 to 28, 58.

## Purpose

Show where the login is open and let the person end any of it.

## Content

- A closed row of the page (`security.md`, "Closed rows"), which `?pagina=` opens. `h2`: "Aparelhos conectados" †, `id="sessoes"`. Text: "Aparelhos em que seu acesso está aberto. Uma sessão sem uso termina em 30 dias."
- `<ul>`, current session first, then most recent use.

| Part | Display |
|---|---|
| Icon | `Smartphone` or `Monitor`, `aria-hidden` |
| Device | "Chrome no Windows", "Safari no iPhone". Unknown: "Aparelho não identificado" |
| Last use | "Em uso agora" (current); "Usada há menos de 1 hora", "Usada hoje", "Usada ontem", then "Usada em 21/12/2026" (`America/Sao_Paulo`) |
| Mark | `Badge` "Este aparelho" on the current one |
| Action | "Encerrar"; on the current one, "Sair" |

- Last use is approximate on purpose. No IP or location: the criteria do not include them.
- Below the list: "Encerrar todas as sessões" (`variant="outline"`, `text-destructive`). It includes this one.
- Help: "Não reconhece um aparelho? Encerre a sessão e altere sua senha."

## Layout

- **360 px:** each row stacks device, last use and badge, with the button full width below.
- **≥ md:** one line per row, button on the right.
- More than 20 sessions: shared pagination.

## Actions

- **End one:** no confirmation; it is easy to undo by signing in again. "Encerrando…", then the row leaves and the toast says "Sessão encerrada."
- **End all:** `ConfirmDialog`: "Encerrar todas as sessões?", "Você sairá de todos os aparelhos, inclusive deste, e precisará entrar de novo.", buttons "Cancelar" and "Encerrar todas". Then `/entrar` with "Todas as sessões foram encerradas." The answer counts wherever the person is by then: with another form open, or on another page.

## States

- **Loading:** 3 skeleton rows.
- **Empty:** cannot happen; the current session is always there. With only that one, the text "Nenhum outro aparelho conectado." appears below it.
- **Load error:** shared error state in the card: "Não foi possível carregar suas sessões."
- **Without an answer** (none, or an error of the server): the list is read again. Ending one: gone from it, "Sessão encerrada."; still there, or not read, "Não deu para confirmar se a sessão “{aparelho}” foi encerrada. Confira em Aparelhos conectados: se ela ainda estiver lá, encerre de novo." †, in a notice that stays. Ending all: "Não deu para confirmar se as sessões foram encerradas. Confira em Aparelhos conectados: se ainda houver outras, encerre de novo." †; when they did end, that reading is refused and leads to `/entrar`.
- **Already ended elsewhere (404):** the row leaves; toast "Esta sessão já tinha sido encerrada."
- **Failure or 429:** toast with the shared copy; the row stays.
- **This session was ended from another device:** the next request goes to `/entrar` with "Sua sessão terminou. Entre de novo."

## Keyboard and screen readers

Buttons name the device: "Encerrar sessão: Chrome no Windows, usada ontem". After ending one, focus goes to the next row's button, or to the `h2` if there is none.
