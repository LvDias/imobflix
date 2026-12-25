import type { LeadForm } from "../api/use-lead-forms";

const propertyLabels = { buy: "Imóvel de interesse", sell: "Imóvel que quer vender" };

const entities: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
const escapeHtml = (text: string) => text.replace(/[&<>"']/g, (character) => entities[character]);

const buyFields = `<p><label>Entrada disponível em reais (opcional)<br><input name="down_payment" inputmode="decimal" maxlength="15"></label></p>
<p><label>Parcela desejada em reais (opcional)<br><input name="installment" inputmode="decimal" maxlength="15"></label></p>
`;

const link = (href: string, text: string) =>
  `<a href="${escapeHtml(href)}" target="_blank" rel="noopener noreferrer" style="color:inherit;text-decoration:underline" aria-label="${escapeHtml(text)} (abre em nova aba)">${escapeHtml(text)}</a>`;

// Only what the API says that this number showed: without a notice, the proof of the lead says that there was none.
function noticeHtml({ notice, policy_url, policy_name }: Pick<LeadForm, "notice" | "policy_url" | "policy_name">, origin: string) {
  if (!notice) return "";
  const links = [link(`${origin}/privacidade`, "Como o Imobflix trata os dados")];
  if (policy_url) links.push(link(policy_url, `Política de privacidade${policy_name ? ` de ${policy_name}` : ""}`));
  return `<p><small>${escapeHtml(notice)}</small></p>\n<p><small>${links.join("<br>")}</small></p>\n`;
}

export function leadFormHtml(
  {
    key: savedKey,
    intent,
    consent_text,
    consent_version,
    notice,
    policy_url,
    policy_name,
  }: Pick<LeadForm, "key" | "intent" | "consent_text" | "consent_version" | "notice" | "policy_url" | "policy_name">,
  origin: string,
) {
  const key = escapeHtml(savedKey);
  const consent = escapeHtml(consent_text.trim()).replace(/\s*\n\s*/g, "<br>");
  return String.raw`<form method="post" data-url="${escapeHtml(origin)}/api/public/lead-forms/${key}/leads" data-version="${consent_version}">
<p><label>Nome<br><input name="name" autocomplete="name" maxlength="120" required></label></p>
<p><label>WhatsApp com DDD<br><input name="whatsapp" type="tel" autocomplete="tel" maxlength="30" required></label></p>
<p><label>E-mail (opcional)<br><input name="email" type="email" autocomplete="email" maxlength="254"></label></p>
<p><label>${propertyLabels[intent]} (opcional)<br><input name="property" maxlength="200"></label></p>
${intent === "buy" ? buyFields : ""}<p><label>Mensagem (opcional)<br><textarea name="message" rows="4" maxlength="2000"></textarea></label></p>
<div style="position:absolute;left:-9999px" aria-hidden="true"><label>Não preencha<input name="website" tabindex="-1" autocomplete="off"></label></div>
<p><label><input name="consent" type="checkbox" required> ${consent}</label></p>
${noticeHtml({ notice, policy_url, policy_name }, origin)}<p><button type="submit" disabled>Enviar</button></p>
<p role="status" tabindex="-1"></p>
</form>
<script>
(function () {
  var form = document.querySelector("form[data-url$='/${key}/leads']:not([data-ready])");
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
</script>`;
}
