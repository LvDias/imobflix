import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import type { CustomerParts, DepartingCustomer, DeparturePreview, HeldDeal } from "../api/use-departure";
import { amountsText, reasonText } from "./departure-texts";
import { LeavePage } from "./leave-page";
import { RemovePage } from "./remove-page";

const broker = ["customer:read", "customer:write", "customer:document"];
const admin = [...broker, "customer:manage", "member:write"];
const proposal: HeldDeal["reasons"][number] = { reason: "proposal", recorded_on: "2026-12-10", ended_on: null, ended_as: null };
const held: HeldDeal = {
  id: "retido",
  property_title: "Casa Exemplo",
  contact: { id: "bia", name: "Bia Inventada" },
  customer_is_mine: true,
  is_seen: true,
  reasons: [proposal],
};
const none = { data: [], total: 0 };
const noProperties: DeparturePreview["properties"] = { goes: none, held: none, stays: none, removed: 0, leaves_private_notes: false };
const base: DeparturePreview = {
  properties: noProperties,
  version: "marca",
  goes: { customers: 12, deals: 8 },
  held: { customers: 1, deals: 1 },
  stays: { customers: 5, deals: 3 },
  held_until: "2027-03-23",
  hold_days: 90,
  documents_kept_until: null,
  is_delivery_paused: false,
  attended_by_colleagues: 0,
  removed_customers: 0,
  held_deals: [held],
  held_customers: [{ id: "bia", name: "Bia Inventada", other_deals: [{ id: "outro", property_title: null }], other_deals_total: 1 }],
  held_customers_total: 1,
  contestable_deals: [],
  contestable_total: 0,
  member: null,
  ownership_reviews: null,
};
const bia: DepartingCustomer = {
  id: "bia",
  name: "Bia Inventada",
  deals: 2,
  closed_deals: [{ property_title: "Lote Exemplo", closed_on: "2026-11-05" }],
  closed_deals_total: 1,
};

const lot = { id: "lote", code: "IM-0002", title: "Lote Exemplo", city: "Goiânia", has_rental_in_force: false };
const rented = { id: "casa", code: "IM-0007", title: "Casa Alugada", city: "Goiânia", has_rental_in_force: true };
const properties: DeparturePreview["properties"] = {
  goes: { data: [rented, lot], total: 130 },
  held: { data: [{ ...lot, id: "sala", code: "IM-0003" }], total: 1 },
  stays: { data: [{ ...rented, id: "loja", code: "IM-0004" }, { ...lot, id: "galpao", code: "IM-0005" }], total: 2 },
  removed: 1,
  leaves_private_notes: true,
};

let preview: DeparturePreview;
let parts: CustomerParts;
let asked: string[];
const refuse = (status: number) =>
  HttpResponse.json({ error: { code: "error", field: null, message: "Erro" } }, { status });

beforeEach(() => {
  preview = base;
  parts = { goes: [], stays: [], has_mixed_deal: false };
  asked = [];
  server.use(
    http.get("*/api/departure-preview", ({ request }) => {
      asked.push(new URL(request.url).search);
      return HttpResponse.json({ data: preview });
    }),
    http.get("*/api/departure-preview/customers", ({ request }) => {
      const { searchParams } = new URL(request.url);
      asked.push(`${searchParams.get("group")} ${searchParams.get("text") ?? ""}`.trim());
      return HttpResponse.json({ data: [bia], meta: { page: 1, per_page: 20, total: 1 } });
    }),
    http.get("*/api/departure-preview/customers/:id", () => HttpResponse.json({ data: parts })),
  );
});

const lineOf = (section: HTMLElement) => within(section).getAllByRole("button")[0];
// The section, with its closed line open.
async function opened(name: string) {
  const section = await screen.findByRole("region", { name });
  if (lineOf(section).getAttribute("aria-expanded") === "false") await userEvent.click(lineOf(section));
  return section;
}
const closedLines = () =>
  screen.getAllByRole("button", { expanded: false }).map((line) => {
    const named = line.getAttribute("aria-labelledby")?.split(" ") ?? [];
    return named.map((id) => document.getElementById(id)?.textContent).join(" ").replaceAll("\u00a0", " ");
  });

