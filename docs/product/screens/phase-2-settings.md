# Settings: funnel, labels and site forms

Uses `phase-2-shared.md`. Criteria 19 to 23, 60 to 68.

## Rows added to Configurações

After "Membros", in this order:

| Row | Icon | Route | Description | Who sees it |
|---|---|---|---|---|
| Funil e etiquetas | `KanbanSquare` | `/configuracoes/funil` | "As etapas do quadro e as etiquetas." | `customer:read` |
| Formulários do site | `Globe` | `/configuracoes/formularios` | "Receba no quadro quem preenche o formulário do seu site." | `workspace:write` |
| Modelos de contrato † | `FileText` | `/configuracoes/modelos` | "Seus textos de contrato e de autorização." † | `customer:manage`, with `CONTRACT_TEMPLATES_ENABLED`. See `contract-templates.md` |

## Funil e etiquetas (`/configuracoes/funil`)

`h1` "Funil e etiquetas". Two cards, one column, `max-w-2xl`.

### Etapas

- `<ol>` with every stage. Novo, Fechado and Perdido have `Lock` + "Etapa fixa" and no buttons. The others: "Subir", "Descer", "Renomear", "Remover", each with the stage in its accessible name. No dragging: at most 20 items, and buttons serve everyone.
- "Subir" is `aria-disabled` right after Novo; "Descer", right before Fechado. Each click saves; the list goes back if it fails. Announces "{etapa}, posição 3 de 7.", and focus stays on the button.
- "Renomear" turns the row into an input with "Salvar" and "Cancelar". Errors: "Dê um nome à etapa.", "Use até 40 caracteres.", "Já existe uma etapa com este nome.". Changed or removed elsewhere meanwhile: the input closes, and a notice that stays says it, with "O que você digitou não foi salvo."
- "Nova etapa" at the end: input + "Adicionar"; it enters right before Fechado. At 20: "O funil chegou a 20 etapas.".
- "Remover": `ConfirmDialog` "Remover a etapa {nome}?", "Ela sai do quadro.". 409: "Esta etapa tem 4 negócios. Mova-os para outra etapa antes de remover." with "Ver negócios" → `/negocios?ver=lista&etapa=…`.
- **Without an answer,** adding, renaming and moving say "Não deu para confirmar se a etapa foi adicionada. Confira a lista de etapas antes de repetir." † (with the name, "a etapa “{nome}” foi renomeada", "mudou de lugar"), in a notice that stays, and the list is read again. What was typed stays. "Remover" follows the rule of phase-2-shared.md, here and in Etiquetas.
- The stage with the internal mark of Documentação shows "A partir daqui, o cartão destaca o que falta para fechar.", whatever its name; removing it adds "O destaque do que falta para fechar passará a aparecer em todas as etapas.".
- **In an agency with Imóveis** (`simple_stage`), each stage says "Para o captador: Visita" †, and above the list: "O captador de um imóvel vê só estas etapas, e não os nomes do seu quadro. Vê também a data, o primeiro nome do comprador e a inicial do sobrenome." † Novo, Fechado and Perdido are always Recebida, Fechado and Não avançou. The others have "Alterar etapa do captador" † (`Eye`, both columns of the options on a phone; it sends only the stage, never the name): `FormSheet` "Etapa para o captador" † with Em contato, Visita, Proposta and Documentação, toast "Etapa para o captador alterada." † A new stage starts with the one of the stage before it, and the announcement adds "Para o captador: Visita." Renaming and moving do not change it. An individual account sees nothing of this.
- Without `workspace:write`: read only, "Só o titular e os administradores mudam as etapas.".
- **With a rental funnel** (`docs/product/rent-funnel.md`), a second section, "Etapas de locação" †, with the same rows and "Nova etapa de locação" †. The buttons say "{etapa}, de locação" † to who hears them.
- 409 by someone else's change: shared text, and the list reloads.

### Etiquetas (`id="etiquetas"`)

Everyone with `customer:write` manages them.

