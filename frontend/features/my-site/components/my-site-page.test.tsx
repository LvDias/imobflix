import { http, HttpResponse } from "msw";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { TemplateRow } from "@/features/broker-site/templates/template-row";
import { MySitePage } from "./my-site-page";
import { broker, newForm, newSite, readyForm, readySite, refuse, renderPanel, serveSite } from "./test-support";

vi.mock("next/navigation", () => ({ usePathname: () => "/meu-site", useRouter: () => ({}) }));
afterEach(() => void toast.dismiss());

const Template = () => <p>Linha do modelo</p>;
const open = () => renderPanel(<MySitePage Template={Template} />);
const button = (name: string | RegExp) => screen.findByRole("button", { name });
const click = async (name: string | RegExp) => userEvent.click(await button(name));
// The button of a step waits for the second press of a double click.
const next = async () => {
  const go = await button("Continuar");
  await waitFor(() => expect(go).toBeEnabled(), { timeout: 2000 });
  await userEvent.click(go);
};

describe("the first time", () => {
  it("goes through the four steps, saves each one, and turns the site on", async () => {
    const { sent } = serveSite({ site: newSite, form: newForm });
    open();
    expect(await screen.findByRole("heading", { level: 1, name: "Meu site" })).toBeInTheDocument();
    expect(screen.getByText("Etapa 1 de 4")).toBeInTheDocument();
    const address = screen.getByRole("textbox", { name: /Endereço do site, depois de .*\/corretor\// });
    expect(address).toHaveValue("ana-exemplo");
    await next();

    expect(await screen.findByRole("heading", { name: "Aparência" })).toHaveFocus();
    await userEvent.click(screen.getByRole("radio", { name: "Azul" }));
    expect(screen.getByRole("img", { name: "Foto para o site" })).toHaveAttribute("src", broker.photo_url);
    await userEvent.click(screen.getByRole("radio", { name: /^Usar no site/ }));
    await next();

    expect(await screen.findByRole("heading", { name: "Contato" })).toHaveFocus();
    expect(screen.getByRole("textbox", { name: "WhatsApp do site (opcional)" })).toHaveValue("");
    const consent = screen.getByRole("textbox", { name: "Texto da autorização" });
    expect((consent as HTMLTextAreaElement).value).toContain("Autorizo Ana Exemplo a guardar");
    await next();
    expect(await screen.findByText("Troque [seu contato] por um telefone ou e-mail.")).toBeInTheDocument();
    await userEvent.clear(consent);
    await userEvent.type(consent, "Autorizo. Contato: ana@exemplo.com.");
    await next();

    expect(await screen.findByRole("heading", { name: "Imóveis" })).toHaveFocus();
    expect(screen.queryByRole("button", { name: "Ligar site" })).not.toBeInTheDocument();
    await click("Pular por enquanto");
    expect(screen.getByText("Seu site está pronto para conferir.")).toBeInTheDocument();
    await click("Ligar site");
    expect(await screen.findByText(/a foto e nenhum imóvel por enquanto\./)).toBeInTheDocument();
    await click("Ligar");
    expect(await screen.findByText("Seu site está no ar.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("link", { name: /\/corretor\/ana-exemplo/ })).toHaveFocus());

    expect(sent.map(({ what }) => what)).toEqual(["/address", "", "/portrait", "/form", "/state"]);
    expect(sent[1].body).toEqual({ version: 1, accent: "blue", headline: null, whatsapp: null });
  });

  it("comes back to the first step not finished", async () => {
    serveSite({ site: { ...newSite, version: 1, address: "ana-exemplo" }, form: newForm });
    open();
    expect(await screen.findByText("Etapa 2 de 4")).toBeInTheDocument();
  });

  it("checks the address when leaving the field, never at each letter", async () => {
    serveSite({ site: newSite, form: newForm });
    const asked: string[] = [];
    server.events.on("request:start", ({ request }) => void (request.url.includes("availability") && asked.push(request.url)));
    open();
    const address = await screen.findByRole("textbox", { name: /Endereço do site/ });
    await userEvent.clear(address);
    await userEvent.type(address, "tomado");
    expect(asked).toEqual([]);
    await userEvent.tab();
    expect(await screen.findByText("Este endereço não está disponível. Tente outro.")).toBeInTheDocument();
    await userEvent.type(address, "-2");
    // It was said about the address before.
    expect(screen.queryByText("Este endereço não está disponível. Tente outro.")).not.toBeInTheDocument();
    expect(address).toHaveAccessibleDescription(/De 3 a 40 caracteres/);
    await userEvent.tab();
    expect(await screen.findByText("Este endereço está livre.")).toBeInTheDocument();
    expect(asked).toHaveLength(2);
    await userEvent.type(address, "-");
    await userEvent.tab();
    expect(await screen.findByText(/sem começar nem terminar com hífen/)).toBeInTheDocument();
    server.events.removeAllListeners();
  });

  it("says when somebody took the address meanwhile", async () => {
    serveSite({ site: newSite, form: newForm });
    server.use(http.put("*/api/site/address", () => refuse(409, "Este endereço não está disponível. Tente outro.", null, "refused")));
    open();
    const address = await screen.findByRole("textbox", { name: /Endereço do site/ });
    await userEvent.click(address);
    await userEvent.tab();
    await screen.findByText("Este endereço está livre.");
    await next();
    expect(await screen.findByText("Este endereço acabou de ser escolhido por outra pessoa. Tente outro.")).toBeInTheDocument();
    expect(address).toHaveFocus();
  });

  it("says that another address is one of the changes of the year, on the way back to the first step", async () => {
    const { sent } = serveSite({ site: newSite, form: newForm });
    open();
    const limit = /Você pode mudar até 5 vezes por ano\./;
    await screen.findByRole("textbox", { name: /Endereço do site/ });
    expect(screen.queryByText(limit)).not.toBeInTheDocument();
    await next();
    await screen.findByRole("heading", { name: "Aparência" });
    await click("Voltar");
    expect(await screen.findByText(limit)).toBeInTheDocument();
    // The same address goes on without being sent again.
    await next();
    await screen.findByRole("heading", { name: "Aparência" });
    expect(sent.map(({ what }) => what)).toEqual(["/address"]);
  });

  it("asks for one way to be reached, and with the form off leaves no text to finish", async () => {
    const { sent } = serveSite({ site: { ...newSite, version: 1, address: "ana-exemplo", accent: "blue" }, form: newForm });
    open();
    await userEvent.click(await screen.findByRole("checkbox", { name: "Receber pedidos pelo formulário" }));
    expect(screen.queryByRole("textbox", { name: "Texto da autorização" })).not.toBeInTheDocument();
    await next();
    expect(await screen.findByText(/Deixe pelo menos um jeito de falar com você/)).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "WhatsApp do site (opcional)" }), "62999990000");
    await next();
    await screen.findByRole("heading", { name: "Imóveis" });
    expect(sent.map(({ what }) => what)).toEqual(["", "/form"]);
    expect(sent[1].body).toMatchObject({ is_active: false, consent_text: expect.not.stringContaining("[") });
  });
});

describe("the contact with the form off", () => {
  const edit = async () => {
    await click(/^Contato/);
    await click("Editar Contato");
    return within(await screen.findByRole("dialog", { name: "Editar contato" }));
  };
  const turnOff = async (sheet: Awaited<ReturnType<typeof edit>>) =>
    userEvent.click(sheet.getByRole("checkbox", { name: "Receber pedidos pelo formulário" }));
  const save = async (sheet: Awaited<ReturnType<typeof edit>>) => userEvent.click(sheet.getByRole("button", { name: "Salvar" }));

  it("keeps on the page the text that saving would refuse, until it is finished", async () => {
    const { sent } = serveSite({ form: { ...readyForm, consent_text: "Peça por [seu telefone] ou [seu contato]." } });
    open();
    const sheet = await edit();
    await turnOff(sheet);
    const text = sheet.getByRole("textbox", { name: "Texto da autorização" });
    await save(sheet);
    expect(await sheet.findByText("Troque [seu telefone] pelo seu texto.")).toBeInTheDocument();
    expect(text).toHaveFocus();
    await userEvent.clear(text);
    await userEvent.type(text, "Peça por mim.");
    expect(text).toBeInTheDocument();
    await save(sheet);
    await screen.findByText("Dados salvos.");
    expect(sent.map(({ body }) => body)).toEqual([{ version: 2, is_active: false, consent_text: "Peça por mim.", policy_url: null }]);
  });

  it("keeps on the page an address of the policy that is not valid", async () => {
    const { sent } = serveSite();
    open();
    const sheet = await edit();
    await userEvent.type(sheet.getByRole("textbox", { name: /política de privacidade/ }), "exemplo.com");
    await turnOff(sheet);
    await save(sheet);
    expect(await sheet.findByText("Use um endereço que comece com https://.")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("puts the WhatsApp in each mark of the text, and shows it before the form is on again", async () => {
    const { sent } = serveSite({ form: { ...readyForm, consent_text: "Peça por [seu contato]. Exclusão: [seu contato]." } });
    open();
    const sheet = await edit();
    await turnOff(sheet);
    expect(sheet.queryByRole("textbox", { name: "Texto da autorização" })).not.toBeInTheDocument();
    await save(sheet);
    await screen.findByText("Dados salvos.");
    const filled = "Peça por (62) 99999-0000. Exclusão: (62) 99999-0000.";
    expect(sent.map(({ body }) => body)).toEqual([{ version: 2, is_active: false, consent_text: filled, policy_url: null }]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await click("Editar Contato");
    const again = within(await screen.findByRole("dialog", { name: "Editar contato" }));
    await turnOff(again);
    expect(again.getByRole("textbox", { name: "Texto da autorização" })).toHaveValue(filled);
  });

  it("says why the server did not let it be off", async () => {
    serveSite();
    const why = "Deixe pelo menos um jeito de falar com você: o WhatsApp ou o formulário.";
    server.use(http.put("*/api/site/form", () => refuse(422, why, "is_active", "validation_error")));
    open();
    const sheet = await edit();
    await turnOff(sheet);
    await save(sheet);
    expect(await sheet.findByText(why)).toBeInTheDocument();
  });
});

describe("the page after it", () => {
  it("says what each row has, with the one of the template", async () => {
    serveSite();
    open();
    expect(await screen.findByText("Ninguém vê o seu site.")).toBeInTheDocument();
    expect(screen.getByText("2 no site · 1 fora · 2 à venda · 1 para alugar")).toBeInTheDocument();
    expect(screen.getByText("Preto · sem foto")).toBeInTheDocument();
    expect(screen.getByText("Formulário ligado · (62) 99999-0000")).toBeInTheDocument();
    expect(screen.getByText("Linha do modelo")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Ver prévia/ })).toHaveAttribute("href", "/meu-site/previa");
  });

  it("has the row of the template in the same list, opened and closed with the others", async () => {
    serveSite();
    renderPanel(<MySitePage Template={TemplateRow} />);
    const row = await screen.findByRole("region", { name: "Modelo" });
    expect(row).toHaveTextContent("Vitrine");
    expect(row.parentElement).toContainElement(screen.getByRole("region", { name: "Contato" }));
    expect(within(row).queryByRole("link", { name: "Trocar modelo" })).not.toBeInTheDocument();
    await click("Abrir tudo");
    expect(within(row).getByRole("link", { name: "Trocar modelo" })).toHaveAttribute("href", "/meu-site/modelos");
    await click("Fechar tudo");
    expect(within(row).queryByRole("link", { name: "Trocar modelo" })).not.toBeInTheDocument();
  });

  it("turns off after a question", async () => {
    const { sent } = serveSite({ site: { ...readySite, state: "on" } });
    open();
    expect(await screen.findByText("No ar")).toBeInTheDocument();
    expect(screen.getByText(/O Google ainda não mostra/)).toBeInTheDocument();
    await click("Mais ações");
    await click("Desligar site");
    expect(await screen.findByText(/Os endereços param de abrir agora/)).toHaveTextContent("por até 1 hora");
    await click("Desligar");
    expect(await screen.findByText("Ninguém vê o seu site.")).toBeInTheDocument();
    expect(sent).toEqual([{ what: "/state", body: { is_on: false, version: 4 } }]);
  });

  it("shows each thing that is missing, also a mark left in a text, and leads to it", async () => {
    serveSite({
      site: { ...readySite, missing: ["photo"] },
      form: { ...readyForm, consent_text: "Peça por [seu contato]." },
      profile: { presentation: "Sou de [sua cidade]." },
    });
    open();
    expect(await screen.findByText("Falta para ligar:")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ligar site" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Foto do perfil" })).toHaveAttribute("href", "/configuracoes/perfil?etapa=identificacao");
    expect(screen.getByRole("link", { name: /Apresentação, que ainda tem \[sua cidade\]/ })).toBeInTheDocument();
    await click(/Texto da autorização, que ainda tem \[seu contato\]/);
    expect(await screen.findByRole("dialog", { name: "Editar contato" })).toBeInTheDocument();
  });

  it("after the missing thing is solved, goes back to the state of the site", async () => {
    serveSite({ form: { ...readyForm, consent_text: "Peça por [seu contato]." } });
    open();
    await click(/Texto da autorização, que ainda tem \[seu contato\]/);
    const sheet = await screen.findByRole("dialog", { name: "Editar contato" });
    const text = within(sheet).getByRole("textbox", { name: "Texto da autorização" });
    await userEvent.clear(text);
    await userEvent.type(text, "Peça por ana@exemplo.com.");
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sheet).not.toBeInTheDocument());
    expect(await button("Ligar site")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Estado do site" })).toHaveFocus());
  });

  it.each([
    [{ status: "suspended" }, "O CRECI do seu perfil está suspenso."],
    [{ status: "cancelled" }, "O CRECI do seu perfil está cancelado."],
    [{ type: "intern" }, "O CRECI de estagiário não permite anunciar em nome próprio."],
    [{ status: null }, "Falta completar o CRECI no seu perfil."],
    [{ number: null }, "Falta o CRECI no seu perfil."],
  ])("says why it is out of the air: %o", async (creci, reason) => {
    serveSite({ site: { ...readySite, state: "closed", missing: ["creci"] }, profile: { creci: { ...broker.creci, ...creci } } });
    open();
    expect(await screen.findByText("Fora do ar")).toBeInTheDocument();
    expect(screen.getByText(reason)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Conferir CRECI" })).toHaveAttribute("href", "/configuracoes/perfil?etapa=creci");
  });

  it.each([
    ["not_asked", "Falta pedir a conferência do seu CRECI."],
    ["waiting", "O pedido de conferência do seu CRECI está na fila da nossa equipe."],
    ["data_changed", "Você mudou os dados que a nossa equipe conferiu. A conferência do CRECI não vale mais."],
    ["refused", "Não conseguimos conferir o seu CRECI. O motivo está no seu perfil."],
    ["suspended", "A conferência do seu CRECI foi suspensa. O motivo está no seu perfil."],
    [null, "O seu CRECI precisa de uma conferência aprovada pela nossa equipe. Fale com o suporte."],
  ])("says that the check of the CRECI took it out of the air: %s", async (state, reason) => {
    const check = state === null ? null : { state, is_barred: true, missing: [], history: [] };
    serveSite({ site: { ...readySite, state: "closed", missing: ["creci_check"] }, check });
    open();
    expect(await screen.findByText("Fora do ar")).toBeInTheDocument();
    expect(screen.getByText(reason)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Conferir CRECI" })).toHaveAttribute("href", "/configuracoes/perfil?etapa=creci");
  });

  it("says when a backup turned it off", async () => {
    serveSite({ site: { ...readySite, off_reason: "restore" } });
    open();
    expect(await screen.findByText(/voltou para uma cópia de segurança/)).toBeInTheDocument();
  });

  it("without an answer, says that nobody knows and reads the state again", async () => {
    const { change } = serveSite();
    server.use(
      http.put("*/api/site/state", () => {
        change({ state: "on" });
        return HttpResponse.error();
      }),
    );
    open();
    await click("Ligar site");
    await click("Ligar");
    expect(await screen.findByText("No ar")).toBeInTheDocument();
    expect(screen.queryByText("Ninguém vê o seu site.")).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Estado do site" })).toHaveFocus());
  });

  it("keeps the doubt in sight while the state is the same", async () => {
    serveSite();
    server.use(http.put("*/api/site/state", () => HttpResponse.error()));
    open();
    await click("Ligar site");
    await click("Ligar");
    expect(await screen.findByText(/Não deu para confirmar se o site foi ligado\. Confira o estado acima/)).toBeInTheDocument();
  });

  it("reads again after a conflict, and saves over what is there now", async () => {
    const { change, sent } = serveSite();
    open();
    await click(/Aparência/);
    await click("Editar Aparência");
    const sheet = await screen.findByRole("dialog", { name: "Editar aparência" });
    change({ headline: "De outro aparelho" });
    await userEvent.click(within(sheet).getByRole("radio", { name: "Verde" }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    await userEvent.click(await within(sheet).findByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(within(sheet).getByRole("textbox", { name: /Frase de abertura/ })).toHaveValue("De outro aparelho"));
    await userEvent.click(within(sheet).getByRole("radio", { name: "Verde" }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sheet).not.toBeInTheDocument());
    expect(sent.at(-1)?.body).toMatchObject({ accent: "green", headline: "De outro aparelho", version: 5 });
  });

  it("when only the photo is refused, the next try goes on from the colour already saved", async () => {
    const { sent } = serveSite();
    let tries = 0;
    server.use(http.put("*/api/site/portrait", () => (tries++ === 0 ? refuse(429, "Aguarde", null, "rate_limited") : undefined)));
    open();
    await click(/Aparência/);
    await click("Editar Aparência");
    const sheet = await screen.findByRole("dialog");
    await userEvent.click(within(sheet).getByRole("radio", { name: "Verde" }));
    await userEvent.click(within(sheet).getByRole("radio", { name: /^Usar no site/ }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    expect(await within(sheet).findByText(/Muitas tentativas/)).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sheet).not.toBeInTheDocument());
    expect(sent).toEqual([
      { what: "", body: { version: 4, accent: "green", headline: null, whatsapp: "+5562999990000" } },
      { what: "/portrait", body: { version: 5, is_used: true } },
    ]);
  });

  it("without changes left, says when the address may change", async () => {
    serveSite({ site: { ...readySite, address_changes_left: 0, next_address_change_on: "2027-03-05" } });
    open();
    await click(/^Endereço/);
    await click("Alterar Endereço");
    expect(await screen.findByText(/5 vezes nos últimos 12 meses\. Vai poder mudar de novo em 05\/03\/2027\./)).toBeInTheDocument();
  });

  it("closes the sheet after the last change, and says the limit only when it is opened again", async () => {
    serveSite({ site: { ...readySite, address_changes_left: 1 } });
    open();
    await click(/^Endereço/);
    await click("Alterar Endereço");
    const sheet = within(await screen.findByRole("dialog", { name: "Alterar endereço" }));
    await userEvent.type(sheet.getByRole("textbox", { name: /Endereço do site/ }), "-2");
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("Dados salvos.")).toBeInTheDocument();
    await click("Alterar Endereço");
    expect(await screen.findByText(/Você já mudou o endereço 5 vezes/)).toBeInTheDocument();
  });

  it("says the limit of changes when another device took the last one", async () => {
    serveSite();
    const limit = "Você já mudou o endereço 5 vezes nos últimos 12 meses. Vai poder mudar de novo em 05/03/2027.";
    server.use(http.put("*/api/site/address", () => refuse(409, limit, null, "refused")));
    open();
    await click(/^Endereço/);
    await click("Alterar Endereço");
    const sheet = within(await screen.findByRole("dialog", { name: "Alterar endereço" }));
    const address = sheet.getByRole("textbox", { name: /Endereço do site/ });
    await userEvent.type(address, "-2");
    await userEvent.tab();
    await sheet.findByText("Este endereço está livre.");
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByText(limit)).toBeInTheDocument();
    expect(sheet.queryByText(/acabou de ser escolhido/)).not.toBeInTheDocument();
  });

  it("offers the new photo of the profile", async () => {
    const old = { url: "/api/site/preview/portrait/160", width: 160, height: 160 };
    const { sent } = serveSite({ site: { ...readySite, portrait: { images: [old], is_outdated: true } } });
    open();
    await click(/Aparência/);
    expect(screen.getByRole("img", { name: "Sua foto no site" })).toHaveAttribute("src", old.url);
    expect(screen.getByRole("img", { name: "Foto nova do seu perfil" })).toHaveAttribute("src", broker.photo_url);
    expect(screen.getByText(/Depois da troca, quem já abriu o site pode ver a anterior por até 1 hora\./)).toBeInTheDocument();
    await click("Usar a nova");
    await waitFor(() => expect(screen.queryByText(/A foto do seu perfil mudou/)).not.toBeInTheDocument());
    expect(sent).toEqual([{ what: "/portrait", body: { version: 4, is_used: true } }]);
  });
});

it.each([
  ["changed in another device", () => refuse(409, "Mudou", null, "conflict"), /Sua alteração não foi salva/],
  ["too many tries", () => refuse(429, "Aguarde", null, "rate_limited"), /Muitas tentativas/],
  ["no answer", () => HttpResponse.error(), /Não deu para confirmar a troca da foto/],
])("says why the new photo was not taken: %s", async (_why, answer, text) => {
  serveSite({ site: { ...readySite, portrait: { images: [], is_outdated: true } } });
  server.use(http.put("*/api/site/portrait", answer));
  open();
  await click(/Aparência/);
  await click("Usar a nova");
  expect(await screen.findByText(text)).toBeInTheDocument();
});

it("when somebody turns it off, is a page that does not exist", async () => {
  serveSite();
  server.use(http.get("*/api/site", () => refuse(404, "Não encontrado", null, "not_found")), http.get("*/api/me", () => refuse(500)));
  open();
  expect(await screen.findByRole("heading", { level: 1, name: "Página não encontrada" })).toBeInTheDocument();
});

it("offers to try again when it does not load", async () => {
  serveSite();
  server.use(http.get("*/api/site/form", () => refuse(429, "Aguarde"), { once: true }));
  open();
  expect(await screen.findByText("Não foi possível carregar o seu site.")).toBeInTheDocument();
  await click("Tentar novamente");
  expect(await screen.findByText("Ninguém vê o seu site.")).toBeInTheDocument();
});