describe("the texts", () => {
  it.each([
    [{ customers: 0, deals: 0 }, "Nenhum cliente"],
    [{ customers: 1, deals: 0 }, "1 cliente"],
    [{ customers: 0, deals: 1 }, "1 negócio"],
    [{ customers: 12, deals: 8 }, "12 clientes e 8 negócios"],
  ])("counts %o", (amounts, text) => expect(amountsText(amounts)).toBe(text));

  const ended = (reason: "proposal" | "documentation", ended_as: "withdrawn" | "lost" | "removed") =>
    reasonText({ reason, recorded_on: "2026-12-01", ended_on: "2026-12-20", ended_as }, "Você");
  it("says each reason, and how the person ended it", () => {
    expect(reasonText(proposal, "Caio Teste")).toBe("Caio Teste registrou uma proposta em 10/12/2026.");
    expect(reasonText({ ...proposal, reason: "documentation" }, "Você")).toBe("Você pôs o negócio em Documentação em 10/12/2026.");
    expect(ended("proposal", "withdrawn")).toBe("Você registrou uma proposta e a retirou em 20/12/2026, há menos de 30 dias.");
    expect(ended("documentation", "withdrawn")).toMatch(/^Você pôs o negócio em Documentação e o tirou de lá em/);
    expect(ended("proposal", "lost")).toMatch(/e marcou o negócio como perdido em/);
    expect(ended("documentation", "removed")).toMatch(/e removeu o negócio em/);
  });
});