- `<ul>` of `LabelBadge` with "Editar" and "Remover". "Nova etiqueta" opens a `FormSheet`: "Nome" (1 to 40 characters, unique) and "Cor".
- **"Cor":** radio group, 4 per row, each option a swatch of 44 px **with the color's name below**; the selected one has a `Check` and an outline. A preview shows the label with its name.
- "Remover": `ConfirmDialog` "Remover a etiqueta {nome}?", "Ela sai de todos os clientes e negócios. Em uso agora: 3 clientes e 1 negócio."; without use, "Nenhum cliente ou negócio usa esta etiqueta.".
- Empty: "Nenhuma etiqueta ainda. Use para separar, por exemplo, lançamentos e revenda.". At 50 labels: "Você chegou a 50 etiquetas.".

Colors and their contrast are in `design-system.md`, "Label colors": Cinza, Vermelho, Laranja, Mostarda, Verde, Azul, Roxo, Rosa.

## Formulários do site (`/configuracoes/formularios`)

`h1` "Formulários do site". Text: "Cole um formulário no seu site. Quem preencher vira um cartão em Novo.".

**List:** name, "Quero comprar" / "Quero vender", site addresses, `Badge` "Ativo" / "Desligado". Buttons "Ver código", "Editar", "Ligar" when it is off, and "Mais ações" (`aria-expanded`), which opens "Desligar" and "Trocar chave": both stop the site from sending. After "Ligar", focus goes to "Desligar", or to "Mais ações" when it is closed. 360 px: cards. Empty: icon `Globe`, "Nenhum formulário ainda", "Novo formulário".

**New / edit** (`FormSheet`):

| Field | Notes |
|---|---|
| "Nome" | "Quem visita o site não vê este nome." |
| "O que a pessoa quer?" | radios "Quero comprar" / "Quero vender" |
| "Endereços do site" | `TagField`; help: "Exemplo: https://www.seusite.com.br. Inclua com e sem www, se os dois funcionarem." Keeps only the origin and drops the path. Error: "Use um endereço que comece com https://" |
| "Texto de autorização" | textarea with the suggestion below; help: "Diga quem vai usar os dados e para quê. Confira o texto com quem cuida da parte jurídica." It does not save while the words in brackets of the suggestion are there: "Troque [seu nome ou imobiliária] e [seu contato] pelos seus dados." |
| "Link da sua política de privacidade (opcional)" | `type="url"`, up to 500, only `https://`; help: "Aparece no formulário, para quem for preencher." Error: "Use um endereço que comece com https://." |

A new form without an answer: "Não deu para confirmar se o formulário foi salvo. Confira a lista antes de repetir." † (without connection, "Verifique sua conexão e confira…"), with what was typed. The list behind is read again. Saving twice would make two forms, each with its own code.

When editing, if the text is not the suggested one: "Texto sugerido" † (`aria-expanded`), then the text and "Usar este texto". It never changes alone.

Suggested text **[confirmar]** with whoever writes the legal texts: "Autorizo [seu nome ou imobiliária] a guardar os dados deste formulário, inclusive no sistema Imobflix, para falar comigo sobre imóveis por WhatsApp, telefone ou e-mail. Posso pedir a exclusão a qualquer momento por [seu contato]."

After creating, the code opens. Editing the text or the intent of an existing form shows: "O código do site mudou. Copie e cole de novo. Enquanto isso, o formulário antigo continua funcionando." When the intent changes, because the API uses the current one even for the old code: "A partir de agora, quem enviar entra como quem quer {comprar|vender}, mesmo pelo código antigo. Copie e cole o novo agora." When the form is off: "O código do site mudou. Copie e cole de novo. O formulário está desligado: ligue para voltar a receber." When it is off and the intent changes: "O formulário está desligado. Quando você ligar, quem enviar entra como quem quer {comprar|vender}, mesmo pelo código antigo. Copie e cole o novo antes de ligar."

An answer that arrives late never replaces a sheet, or covers a confirmation, opened after the request. A late new key shows a warning that stays until closed: "A chave de {nome} foi trocada e o código antigo parou de funcionar. Abra "Ver código" e cole o novo no seu site."

