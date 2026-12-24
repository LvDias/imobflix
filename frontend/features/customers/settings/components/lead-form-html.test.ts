import { expect, it } from "vitest";
import { toTags } from "@/components/shared/tags";
import { leadFormSchema, siteProblem, toSite } from "../schemas/lead-form";
import { leadFormHtml } from "./lead-form-html";

const key = "0193e0a0-0000-7000-8000-0000000000f1";
const form = { key, intent: "buy" as const, consent_text: "Autorizo o contato.", consent_version: 3 };
const origin = "https://app.exemplo.com.br";

it("has the address, the version and no blank line or &&", () => {
  const html = leadFormHtml(form, origin);
  expect(html).toContain(`<form method="post" data-url="${origin}/api/public/lead-forms/${key}/leads" data-version="3"`);
  expect(html).toContain("consent_version: Number(form.dataset.version)");
  expect(html).toContain(String.raw`.replace(/[.,]\d{1,2}$/, "").replace(/\D/g, "")`);
  expect(html).not.toMatch(/\n\s*\n|&&|__|\$\{/);
});

it("starts with the button off and repeats no id", () => {
  const html = leadFormHtml(form, origin);
  expect(html).toContain('<button type="submit" disabled>');
  expect(html).not.toMatch(/ id="| for="/);
  expect(html.indexOf("addEventListener")).toBeLessThan(html.lastIndexOf("button.disabled = false;"));
});

it("asks for money only from who wants to buy", () => {
  expect(leadFormHtml(form, origin)).toContain("Entrada disponível em reais (opcional)");
  expect(leadFormHtml(form, origin)).toContain("Imóvel de interesse (opcional)");
  const sell = leadFormHtml({ ...form, intent: "sell" }, origin);
  expect(sell).toContain("Imóvel que quer vender (opcional)");
  expect(sell).not.toContain("em reais");
  expect(sell).not.toMatch(/\n\s*\n/);
});

const notice = "Com o envio, também ficam guardados os dados.";
const policy_url = "https://exemplo.com.br/privacidade?a=1&b=2";

it("shows the notice and the links after the label, and only what the number showed", () => {
  const shown = (given: object) => {
    const page = new DOMParser().parseFromString(leadFormHtml({ ...form, ...given }, origin), "text/html");
    const box = page.querySelector("[name=consent]")!.closest("p")!;
    const links = [...page.querySelectorAll("a")];
    expect(links.every((link) => !link.closest("label"))).toBe(true);
    expect(links.every((link) => link.target === "_blank" && link.rel === "noopener noreferrer")).toBe(true);
    return { next: box.nextElementSibling?.textContent, links: links.map((link) => [link.textContent, link.getAttribute("href")]) };
  };
  const ours = ["Como o Imobflix trata os dados", `${origin}/privacidade`];
  expect(shown({ policy_url })).toEqual({ next: "Enviar", links: [] });
  expect(shown({ notice })).toEqual({ next: notice, links: [ours] });
  expect(shown({ notice, policy_url }).links).toEqual([ours, ["Política de privacidade", policy_url]]);
  expect(shown({ notice, policy_url, policy_name: "Ana Imóveis" }).links[1][0]).toBe("Política de privacidade de Ana Imóveis");
});

it("escapes the notice, the address and the public name, and never has the internal name", () => {
  const typed = `"><script>alert('x')</script>&`;
  const given = { ...form, name: "Nome interno", notice: typed, policy_url: `https://exemplo.com.br/${typed}`, policy_name: typed };
  const html = leadFormHtml(given, origin);
  expect(html.match(/<script>/g)).toHaveLength(1);
  expect(html).not.toContain("Nome interno");
  expect(html).not.toMatch(/\n\s*\n|&&/);
});

it.each([
  ["", null],
  [" https://exemplo.com.br/a?b=c ", "https://exemplo.com.br/a?b=c"],
  ["http://exemplo.com.br", undefined],
  ["javascript:alert(1)", undefined],
  ["exemplo.com.br", undefined],
  ["https://", undefined],
  ["HTTPS://exemplo.com.br", undefined],
])("reads the address of the policy: %s", (typed, kept) => {
  const { data, error } = leadFormSchema.shape.policy_url.safeParse(typed);
  expect(data).toBe(kept);
  expect(error?.issues[0].message).toBe(kept === undefined ? "Use um endereço que comece com https://." : undefined);
});

it.each([`"`, "'", "<", ">"])("refuses %s in the address of the policy, as the server does", (character) => {
  const { error } = leadFormSchema.shape.policy_url.safeParse(`https://exemplo.com.br/${character}x`);
  expect(error?.issues[0].message).toBe("Use um link sem aspas nem os sinais < e >.");
});

it("escapes the consent text and keeps its lines", () => {
  const consent_text = `</label><script>alert("x")</script> & 'y' $& $1\n\nOutra linha`;
  const html = leadFormHtml({ ...form, consent_text }, origin);
  expect(html).toContain(
    "&lt;/label&gt;&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt; &amp; &#39;y&#39; $&amp; $1<br>Outra linha</label>",
  );
  expect(html.match(/<script>/g)).toHaveLength(1);
});

it.each([
  ["https://www.Exemplo.com.br/contato?x=1#a", "https://www.exemplo.com.br"],
  ["https://exemplo.com.br:8443/", "https://exemplo.com.br:8443"],
  ["http://exemplo.com.br", undefined],
  ["www.exemplo.com.br", undefined],
  ["https://localhost", undefined],
])("keeps only the origin of %s", (typed, site) => {
  expect(toSite(typed)).toBe(site ?? typed);
  expect(siteProblem({ items: [], draft: typed })).toBe(site ? undefined : "Use um endereço que comece com https://");
});

it("sends a site that was typed and not added, and refuses the eleventh", () => {
  const values = { name: " Site ", intent: "buy", consent_text: "Autorizo.", policy_url: "" };
  const read = (sites: { items: string[]; draft: string }) => leadFormSchema.safeParse({ ...values, sites });
  expect(read({ items: [], draft: "https://a.com/x" }).data).toMatchObject({ name: "Site", sites: ["https://a.com"] });
  expect(read({ items: ["https://a.com"], draft: "https://a.com/x" }).data?.sites).toEqual(["https://a.com"]);
  expect(read(toTags([])).error?.issues[0].message).toBe("Preencha este campo.");
  const ten = Array.from({ length: 10 }, (_, index) => `https://site${index}.com`);
  expect(read(toTags(ten)).success).toBe(true);
  expect(read({ items: ten, draft: "https://b.com" }).error?.issues[0].message).toBe("Adicione no máximo 10 endereços.");
});
