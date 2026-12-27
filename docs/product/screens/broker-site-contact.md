# Site of the broker: contact (`/corretor/{endereço}/contato`)

Uses `broker-site-shared.md`. Criteria 10 and 41 to 49 of `../broker-site.md`, and "Site forms (C7)" of `docs/conventions/customers-base.md`. The same form is in the page of a property. Texts wait for review †.

## Purpose

Take a request to the broker with the least typing, and with a consent that proves itself.

## Layout

- `h1` "Fale com {nome}", the CRECI, and "Preencha o formulário ou chame no WhatsApp." Without a number, "Preencha o formulário."; with the form off, "Conte o que você procura." From `lg`, the picture of the template under it (`site-templates.md`).
- **Order at 360 px:** the form, and under it "Conversar no WhatsApp" (`outline`), when there is a number: `https://wa.me/{número}` with "Olá! Vi o seu site e quero falar sobre um imóvel." On the page of a property: "Olá! Vi o imóvel IM-0042 no seu site.", or "Olá! Vi o imóvel IM-0042 para alugar no seu site." when only rent is open. After "Falar de outro assunto", the general one.
- **Form,** one column, up to 32 rem:

| Field | Notes |
|---|---|
| "Sobre: IM-0042 · {título}" | only from a property. Text, with "Falar de outro assunto", which takes it off |
| "Quero" | radios "Comprar" and "Alugar", only from a property with both open; "Comprar" chosen. With one open, no question |
| "Nome" | required, `autocomplete="name"` |
| "WhatsApp com DDD" | required, `type="tel"`, `autocomplete="tel"` |
| "E-mail (opcional)" | `type="email"`, `autocomplete="email"` |
| "Mensagem (opcional)" | `textarea`, up to the limit of the API. Help: "Não envie documentos nem dados de banco por aqui." |
| Consent | checkbox **not ticked**, with the text saved in "Meu site". Suggested: "Autorizo {nome} a guardar os dados deste formulário, inclusive no sistema Imobflix, para falar comigo sobre imóveis por WhatsApp, telefone ou e-mail. Posso pedir a exclusão a qualquer momento por {contato}." **[confirmar]** |
| Trap | as in the ready code: out of the screen, `aria-hidden`, `tabindex="-1"` |

- Under the consent, outside the label, the `notice` of the API and the links "Como o Imobflix trata os dados" and "Política de privacidade de {nome}".
- Button "Enviar". Sending: "Enviando…", and a second touch does nothing.
- Without JavaScript: the form is `disabled` with "Para enviar por aqui, ligue o JavaScript do navegador." and WhatsApp goes on. The browser never sends the data in the address.

## Texts

| Case | Text |
|---|---|
| 202, always the same | the form gives its place to `h2` "Recebemos seus dados." and "{nome} entrará em contato em breve.", with "Ver outros imóveis" |
| Name empty | "Informe o seu nome." |
| WhatsApp | "Informe o WhatsApp com DDD, como (62) 99999-0000." |
| E-mail | "Confira o e-mail." |
| Consent not ticked | "Marque a autorização para enviar." |
| 422 of another field | "Confira o nome, o WhatsApp com DDD e o e-mail." |
| 429 | "Muitos envios. Tente de novo mais tarde." and WhatsApp when there is one |
| 404: the form or the site was turned off, with the page open | "Este formulário não está mais recebendo." and WhatsApp when there is one |
| 5xx | "Não foi possível enviar agora. Tente de novo mais tarde." |
| No answer | "Não foi possível confirmar o envio. Verifique sua conexão e tente de novo: não chega duas vezes." The same `submission_id` goes again |

In every failure what was typed stays.

## States

| State | What appears |
|---|---|
| Form off, with WhatsApp | only WhatsApp: "Chame {nome} no WhatsApp." |
| Arrived from a property that left | the form without "Sobre" |
| Preview | the button is "Enviar", and answers "Prévia: nada foi enviado." |

"Quem já é cliente" is never said: the answer is the same for everybody.

## Keyboard and screen readers

- With problems, the focus goes to the first field with one, and each has `aria-invalid` and `aria-describedby`.
- After sending, the focus goes to "Recebemos seus dados." Failures are `role="alert"`.
- The whole line of the consent is the target. The links are out of it.