- **`has_old_code`:** warning `Alert` in the card: "Nos últimos 30 dias, podem ter chegado envios de um código antigo. Copie e cole o novo no seu site. O formulário continua recebendo." + "Ver código".
- **`is_notice_current` false:** the card and "Ver código" offer "Incluir o aviso de privacidade". `ConfirmDialog` "Incluir o aviso no formulário?", "O código do site muda, e você precisa colar de novo. O texto de autorização continua o mesmo.", "Incluir aviso". Then the new code opens.
- **Desligar:** `ConfirmDialog` "Desligar este formulário?", "Quem tentar enviar verá uma mensagem de erro no seu site.".
- **Trocar chave:** `ConfirmDialog` "Trocar a chave deste formulário?", "O código que está no site para de funcionar agora. Você precisará colar o novo.". Then the new code opens.
- **Lost answer** (none, or an error of the server): the list is read again, for up to 10 s, and nothing is sent again by itself: another try would make another key and stop the one just pasted.
  - New key, and the key is another: the code opens with "A chave deste formulário mudou. Cole o código novo no seu site: o antigo parou de funcionar." † The same key: "Não deu para confirmar se a chave de {nome} foi trocada. No momento, ela é a mesma. Confira em Ver código antes de repetir." † Not read: "Não deu para confirmar se a chave de {nome} foi trocada. Se foi, o código do seu site parou de funcionar. Abra Ver código e compare com o do site." † Both stay until closed, or until the code opens.
  - Ligar, Desligar and the notice: as done when the list says so. If not, the shared doubt, which stays, pointing to Formulários do site. †

**Ver código** (`FormSheet`): reads the list again before opening, so that it never shows a replaced key. "Copiar código" ("Copiado"), the code in a read-only `textarea` (`font-mono text-xs`, label "Código do formulário"), and the steps: "1. Copie o código. 2. No WordPress, edite a página e adicione o bloco HTML personalizado. 3. Cole, publique e envie um teste." Note: "Se o formulário não enviar, o seu WordPress pode estar removendo scripts. Cole o código com um usuário administrador ou fale com quem cuida do site." If copying fails: "Não foi possível copiar. Selecione o texto e copie.".

States: loading 2 rows; error "Não foi possível carregar seus formulários."; 403 shared page; 409 and 429 shared.

## Ready HTML

Generated by the frontend; only the uppercase words between `__` change, all escaped for HTML. `__API__` is the origin of Imobflix. The JSON names are a proposal: the published OpenAPI wins. No blank lines and no `&&`, because some WordPress editors change them. It brings almost no style, so the site's own applies.

