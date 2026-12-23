# Settings: funnel, labels and site forms

Uses `phase-2-shared.md`. Criteria 19 to 23, 60 to 68.

## Rows added to Configurações

After "Membros", in this order:

| Row | Icon | Route | Description | Who sees it |
|---|---|---|---|---|
| Funil e etiquetas | `KanbanSquare` | `/configuracoes/funil` | "As etapas do quadro e as etiquetas." | `customer:read` |
| Formulários do site | `Globe` | `/configuracoes/formularios` | "Receba no quadro quem preenche o formulário do seu site." | `workspace:write` |

## Funil e etiquetas (`/configuracoes/funil`)

`h1` "Funil e etiquetas". Two cards, one column, `max-w-2xl`.

### Etapas

- `<ol>` with every stage. Novo, Fechado and Perdido have `Lock` + "Etapa fixa" and no buttons. The others: "Subir", "Descer", "Renomear", "Remover", each with the stage in its accessible name. No dragging: at most 20 items, and buttons serve everyone.
- "Subir" is `aria-disabled` right after Novo; "Descer", right before Fechado. Each click saves; the list goes back if it fails. Announces "{etapa}, posição 3 de 7.", and focus stays on the button.
- "Renomear" turns the row into an input with "Salvar" and "Cancelar". Errors: "Dê um nome à etapa.", "Use até 40 caracteres.", "Já existe uma etapa com este nome.".
- "Nova etapa" at the end: input + "Adicionar"; it enters right before Fechado. At 20: "O funil chegou a 20 etapas.".
- "Remover": `ConfirmDialog` "Remover a etapa {nome}?", "Ela sai do quadro.". 409: "Esta etapa tem 4 negócios. Mova-os para outra etapa antes de remover." with "Ver negócios" → `/negocios?ver=lista&etapa=…`.
- The stage with the internal mark of Documentação shows "A partir daqui, o cartão destaca o que falta para fechar.", whatever its name; removing it adds "O destaque do que falta para fechar passará a aparecer em todas as etapas.".
- Without `workspace:write`: read only, "Só o titular e os administradores mudam as etapas.".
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

**List:** name, "Quero comprar" / "Quero vender", site addresses, `Badge` "Ativo" / "Desligado". Buttons "Ver código", "Editar", "Desligar" or "Ligar", "Trocar chave". 360 px: cards. Empty: icon `Globe`, "Nenhum formulário ainda", "Novo formulário".

**New / edit** (`FormSheet`):

| Field | Notes |
|---|---|
| "Nome" | "Só você vê este nome." |
| "O que a pessoa quer?" | radios "Quero comprar" / "Quero vender" |
| "Endereços do site" | `TagField`; help: "Exemplo: https://www.seusite.com.br. Inclua com e sem www, se os dois funcionarem." Keeps only the origin and drops the path. Error: "Use um endereço que comece com https://" |
| "Texto de autorização" | textarea with the suggestion below; help: "A pessoa precisa marcar esta autorização para enviar. É o que permite guardar os dados dela (LGPD)." |

Suggested text **[confirmar]** with whoever writes the legal texts: "Autorizo o uso destes dados para falar comigo sobre imóveis por WhatsApp, telefone ou e-mail. Posso pedir a exclusão dos meus dados a qualquer momento."

After creating, the code opens. Editing the text or the intent of an existing form shows: "O código do site mudou. Copie e cole de novo. Enquanto isso, o formulário antigo continua funcionando." When the form is off: "O código do site mudou. Copie e cole de novo. O formulário está desligado: ligue para voltar a receber."

- **Desligar:** `ConfirmDialog` "Desligar este formulário?", "Quem tentar enviar verá uma mensagem de erro no seu site.".
- **Trocar chave:** `ConfirmDialog` "Trocar a chave deste formulário?", "O código que está no site para de funcionar agora. Você precisará colar o novo.". Then the new code opens.

