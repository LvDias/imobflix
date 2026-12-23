import type { LeadForm } from "../api/use-lead-forms";

const propertyLabels = { buy: "Imóvel de interesse", sell: "Imóvel que quer vender" };

const entities: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
const escapeHtml = (text: string) => text.replace(/[&<>"']/g, (character) => entities[character]);

const buyFields = (key: string) => `<p><label for="imobflix-down-payment-${key}">Entrada disponível em reais (opcional)</label><br><input id="imobflix-down-payment-${key}" name="down_payment" inputmode="decimal" maxlength="15"></p>
<p><label for="imobflix-installment-${key}">Parcela desejada em reais (opcional)</label><br><input id="imobflix-installment-${key}" name="installment" inputmode="decimal" maxlength="15"></p>
`;

export function leadFormHtml(
  { key: savedKey, intent, consent_text, consent_version }: Pick<LeadForm, "key" | "intent" | "consent_text" | "consent_version">,
  origin: string,
) {
  const key = escapeHtml(savedKey);
  const consent = escapeHtml(consent_text.trim()).replace(/\s*\n\s*/g, "<br>");
  return String.raw`<form id="imobflix-${key}" data-url="${escapeHtml(origin)}/api/public/lead-forms/${key}/leads" data-version="${consent_version}">
<p><label for="imobflix-name-${key}">Nome</label><br><input id="imobflix-name-${key}" name="name" autocomplete="name" maxlength="120" required></p>
<p><label for="imobflix-whatsapp-${key}">WhatsApp com DDD</label><br><input id="imobflix-whatsapp-${key}" name="whatsapp" type="tel" autocomplete="tel" maxlength="30" required></p>
<p><label for="imobflix-email-${key}">E-mail (opcional)</label><br><input id="imobflix-email-${key}" name="email" type="email" autocomplete="email" maxlength="254"></p>
<p><label for="imobflix-property-${key}">${propertyLabels[intent]} (opcional)</label><br><input id="imobflix-property-${key}" name="property" maxlength="200"></p>
${intent === "buy" ? buyFields(key) : ""}<p><label for="imobflix-message-${key}">Mensagem (opcional)</label><br><textarea id="imobflix-message-${key}" name="message" rows="4" maxlength="2000"></textarea></p>
<div style="position:absolute;left:-9999px" aria-hidden="true"><label for="imobflix-website-${key}">Não preencha</label><input id="imobflix-website-${key}" name="website" tabindex="-1" autocomplete="off"></div>
<p><input id="imobflix-consent-${key}" name="consent" type="checkbox" required> <label for="imobflix-consent-${key}">${consent}</label></p>
<p><button type="submit">Enviar</button></p>
<p role="status" tabindex="-1"></p>
</form>
<script>
(function () {
  var form = document.getElementById("imobflix-${key}");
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
</script>`;
}