describe("leaving", () => {
  it("shows what goes, what is held and why, and what stays", async () => {
    renderSignedIn(<LeavePage />, broker, "agency");
    expect(await screen.findByText("12 clientes e 8 negócios que você vê")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Sair de Conta Exemplo" })).toBeInTheDocument();
    expect(screen.getByText("1 negócio, com 1 cliente seu")).toBeInTheDocument();
    expect(screen.getByText("Prazo da retenção: até o fim do dia 23/03/2027")).toBeInTheDocument();
    expect(screen.getByText("5 clientes que você atende e 3 negócios que você vê")).toBeInTheDocument();
    const deals = await opened("Negócios retidos");
    expect(deals).toHaveTextContent("Você registrou uma proposta em 10/12/2026.");
    expect(within(deals).getByRole("list", { name: /^Outros negócios de Bia Inventada/ })).toHaveTextContent(
      "Negócio sem imóvel definido",
    );
    expect(await opened("Clientes que vão com você")).toHaveTextContent(/fechado em 05\/11\/2026 fica na imobiliária/);
    expect(await opened("Clientes que ficam")).toHaveTextContent("2 negócios que você vê");
    expect(document.body).not.toHaveTextContent(/Pode haver outros|Mostrando/);
    expect(asked).toContain("");
  });

  it("closes the lists, reads none of them, and keeps in sight what has to be known before the button", async () => {
    const contested = { id: "perdido", property_title: "Loja", is_seen: true, contact: null, reason: "lost" as const, happened_on: "2026-12-20" };
    preview = {
      ...base,
      properties,
      removed_customers: 1,
      documents_kept_until: "2027-03-23",
      contestable_deals: [contested],
      contestable_total: 12,
    };
    renderSignedIn(<LeavePage />, broker, "agency");
    await screen.findByRole("region", { name: "Negócios retidos" });
    expect(closedLines()).toEqual([
      "Negócios retidos 1 negócio. Veja quais são e por que ficam.",
      "Clientes que vão com você 12 clientes. Veja o que vai e o que fica de cada um.",
      "Clientes que ficam 5 clientes que você atende.",
      "Imóveis que vão com você 130 imóveis. Há imóveis com locação em vigor, que por enquanto não chegam à sua conta.",
      "Imóveis que esperam 1 imóvel. Vai com você quando a retenção acabar.",
      "Imóveis que ficam 2 imóveis. Você deixa de ser o captador.",
      "Negócios que você pode contestar 12 negócios. Você contesta depois de sair, na página da sua saída.",
    ]);
    expect(asked).toEqual([""]);
    const button = screen.getByRole("button", { name: "Sair da imobiliária" });
    for (const text of [
      "1 imóvel removido não vai. Para levar, restaure antes de sair.",
      "As anotações internas dos imóveis ficam na imobiliária.",
      /^1 cliente que você tinha removido fica na imobiliária/,
      "Negócios fechados ficam na imobiliária. Dos clientes que vão para você, você guarda só o imóvel e a data.",
      /Crie até o fim do dia 23\/03\/2027/,
    ]) {
      const line = screen.getByText(text);
      expect(line).toBeVisible();
      expect(line.compareDocumentPosition(button)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    }
    expect(document.body).not.toHaveTextContent(/Bia Inventada|Casa Alugada/);
  });

  it("asks for the individual account in the last step only of who has none", async () => {
    preview = { ...base, documents_kept_until: "2027-03-23" };
    const { client } = renderSignedIn(<LeavePage />, broker, "agency");
    const date = /Você não tem conta individual: crie uma até o fim do dia 23\/03\/2027, ou os documentos e arquivos podem ser apagados\./;
    await userEvent.click(await screen.findByRole("button", { name: "Sair da imobiliária" }));
    expect(within(await screen.findByRole("dialog")).getByText(date)).toBeVisible();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    client.setQueryData(currentUserKey, (user: { workspaces: object[] } | undefined) => ({
      ...user,
      workspaces: [user?.workspaces[0], { id: "outra", name: "Conta da Bia", kind: "individual", role: "owner" }],
    }));
    await screen.findByText(/Os seus clientes vão para Conta da Bia/);
    await userEvent.click(screen.getByRole("button", { name: "Sair da imobiliária" }));
    expect(within(await screen.findByRole("dialog")).queryByText(date)).not.toBeInTheDocument();
  });

  it("says in the last step, without a date, that the customers wait for an individual account", async () => {
    const waits = /Você não tem conta individual: os seus clientes esperam até você criar uma\./;
    const first = renderSignedIn(<LeavePage />, broker, "agency");
    await userEvent.click(await screen.findByRole("button", { name: "Sair da imobiliária" }));
    expect(within(await screen.findByRole("dialog")).getByText(waits)).toBeVisible();
    first.unmount();
    // Nobody waits.
    const none = { customers: 0, deals: 0 };
    preview = { ...base, goes: none, held: none, held_deals: [], held_customers: [], held_until: null };
    renderSignedIn(<LeavePage />, broker, "agency");
    await userEvent.click(await screen.findByRole("button", { name: "Sair da imobiliária" }));
    expect(within(await screen.findByRole("dialog")).queryByText(waits)).not.toBeInTheDocument();
  });

  it("offers no list of customers that stay when only closed deals stay", async () => {
    preview = { ...base, stays: { customers: 0, deals: 2 } };
    renderSignedIn(<LeavePage />, broker, "agency");
    await screen.findByRole("region", { name: "Clientes que vão com você" });
    expect(screen.queryByRole("region", { name: "Clientes que ficam" })).not.toBeInTheDocument();
    expect(screen.getByText("Nenhum cliente que você atende e 2 negócios que você vê")).toBeVisible();
  });

  it.each([
    ["every customer held", { held: { customers: 1, deals: 1 } }, true],
    ["only deals that stay", { stays: { customers: 0, deals: 2 } }, true],
    ["nothing", {}, false],
  ])("tells the rule of the closed deals: %s", async (_, amounts, told) => {
    const none = { customers: 0, deals: 0 };
    preview = { ...base, goes: none, held: none, stays: none, held_deals: [], held_customers: [], ...amounts };
    renderSignedIn(<LeavePage />, broker, "agency");
    await screen.findByRole("button", { name: "Sair da imobiliária" });
    expect(screen.queryAllByText(/^Negócios fechados ficam na imobiliária/)).toHaveLength(told ? 1 : 0);
  });

  it.each([
    ["one rented, all listed", [rented, lot], 2, "2 imóveis. 1 com locação em vigor, que por enquanto não chega à sua conta."],
    ["two rented, all listed", [rented, { ...rented, id: "b" }], 2, "2 imóveis. 2 com locação em vigor, que por enquanto não chegam à sua conta."],
    ["none rented, all listed", [lot], 1, "1 imóvel."],
    ["all of the first ones rented", [rented], 130, "130 imóveis. Há imóveis com locação em vigor, que por enquanto não chegam à sua conta."],
    ["none rented among the first ones", [lot], 130, "130 imóveis. Nenhum com locação em vigor."],
  ])("never hides a rental in force behind the closed line: %s", async (_, data, total, summary) => {
    preview = { ...base, properties: { ...noProperties, goes: { data, total } } };
    renderSignedIn(<LeavePage />, broker, "agency");
    await screen.findByRole("region", { name: "Imóveis que vão com você" });
    expect(closedLines()).toContain(`Imóveis que vão com você ${summary}`);
  });

  it("says that a list failed where it was opened, with the number of the preview in its line", async () => {
    server.use(http.get("*/api/departure-preview/customers", () => refuse(400)));
    renderSignedIn(<LeavePage />, broker, "agency");
    const section = await opened("Clientes que vão com você");
    expect(await within(section).findByText("Não foi possível carregar estes clientes.")).toBeVisible();
    await userEvent.click(lineOf(section));
    expect(closedLines()).toContain("Clientes que vão com você 12 clientes. Veja o que vai e o que fica de cada um.");
  });

  it("only takes an individual account of the person for the way of the customers", async () => {
    const { client } = renderSignedIn(<LeavePage />, broker, "agency");
    expect(await screen.findByText(/Você ainda não tem conta individual/)).toBeInTheDocument();
    expect(screen.queryByText(/podem ser apagados/)).not.toBeInTheDocument();
    const accounts = (role: string) =>
      client.setQueryData(currentUserKey, (user: { workspaces: object[] } | undefined) => ({
        ...user,
        workspaces: [user?.workspaces[0], { id: "outra", name: "Conta da Bia", kind: "individual", role }],
      }));
    accounts("assistant");
    expect(await screen.findByText(/Você ainda não tem conta individual/)).toBeInTheDocument();
    accounts("owner");
    expect(await screen.findByText(/Os seus clientes vão para Conta da Bia/)).toBeInTheDocument();
  });

  it("does not leave the term as the end of a hold while the delivery is paused, to who leaves and to who removes", async () => {
    const text = "Enquanto a entrega está parada, a retenção não termina pelo prazo.";
    const first = renderSignedIn(<LeavePage />, broker, "agency");
    expect(await screen.findByText(/Prazo da retenção/)).toBeInTheDocument();
    expect(screen.queryByText(text)).not.toBeInTheDocument();
    first.unmount();
    preview = { ...base, is_delivery_paused: true };
    const second = renderSignedIn(<LeavePage />, broker, "agency");
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(
      screen.getByText(
        "A entrega está parada no momento: os seus clientes e imóveis saem da imobiliária, mas ainda não chegam à sua conta.",
      ),
    ).toBeInTheDocument();
    second.unmount();
    preview = { ...preview, member: { id: "membro-caio", name: "Caio Teste" } };
    renderSignedIn(<RemovePage memberId="membro-caio" />, admin, "agency");
    // The agency is the one that closes it, and its day does not wait.
    expect(await screen.findByText(`${text} Mas o negócio só pode ser fechado até o último dia.`)).toBeInTheDocument();
  });

  it("speaks of erasing what waits only when the API gives a date", async () => {
    preview = { ...base, documents_kept_until: "2027-03-23", held_deals: [], held: { customers: 0, deals: 0 }, held_until: null };
    renderSignedIn(<LeavePage />, broker, "agency");
    expect(await screen.findByText(/Crie até o fim do dia 23\/03\/2027/)).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Negócios retidos" })).not.toBeInTheDocument();
  });

  it("searches each list by itself, never with a CPF", async () => {
    renderSignedIn(<LeavePage />, broker, "agency");
    const going = within(await opened("Clientes que vão com você"));
    await userEvent.type(going.getByRole("searchbox"), "bia");
    await waitFor(() => expect(asked).toContain("goes bia"));
    await userEvent.clear(going.getByRole("searchbox"));
    await userEvent.type(going.getByRole("searchbox"), "529.982.247-25");
    expect(await going.findByText(/Busque pelo nome do cliente/)).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(asked.filter((text) => /\d{3}/.test(text))).toEqual([]);
    expect(asked).not.toContain("stays bia");
  });

  it("does not answer a search with the empty result of the one before", async () => {
    let release: (() => void) | undefined;
    server.use(
      http.get("*/api/departure-preview/customers", async ({ request }) => {
        const text = new URL(request.url).searchParams.get("text");
        if (text === "bi") await new Promise<void>((resolve) => (release = resolve));
        const data = text === "zz" ? [] : [bia];
        return HttpResponse.json({ data, meta: { page: 1, per_page: 20, total: data.length } });
      }),
    );
    renderSignedIn(<LeavePage />, broker, "agency");
    const going = within(await opened("Clientes que vão com você"));
    const search = going.getByRole("searchbox");
    await userEvent.type(search, "zz");
    expect(await going.findByText("Nenhum cliente com este nome.")).toBeInTheDocument();
    fireEvent.change(search, { target: { value: "bi" } });
    await waitFor(() => expect(release).toBeDefined());
    expect(going.queryByText(/^Nenhum cliente/)).not.toBeInTheDocument();
    release?.();
    expect(await going.findByRole("heading", { name: "Bia Inventada" })).toBeInTheDocument();
  });

  it("goes back to the last page that exists when the list gets shorter", async () => {
    let total = 21;
    server.use(
      http.get("*/api/departure-preview/customers", ({ request }) => {
        const page = Number(new URL(request.url).searchParams.get("page"));
        if (page === 2) total = 20;
        return HttpResponse.json({ data: page === 2 ? [] : [bia], meta: { page, per_page: 20, total } });
      }),
    );
    renderSignedIn(<LeavePage />, broker, "agency");
    const going = within(await opened("Clientes que vão com você"));
    await userEvent.click(await going.findByRole("button", { name: /próxima/i }));
    await waitFor(() => expect(going.queryByRole("button", { name: /próxima/i })).not.toBeInTheDocument());
    expect(going.getByRole("heading", { name: "Bia Inventada" })).toBeInTheDocument();
  });

  it.each([
    ["when the referrals are on and a customer goes", { has_referrals: true }, 1],
    ["when the only customer waits", { has_referrals: true, goes: { customers: 0, deals: 0 } }, 1],
    ["not when no customer goes", { has_referrals: true, goes: { customers: 0, deals: 0 }, held: { customers: 0, deals: 0 } }, 0],
    ["not while the referrals are off", {}, 0],
  ])("says when who referred goes: %s", async (_, more, times) => {
    preview = { ...base, ...more };
    const { unmount } = renderSignedIn(<LeavePage />, broker, "agency");
    await screen.findByRole("region", { name: "O que não vai com você" });
    expect(screen.queryAllByText("Quem indicou um cliente só vai com você, com a observação e o motivo de não valer, se só você registrou e se quem indicou também for.")).toHaveLength(times);
    unmount();
    preview = { ...preview, member: { id: "membro-caio", name: "Caio Teste" } };
    renderSignedIn(<RemovePage memberId="membro-caio" />, admin, "agency");
    await screen.findByRole("region", { name: "O que acontece" });
    expect(screen.queryAllByText("Quem indicou um cliente só vai para o corretor, com a observação e o motivo de não valer, se só ele registrou e se quem indicou também for.")).toHaveLength(times);
  });

  it.each([
    [true, 1],
    [undefined, 0],
  ])("says it in the sheet of a customer, without saying that there was one (%s)", async (has_referrals, times) => {
    parts = { ...parts, has_referrals };
    renderSignedIn(<LeavePage />, broker, "agency");
    await opened("Clientes que vão com você");
    await userEvent.click(await screen.findByRole("button", { name: "Ver o que vai e o que fica de Bia Inventada" }));
    const staying = within(await screen.findByRole("region", { name: "Fica na imobiliária" }));
    expect(staying.queryAllByText("Quem indicou o cliente, com a observação e o motivo de não valer, a não ser que só você tenha registrado e que essa pessoa também vá.")).toHaveLength(times);
  });

  it.each([
    ["the term, when something erases the copy", 30, 1],
    ["no term, when nothing does", null, 0],
    ["no term, from an API without the field", undefined, 0],
  ])("tells %s", async (_, agency_copy_days, times) => {
    parts = { ...parts, agency_copy_days };
    renderSignedIn(<LeavePage />, broker, "agency");
    await opened("Clientes que vão com você");
    await userEvent.click(await screen.findByRole("button", { name: "Ver o que vai e o que fica de Bia Inventada" }));
    const staying = within(await screen.findByRole("region", { name: "Fica na imobiliária" }));
    const term =
      "Fica na imobiliária, sem aparecer nas telas, e é apagado depois de 30 dias da saída do cliente, menos os dados que ficam guardados por causa de um negócio fechado e os textos e arquivos de negócios com outra pessoa.";
    expect(staying.queryAllByText(term)).toHaveLength(times);
    expect(staying.queryAllByText(/apagado/)).toHaveLength(times);
  });

  it("says that the term is longer for who is in a property or a rental, with Imóveis on", async () => {
    parts = { ...parts, agency_copy_days: 30 };
    renderSignedIn(<LeavePage />, broker, "agency", true);
    await opened("Clientes que vão com você");
    await userEvent.click(await screen.findByRole("button", { name: "Ver o que vai e o que fica de Bia Inventada" }));
    expect(await screen.findByText(/é apagado depois de 30 dias/)).toHaveTextContent(
      /Os dados de quem está ligado a um imóvel ou a uma locação ficam guardados por mais tempo\.$/,
    );
  });

  it("says field by field what goes and what stays, with the reason and no value", async () => {
    parts = {
      goes: [
        { document: { id: "arquivo", name: "rg.pdf", kind: "identity" }, field: null, changed_on: null, is_my_value: true },
        { field: "rg", document: null, changed_on: "2026-12-15", is_my_value: true },
        { field: "address", document: null, changed_on: "2026-10-15", is_my_value: false },
      ],
      stays: [
        { field: "profession", document: null, reason: "recorded_by_the_agency" },
        { document: { id: "misto", name: "renda.pdf", kind: "proof_of_income" }, field: null, reason: "names_someone_else" },
      ],
      has_mixed_deal: true,
    };
    renderSignedIn(<LeavePage />, broker, "agency");
    await opened("Clientes que vão com você");
    const button = await screen.findByRole("button", { name: "Ver o que vai e o que fica de Bia Inventada" });
    await userEvent.click(button);
    const sheet = within(await screen.findByRole("dialog", { name: "O que vai e o que fica" }));
    const [first, second, third, fourth] = within(await sheet.findByRole("region", { name: "Vai com você" })).getAllByRole("listitem");
    expect(first).toHaveTextContent("Nome, WhatsApp, e-mail e o histórico que você registrou");
    expect(second).toHaveTextContent("A imobiliária alterou em 15/12/2026. Vai o valor que você tinha registrado.");
    expect(third).toHaveTextContent("A imobiliária alterou em 15/10/2026. Vai o valor atual.");
    expect(fourth).toHaveTextContent("rg.pdf (RG ou CNH)");
    const staying = sheet.getByRole("region", { name: "Fica na imobiliária" });
    expect(staying).toHaveTextContent("ProfissãoPreenchido pela imobiliária");
    expect(staying).toHaveTextContent("O arquivo é de um negócio com outra pessoa, que não é sua cliente.");
    expect(sheet.getByText(/confira antes de usar/)).toBeInTheDocument();
    await userEvent.tab();
    expect(sheet.getByRole("region", { name: "O que vai e o que fica" })).toHaveFocus();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(button).toHaveFocus());
  });

  it("names neither the property nor the customer of a deal the person no longer opens", async () => {
    const contested = { id: "perdido", property_title: null, is_seen: false, contact: null, reason: "lost" as const, happened_on: "2026-12-20" };
    preview = {
      ...base,
      goes: { customers: 1, deals: 0 },
      held: { customers: 0, deals: 101 },
      held_deals: [{ ...held, is_seen: false, property_title: null, contact: null, customer_is_mine: false }],
      held_customers: [],
      held_customers_total: 0,
      contestable_deals: [contested],
      contestable_total: 1,
    };
    renderSignedIn(<LeavePage />, broker, "agency");
    expect(await screen.findByText("1 cliente e nenhum negócio que você vê")).toBeInTheDocument();
    for (const name of ["Negócios retidos", "Negócios que você pode contestar"]) {
      const deals = await opened(name);
      expect(deals).toHaveTextContent("Negócio que você não acompanha mais");
      expect(deals).toHaveTextContent("Cliente que você não atende mais");
      expect(deals).not.toHaveTextContent("sem imóvel definido");
    }
    expect(await opened("Negócios retidos")).toHaveTextContent("Mostrando 1 de 101.");
  });

  // The API sends nothing about what the person could not open: the sheet has the same words whatever the counts are.
  it("has the same sheet with and without data that the person could not open", async () => {
    const sheetText = async (stays: DeparturePreview["stays"]) => {
      preview = { ...base, stays };
      const view = renderSignedIn(<LeavePage />, broker, "agency");
      await opened("Clientes que vão com você");
      await userEvent.click(await screen.findByRole("button", { name: /^Ver o que vai/ }));
      const sheet = await screen.findByRole("dialog", { name: "O que vai e o que fica" });
      await within(sheet).findByText("Pode haver outros dados que você não via. Eles também ficam na imobiliária.");
      const text = sheet.textContent;
      view.unmount();
      return text;
    };
    expect(await sheetText({ customers: 0, deals: 0 })).toBe(await sheetText({ customers: 5, deals: 3 }));
  });

  it("lists the properties that go, wait and stay, and what of them is left behind", async () => {
    preview = { ...base, properties };
    renderSignedIn(<LeavePage />, broker, "agency");
    const going = await opened("Imóveis que vão com você");
    expect(within(going).getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
      "Casa AlugadaIM-0007, GoiâniaIM-0007 tem uma locação em vigor. Por enquanto, ele não chega à sua conta. A imobiliária deixa de ver a locação.",
      "Lote ExemploIM-0002, Goiânia",
    ]);
    expect(going).toHaveTextContent("Mostrando 2 de 130.");
    expect(await opened("Imóveis que esperam")).toHaveTextContent(/Vão com você quando a retenção acabar.*IM-0003/);
    const staying = await opened("Imóveis que ficam");
    expect(staying).toHaveTextContent(/com arquivos e autorização\. Você deixa de ser o captador\./);
    // It stays with the property: nothing to warn about.
    expect(staying).not.toHaveTextContent("locação");
    for (const text of [
      "130 imóveis",
      "1 imóvel",
      "2 imóveis em que você é captador",
      "As anotações internas dos imóveis ficam na imobiliária.",
      "1 imóvel removido não vai. Para levar, restaure antes de sair.",
    ]) expect(screen.getByText(text)).toBeInTheDocument();
  });

  it("says nothing of properties to who looks after none", async () => {
    renderSignedIn(<LeavePage />, broker, "agency");
    await opened("Clientes que vão com você");
    expect(document.body).not.toHaveTextContent(/imóve(l|is) (que|removid)|\d imóve|anotações internas/);
  });

  it("asks nothing in an individual account, nor for the owner", async () => {
    const individual = renderSignedIn(<LeavePage />, broker);
    expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
    individual.unmount();
    const { client } = renderSignedIn(<LeavePage />, broker, "agency");
    client.setQueryData(currentUserKey, (user: { workspace: object } | undefined) => ({
      ...user,
      workspace: { ...user?.workspace, role: "owner" },
    }));
    expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
  });
});