**Ver código** (`FormSheet`): "Copiar código" ("Copiado"), the code in a read-only `textarea` (`font-mono text-xs`, label "Código do formulário"), and the steps: "1. Copie o código. 2. No WordPress, edite a página e adicione o bloco HTML personalizado. 3. Cole, publique e envie um teste." Note: "Se o formulário não enviar, o seu WordPress pode estar removendo scripts. Cole o código com um usuário administrador ou fale com quem cuida do site." If copying fails: "Não foi possível copiar. Selecione o texto e copie.".

States: loading 2 rows; error "Não foi possível carregar seus formulários."; 403 shared page; 409 and 429 shared.

## Ready HTML

Generated by the frontend; only the uppercase words between `__` change, all escaped for HTML. `__API__` is the origin of Imobflix. The JSON names are a proposal: the published OpenAPI wins. No blank lines and no `&&`, because some WordPress editors change them. It brings almost no style, so the site's own applies.

```html
<form id="imobflix-__KEY__" data-url="__API__/api/public/lead-forms/__KEY__/leads" data-version="__CONSENT_VERSION__">
<p><label for="imobflix-name-__KEY__">Nome</label><br><input id="imobflix-name-__KEY__" name="name" autocomplete="name" maxlength="120" required></p>
<p><label for="imobflix-whatsapp-__KEY__">WhatsApp com DDD</label><br><input id="imobflix-whatsapp-__KEY__" name="whatsapp" type="tel" autocomplete="tel" maxlength="30" required></p>
<p><label for="imobflix-email-__KEY__">E-mail (opcional)</label><br><input id="imobflix-email-__KEY__" name="email" type="email" autocomplete="email" maxlength="254"></p>
<p><label for="imobflix-property-__KEY__">__PROPERTY_LABEL__ (opcional)</label><br><input id="imobflix-property-__KEY__" name="property" maxlength="200"></p>
__BUY_FIELDS__
<p><label for="imobflix-message-__KEY__">Mensagem (opcional)</label><br><textarea id="imobflix-message-__KEY__" name="message" rows="4" maxlength="2000"></textarea></p>
<div style="position:absolute;left:-9999px" aria-hidden="true"><label for="imobflix-website-__KEY__">Não preencha</label><input id="imobflix-website-__KEY__" name="website" tabindex="-1" autocomplete="off"></div>
<p><input id="imobflix-consent-__KEY__" name="consent" type="checkbox" required> <label for="imobflix-consent-__KEY__">__CONSENT_TEXT__</label></p>
<p><button type="submit">Enviar</button></p>
<p role="status" tabindex="-1"></p>
</form>
<script>
(function () {
  var form = document.getElementById("imobflix-__KEY__");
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
})();
</script>
```

- `__PROPERTY_LABEL__`: "Imóvel de interesse" (buy) or "Imóvel que quer vender" (sell).
- `__BUY_FIELDS__`, only for "Quero comprar", removed with its line for "Quero vender":

```html
<p><label for="imobflix-down-payment-__KEY__">Entrada disponível em reais (opcional)</label><br><input id="imobflix-down-payment-__KEY__" name="down_payment" inputmode="decimal" maxlength="15"></p>
<p><label for="imobflix-installment-__KEY__">Parcela desejada em reais (opcional)</label><br><input id="imobflix-installment-__KEY__" name="installment" inputmode="decimal" maxlength="15"></p>
```

- The trap field reaches the API as `website`. The person who fills it sees the same success text.
- `submission_id` changes only after a success, so a retry after a lost answer creates nothing twice.
- `page_url` leaves out the query string, which may carry personal data; the UTM fields go on their own.
- The answer never says whether the person already existed.

## Keyboard and screen readers

- Stage and label rows: Tab passes through the buttons in the order shown. After removing, focus goes to the next row, or to the heading.
- The code `textarea` is focusable and selects everything on focus. "Copiado" is announced politely.
- In the ready HTML: every field has a label, the message after sending receives focus, and the trap field is out of the Tab order and of screen readers.