```html
<form method="post" data-url="__API__/api/public/lead-forms/__KEY__/leads" data-version="__CONSENT_VERSION__">
<p><label>Nome<br><input name="name" autocomplete="name" maxlength="120" required></label></p>
<p><label>WhatsApp com DDD<br><input name="whatsapp" type="tel" autocomplete="tel" maxlength="30" required></label></p>
<p><label>E-mail (opcional)<br><input name="email" type="email" autocomplete="email" maxlength="254"></label></p>
<p><label>__PROPERTY_LABEL__ (opcional)<br><input name="property" maxlength="200"></label></p>
__BUY_FIELDS__
<p><label>Mensagem (opcional)<br><textarea name="message" rows="4" maxlength="2000"></textarea></label></p>
<div style="position:absolute;left:-9999px" aria-hidden="true"><label>Não preencha<input name="website" tabindex="-1" autocomplete="off"></label></div>
<p><label><input name="consent" type="checkbox" required> __CONSENT_TEXT__</label></p>
__NOTICE__
<p><button type="submit" disabled>Enviar</button></p>
<p role="status" tabindex="-1"></p>
</form>
<script>
(function () {
  var form = document.querySelector("form[data-url$='/__KEY__/leads']:not([data-ready])");
  if (!form) { return; }
  form.dataset.ready = "true";
  var status = form.querySelector("[role=status]");
  var button = form.querySelector("button");
  var id = newId();
  function newId() {
    var bytes = crypto.getRandomValues(new Uint8Array(16));
    bytes[6] = (bytes[6] % 16) + 64;
    bytes[8] = (bytes[8] % 64) + 128;
    var hex = Array.from(bytes, function (b) { return ("0" + b.toString(16)).slice(-2); }).join("");
    return hex.replace(/^(.{8})(.{4})(.{4})(.{4})(.{12})$/, "$1-$2-$3-$4-$5");
  }
  function text(name) {
    var field = form.elements.namedItem(name);
    return field ? field.value.trim() || null : null;
  }
  function cents(name) {
    var digits = (text(name) || "").replace(/[.,]\d{1,2}$/, "").replace(/\D/g, "");
    return digits ? Number(digits) * 100 : null;
  }
  function show(message) {
    status.textContent = message;
    status.focus();
  }
  form.addEventListener("submit", function (event) {
    event.preventDefault();
    if (button.disabled) { return; }
    var params = new URLSearchParams(location.search);
    button.disabled = true;
    fetch(form.dataset.url, {
      method: "POST",
      credentials: "omit",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        submission_id: id,
        name: text("name"),
        whatsapp: text("whatsapp"),
        email: text("email"),
        property_of_interest: text("property"),
        down_payment_cents: cents("down_payment"),
        desired_installment_cents: cents("installment"),
        message: text("message"),
        website: text("website"),
        consent: form.elements.namedItem("consent").checked,
        consent_version: Number(form.dataset.version),
        page_url: location.origin + location.pathname,
        campaign: params.get("utm_campaign"),
        utm_source: params.get("utm_source"),
        utm_medium: params.get("utm_medium"),
        utm_campaign: params.get("utm_campaign"),
        utm_term: params.get("utm_term"),
        utm_content: params.get("utm_content")
      })
    }).then(function (response) {
      if (response.ok) {
        form.reset();
        id = newId();
        show("Recebemos seus dados. Entraremos em contato em breve.");
      } else if (response.status === 422) {
        show("Confira o nome, o WhatsApp com DDD e o e-mail.");
      } else if (response.status === 429) {
        show("Muitos envios. Tente de novo mais tarde.");
      } else {
        show("Não foi possível enviar agora. Tente de novo mais tarde.");
      }
    }).catch(function () {
      show("Não foi possível enviar. Verifique sua conexão e tente de novo.");
    }).then(function () {
      button.disabled = false;
    });
  });
  button.disabled = false;
})();
</script>
```

- `__NOTICE__`: the `notice` of the API, then the links "Como o Imobflix trata os dados" (`/privacidade` of Imobflix) and, with `policy_url`, "Política de privacidade de {policy_name}" or only "Política de privacidade". Outside the label, new tab, underlined, in the color of the site, "(abre em nova aba)" in the accessible name. `notice` null: the line is not there at all, because the proof of that number says that nothing was shown. The name of the form never goes to the code.
- `__PROPERTY_LABEL__`: "Imóvel de interesse" (buy) or "Imóvel que quer vender" (sell).
- `__BUY_FIELDS__`, only for "Quero comprar", removed with its line for "Quero vender":

```html
<p><label>Entrada disponível em reais (opcional)<br><input name="down_payment" inputmode="decimal" maxlength="15"></label></p>
<p><label>Parcela desejada em reais (opcional)<br><input name="installment" inputmode="decimal" maxlength="15"></label></p>
```

- The button is `disabled` until the script runs. Without it (removed, or refused by the CSP of the site) the browser would send the form by GET and put personal data in the address.
- There are no ids, and each script takes the first form that is not `data-ready`, so that the code works twice on the same page.
- The trap field reaches the API as `website`. The person who fills it sees the same success text.
- `submission_id` changes only after a success, so a retry after a lost answer creates nothing twice.
- `page_url` leaves out the query string, which may carry personal data; the UTM fields go on their own.
- The answer never says whether the person already existed.

## Keyboard and screen readers

- Stage and label rows: Tab passes through the buttons in the order shown. After removing, focus goes to the next row, or to the heading.
- The code `textarea` is focusable and selects everything on focus. "Copiado" is announced politely.
- In the ready HTML: every field has a label, the message after sending receives focus, and the trap field is out of the Tab order and of screen readers.