describe("removing", () => {
  const caio = { id: "membro-caio", name: "Caio Teste" };

  it("speaks of the person, and never of an individual account", async () => {
    preview = {
      ...base,
      member: caio,
      attended_by_colleagues: 2,
      removed_customers: 1,
      ownership_reviews: { total: 3, repeated: 1 },
      held_deals: [{ ...held, customer_is_mine: false }],
    };
    renderSignedIn(<RemovePage memberId={caio.id} />, admin, "agency");
    expect(await screen.findByRole("heading", { level: 1, name: "Remover Caio Teste" })).toBeInTheDocument();
    expect(asked).toEqual(["?member_id=membro-caio"]);
    expect(screen.getByText("Até o fim do dia 23/03/2027, pelo prazo de 90 dias que Caio Teste aceitou")).toBeInTheDocument();
    expect(screen.getByText(/^2 clientes que saem são atendidos/)).toBeInTheDocument();
    expect(screen.getByText(/^1 cliente que Caio Teste tinha removido continua/)).toBeInTheDocument();
    expect(screen.getByText(/ainda não foram revisados. 1 parece repetido/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Revisar quem trouxe" })).toHaveAttribute("href", "/clientes/revisar?pessoa=membro-caio");
    const deals = await opened("Negócios retidos");
    expect(deals).toHaveTextContent("Caio Teste registrou uma proposta em 10/12/2026.");
    expect(deals).toHaveTextContent("O negócio continua aqui mesmo depois do prazo.");
    expect(within(deals).getByRole("link", { name: "Bia Inventada" })).toHaveAttribute("href", "/clientes/bia");
    expect(document.body).not.toHaveTextContent(/conta individual/i);
  });

  it("speaks of the properties of the person, and of the ones left without a captor", async () => {
    preview = { ...base, member: caio, properties: { ...properties, removed: 2 } };
    renderSignedIn(<RemovePage memberId={caio.id} />, admin, "agency");
    expect(await opened("Imóveis que saem da imobiliária")).toHaveTextContent("Lote Exemplo");
    expect(await opened("Imóveis que saem da imobiliária")).toHaveTextContent("Por enquanto, ele não chega à conta do corretor.");
    expect(await opened("Imóveis que esperam")).toHaveTextContent("Saem da imobiliária quando a retenção acabar.");
    expect(await opened("Imóveis que ficam")).toHaveTextContent("com o filtro “Sem captador”");
    expect(screen.getByText("2 imóveis sem captador")).toBeInTheDocument();
    expect(screen.getByText("2 imóveis que Caio Teste removeu não saem. Só Caio Teste pode restaurar, e só antes da saída.")).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/Imóveis que vão com você|você é captador/);
  });

  it("closes the lists, and says in their lines what the agency stops seeing and what is left without a captor", async () => {
    preview = { ...base, member: caio, properties };
    renderSignedIn(<RemovePage memberId={caio.id} />, admin, "agency");
    await screen.findByRole("region", { name: "Negócios retidos" });
    expect(closedLines()).toEqual([
      "Negócios retidos 1 negócio. Veja quais são e por que ficam.",
      "Imóveis que saem da imobiliária 130 imóveis. Há imóveis com locação em vigor, que a imobiliária deixa de ver.",
      "Imóveis que esperam 1 imóvel. Sai da imobiliária quando a retenção acabar.",
      "Imóveis que ficam 2 imóveis. Ficam sem captador.",
    ]);
    const happens = screen.getByRole("region", { name: "O que acontece" });
    expect(happens).toHaveTextContent("1 imóvel que Caio Teste removeu não sai. Só Caio Teste pode restaurar, e só antes da saída.");
    expect(happens).toHaveTextContent("As anotações internas dos imóveis ficam na imobiliária.");
  });

  it("shows the other deals of a held customer, which leave now", async () => {
    const [first] = base.held_customers;
    preview = {
      ...base,
      member: caio,
      held_customers: [{ ...first, other_deals: [{ id: "loja", property_title: "Loja Exemplo" }, ...first.other_deals], other_deals_total: 34 }],
      held_customers_total: 130,
    };
    renderSignedIn(<RemovePage memberId={caio.id} />, admin, "agency");
    const deals = await opened("Negócios retidos");
    const list = within(deals).getByRole("list", {
      name: "Outros negócios de Bia Inventada, que também saem da imobiliária agora:",
    });
    expect(within(list).getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
      "Loja Exemplo",
      "Negócio sem imóvel definido",
    ]);
    expect(deals).toHaveTextContent("Mostrando 2 de 34.");
    expect(deals).toHaveTextContent("Mostrando 1 de 130.");
    expect(document.body).not.toHaveTextContent(/chegam com o cliente|que você vê/);
  });

  it("says nothing of other deals when there are none", async () => {
    preview = { ...base, member: caio, held_customers: [], held_customers_total: 0 };
    renderSignedIn(<RemovePage memberId={caio.id} />, admin, "agency");
    expect(await opened("Negócios retidos")).not.toHaveTextContent(/Outros negócios|Mostrando/);
  });

  it("says that a deal has no customer, in words for the agency", async () => {
    preview = { ...base, member: caio, held_deals: [{ ...held, contact: null, customer_is_mine: false }] };
    renderSignedIn(<RemovePage memberId={caio.id} />, admin, "agency");
    const deals = await opened("Negócios retidos");
    expect(deals).toHaveTextContent("Cliente que saiu da imobiliária ou sem cliente informado.");
    expect(deals).toHaveTextContent("O negócio continua aqui mesmo depois do prazo.");
    expect(deals).not.toHaveTextContent(/você não atende mais|Cliente da imobiliária/);
  });

  it("drops the preview when the person left meanwhile", async () => {
    preview = { ...base, member: caio };
    const { client } = renderSignedIn(<RemovePage memberId={caio.id} />, admin, "agency");
    await opened("Negócios retidos");
    server.use(http.get("*/api/departure-preview", () => refuse(404)));
    void client.invalidateQueries();
    expect(await screen.findByText("Esta pessoa já não faz parte da conta.")).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Negócios retidos" })).not.toBeInTheDocument();
  });

  it("says that the person already left, and refuses who cannot remove", async () => {
    server.use(http.get("*/api/departure-preview", () => refuse(404)));
    const gone = renderSignedIn(<RemovePage memberId={caio.id} />, admin, "agency");
    expect(await screen.findByText("Esta pessoa já não faz parte da conta.")).toBeInTheDocument();
    gone.unmount();
    renderSignedIn(<RemovePage memberId={caio.id} />, broker, "agency");
    expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
    expect(asked).toEqual([]);
  });
});
