import { Activity } from "react";
import { onlineManager } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it } from "vitest";
import { DeparturesBlock } from "@/features/customers/agenda/components/home-blocks";
import { freezePage } from "@/components/shared/freeze-page";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import type { DepartedProperty, FoundCustomer, MemberDeparture, MyDeparture, SettledDeal } from "../api/use-record";
import { MemberDeparturePage } from "./member-departure-page";
import { MemberDeparturesPage } from "./member-departures-page";
import { MemberDeparturesLink, WhoLeftHint } from "./member-departures-link";
import { MyDeparturePage } from "./my-departure-page";
import { MyDeparturesCard } from "./my-departures-card";
import { MyDeparturesPage } from "./my-departures-page";

const noItems: components["schemas"]["ErasureItemsDto"] = { properties: [], erased_property_authorizations: [], erased_rental_files: [], leaving_units: [], kept_property_authorizations: [], kept_property_files: [], kept_property_photos: [] };
const noIds = { erased_property_ids: [], erased_authorization_ids: [], erased_rental_file_ids: [], leaving_unit_ids: [], leaving_reservation_ids: [] };

const admin = ["customer:read", "customer:write", "customer:manage", "member:write"];
const mine: MyDeparture = {
  id: "saida",
  agency_name: "Imobiliária Exemplo",
  left_on: "2026-12-20",
  was_removed: false,
  hold_days: 90,
  held_deals: 1,
  commissions_to_answer: 1,
  open_requests: 0,
  without_commission: 0,
  customers_arrived: 0,
  customers_waiting: 0,
  documents_erased_customers: 0,
  documents_until_customers: 0,
  properties_arrived: 0,
  properties_total: 0,
  is_delivery_paused: false,
  is_late: false,
};
const theirs: MemberDeparture = {
  id: "saida",
  member_name: "Caio Teste",
  left_on: "2026-12-20",
  was_removed: true,
  ended_by_name: "Ana Exemplo",
  hold_days: 90,
  held_deals: 1,
  without_commission: 1,
  contests_to_answer: 1,
  deals_to_answer: 2,
};
const held: SettledDeal = {
  deal_id: "retido",
  property_title: "Casa Exemplo",
  customer_name: "Bia I.",
  is_seen: true,
  has_left: false,
  takes_commission: true,
  hold: { state: "in_progress", until: "2027-03-20", ended_on: null, reasons: ["proposal"] },
  in_agency: { can_open: true, has_assignee: false, waits_for_agency: false },
  commission: null,
  contest: null,
  contestable: null,
};
const commission = {
  id: "comissao",
  value: { amount_cents: 910_000, percentage: null },
  recorded_on: "2026-12-21",
  answer: null,
  answered_on: null,
};
const lost: SettledDeal = {
  ...held,
  deal_id: "perdido",
  property_title: "Lote Exemplo",
  customer_name: "Davi T.",
  takes_commission: false,
  hold: null,
  contestable: { reason: "lost", on: "2026-12-10" },
};
const waiting = (deal: SettledDeal) => ({ ...deal, in_agency: { ...deal.in_agency!, waits_for_agency: true } });
const contest = { contested_on: "2026-12-22", reason: "Eu levei a proposta.", asked: null, answer: null, answered_on: null };

let deals: SettledDeal[];
let properties: DepartedProperty[];
let sent: { path: string; body: unknown }[];
let refuse: (() => Response) | undefined;
let found: FoundCustomer[];
let items: typeof noItems;
const list = (data: unknown[]) => HttpResponse.json({ data, meta: { page: 1, per_page: 20, total: data.length } });
const refused = (message: string) =>
  HttpResponse.json({ error: { code: "refused", field: null, message } }, { status: 409 });

beforeEach(() => {
  deals = [held];
  properties = [];
  sent = [];
  refuse = undefined;
  items = noItems;
  found = [{ departure_id: "saida", contact_id: "bia", broker_name: "Caio Teste", left_on: "2026-12-20" }];
  server.use(
    http.get("*/api/departures", () => list([mine])),
    http.get("*/api/departures/:id", () => HttpResponse.json({ data: mine, deals, properties })),
    http.get("*/api/departures/:id/requests", () => HttpResponse.json({ data: [] })),
    http.get("*/api/contacts/bia/erasure-items", () => HttpResponse.json({ data: items })),
    http.get("*/api/broker-requests", () => HttpResponse.json({ data: [] })),
    http.get("*/api/member-departures", () => list([theirs])),
    http.get("*/api/member-departures/:id", () => HttpResponse.json({ data: theirs, deals, properties })),
    http.post("*/api/member-departures/search", async ({ request }) => {
      sent.push({ path: "search", body: await request.json() });
      return refuse?.() ?? HttpResponse.json({ data: found });
    }),
    http.post("*/api/member-departures/:id/customers/:contact/requests", async ({ request, params }) => {
      sent.push({ path: `${params.id}/${params.contact}`, body: await request.json() });
      return refuse?.() ?? new HttpResponse(null, { status: 204 });
    }),
    ...["departures", "member-departures"].map((side) =>
      http.post(`*/api/${side}/:id/deals/:deal/:action`, async ({ request, params }) => {
        sent.push({ path: `${side}/${params.deal}/${params.action}`, body: await request.json() });
        return refuse?.() ?? new HttpResponse(null, { status: 204 });
      }),
    ),
  );
});

function holdPost(action: string) {
  let release = () => {};
  const waiting = new Promise<void>((resolve) => (release = resolve));
  server.use(http.post(`*/api/*/:id/deals/:deal/${action}`, () => waiting.then(() => new HttpResponse(null, { status: 204 }))));
  return release;
}

const region = (name: string) => screen.findByRole("region", { name });
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const confirm = async (name: string) =>
  userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name }));
const openMine = () => renderSignedIn(<><MyDeparturePage id="saida" /><Toaster /></>, []);
const openTheirs = (permissions = admin) =>
  renderSignedIn(<><MemberDeparturePage id="saida" /><Toaster /></>, permissions, "agency");

describe("the properties of a departure", () => {
  const both = [{ code: "IM-0002", has_left: true }, { code: "IM-0003", has_left: false }];
  const lines = async (name: string) =>
    within(await region(name)).getAllByRole("listitem").map(({ textContent }) => textContent);

  it("are only codes for who left, and nothing for who had none", async () => {
    const none = openMine();
    await region("Negócios retidos");
    expect(screen.queryByRole("region", { name: "Seus imóveis" })).not.toBeInTheDocument();
    none.unmount();
    properties = both;
    openMine();
    expect(await lines("Seus imóveis")).toEqual(["IM-0002: ainda não chegou", "IM-0003: espera um negócio retido terminar"]);
  });

  it.each([
    ["who manages them", [...admin, "property:read", "property:manage"], true, 1],
    ["who does not", [...admin, "property:read"], true, 0],
    ["nobody with Imóveis off", [...admin, "property:read", "property:manage"], false, 0],
  ])("lead %s to the ones without a captor", async (_, permissions, isOn, links) => {
    properties = both;
    renderSignedIn(<MemberDeparturePage id="saida" />, permissions, "agency", isOn);
    expect(await lines("Imóveis")).toEqual(["IM-0002: saiu da imobiliária", "IM-0003: espera um negócio retido terminar"]);
    // The same words with one that waits and one that left.
    expect(screen.getByText(/^Quando um imóvel sai da imobiliária, ele some das telas\./)).toBeInTheDocument();
    const found = screen.queryAllByRole("link", { name: "Ver imóveis sem captador" });
    expect(found.map((link) => link.getAttribute("href"))).toEqual(
      Array(links).fill("/imoveis?captador=ninguem&situacao=todas"),
    );
  });
});

describe("the departures of the person", () => {
  it("are in Segurança only for who left an agency, or when that could not be read", async () => {
    const { unmount } = renderSignedIn(<MyDeparturesCard />, []);
    expect(await screen.findByRole("link", { name: "Ver saídas" })).toHaveAttribute("href", "/configuracoes/seguranca/saidas");
    unmount();
    server.use(http.get("*/api/departures", () => list([])));
    const none = renderSignedIn(<MyDeparturesCard />, []);
    await waitFor(() => expect(none.client.isFetching()).toBe(0));
    expect(screen.queryByText("Suas saídas")).not.toBeInTheDocument();
    none.unmount();
    server.use(http.get("*/api/departures", () => HttpResponse.json({}, { status: 500 })));
    renderSignedIn(<MyDeparturesCard />, []);
    expect(await screen.findByText("Suas saídas")).toBeInTheDocument();
  });

  it("are not in Segurança after a failed read while departures are turned off", async () => {
    server.use(http.get("*/api/departures", () => HttpResponse.json({}, { status: 500 })));
    const { client } = renderSignedIn(<MyDeparturesCard />, []);
    act(() => void client.setQueryData(currentUserKey, (user: object | undefined) => ({ ...user, departures_enabled: false })));
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(screen.queryByText("Suas saídas")).not.toBeInTheDocument();
  });

  it("are not in Segurança when the server does not know them", async () => {
    server.use(http.get("*/api/departures", () => HttpResponse.json({}, { status: 404 })));
    const { client } = renderSignedIn(<MyDeparturesCard />, []);
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(screen.queryByText("Suas saídas")).not.toBeInTheDocument();
  });

  it("closes the question when a read brings another commission", async () => {
    deals = [{ ...held, commission }];
    const { client } = openMine();
    await press("Aceitar: comissão de Bia I.");
    await screen.findByRole("alertdialog");
    deals = [{ ...held, commission: { ...commission, id: "outra", value: { amount_cents: 100_000, percentage: null } } }];
    await act(() => client.refetchQueries({ queryKey: ["customers", "departure-record"] }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() =>
      expect(screen.getByText("A comissão mudou. Confira e responda de novo.").closest("[tabindex='-1']")).toHaveFocus(),
    );
    expect(sent).toEqual([]);
  });

  it("leaves the focus where the person types when the page is read again after that", async () => {
    deals = [{ ...held, commission }];
    const { client } = openMine();
    await press("Aceitar: comissão de Bia I.");
    await screen.findByRole("alertdialog");
    const another = { ...commission, id: "outra", value: { amount_cents: 100_000, percentage: null } };
    deals = [{ ...held, commission: another }];
    await act(() => client.refetchQueries({ queryKey: ["customers", "departure-record"] }));
    const alert = await screen.findByText("A comissão mudou. Confira e responda de novo.");
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    const search = screen.getByLabelText("CPF, CNPJ ou WhatsApp inteiro");
    await userEvent.type(search, "529");
    deals = [{ ...held, customer_name: "Bia Inventada", commission: another }];
    await act(() => client.refetchQueries({ queryKey: ["customers", "departure-record"] }));
    expect(await screen.findByText("Bia Inventada")).toBeInTheDocument();
    expect(alert).toBeInTheDocument();
    expect(search).toHaveFocus();
  });

  it("takes the focus again when the commission changes a second time with the question open", async () => {
    deals = [{ ...held, commission }];
    const { client } = openMine();
    const change = async (id: string, amount_cents: number) => {
      await press("Aceitar: comissão de Bia I.");
      const question = await screen.findByRole("alertdialog");
      await waitFor(() => expect(question).toContainElement(document.activeElement as HTMLElement));
      deals = [{ ...held, commission: { ...commission, id, value: { amount_cents, percentage: null } } }];
      await act(() => client.refetchQueries({ queryKey: ["customers", "departure-record"] }));
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
      await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
      return screen.getByText("A comissão mudou. Confira e responda de novo.");
    };
    const first = await change("segunda", 100_000);
    expect(first.closest("[tabindex='-1']")).toHaveFocus();
    const second = await change("terceira", 200_000);
    expect(second).not.toBe(first);
    expect(second.closest("[tabindex='-1']")).toHaveFocus();
    expect(sent).toEqual([]);
  });

  it("shows the answer to a commission that was recorded and then lost", async () => {
    deals = [{ ...held, commission }];
    openMine();
    await press("Aceitar: comissão de Bia I.");
    refuse = () => {
      deals = [{ ...held, commission: { ...commission, answer: "accepted", answered_on: "2026-12-23" } }];
      return HttpResponse.error() as Response;
    };
    await confirm("Aceitar");
    const unsure = "Não deu para confirmar se a resposta foi enviada. Verifique sua conexão e confira se ela aparece aqui antes de repetir.";
    expect(await screen.findByText(unsure)).toBeVisible();
    expect(screen.getByText("Você aceitou em 23/12/2026.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aceitar: comissão de Bia I." })).not.toBeInTheDocument();
    expect(screen.queryByText("Resposta enviada.")).not.toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it("says that an answer may have been sent without waiting for the network, and then shows it", async () => {
    deals = [{ ...held, commission }];
    const { client } = openMine();
    await press("Aceitar: comissão de Bia I.");
    const back = loseNetworkIn(client, "*/api/departures/:id");
    refuse = () => {
      deals = [{ ...held, commission: { ...commission, answer: "accepted", answered_on: "2026-12-23" } }];
      return HttpResponse.error() as Response;
    };
    await confirm("Aceitar");
    const alert = (await screen.findByText(/^Não deu para confirmar se a resposta foi enviada\./)).closest("[tabindex='-1']");
    await waitFor(() => expect(alert).toHaveFocus());
    expect(onlineManager.isOnline()).toBe(false);
    expect(screen.getByRole("button", { name: "Aceitar: comissão de Bia I." })).toHaveAttribute("aria-disabled", "false");
    back();
    expect(await screen.findByText("Você aceitou em 23/12/2026.")).toBeInTheDocument();
    expect(alert).toHaveFocus();
  });

  it("keeps the contest of another deal open when an answer is late", async () => {
    deals = [held, lost];
    const release = holdPost("contest");
    openMine();
    await press("Contestar a retenção: Bia I.");
    await userEvent.type(screen.getByLabelText("Motivo"), "Primeiro.");
    await press("Enviar contestação");
    await press("Cancelar");
    await press("Descartar");
    await press("Contestar e pedir comissão: Davi T.");
    await userEvent.type(await screen.findByLabelText("Motivo"), "Segundo.");
    release();
    expect(await screen.findByText("Contestação enviada.")).toBeInTheDocument();
    expect(screen.getByLabelText("Motivo")).toHaveValue("Segundo.");
  });

  it("lists each one, with what waits", async () => {
    renderSignedIn(<MyDeparturesPage />, []);
    expect(await screen.findByText("1 coisa esperando você")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver saída de Imobiliária Exemplo, em 20/12/2026" })).toHaveAttribute(
      "href",
      "/configuracoes/seguranca/saidas/saida",
    );
  });

  it("shows a held deal, and answers its commission only after the question", async () => {
    deals = [{ ...held, commission }];
    openMine();
    expect(await screen.findByRole("heading", { level: 1, name: "Sua saída de Imobiliária Exemplo" })).toBeInTheDocument();
    const group = await region("Negócios retidos");
    expect(group).toHaveTextContent("Em andamento");
    expect(group).toHaveTextContent("Até o fim do dia 20/03/2027");
    await press("Comissão para responder: Bia I.");
    expect(within(group).getByRole("heading", { name: "Casa Exemplo" })).toHaveFocus();
    await press("Aceitar: comissão de Bia I.");
    expect(await screen.findByRole("alertdialog", { name: "Aceitar a comissão?" })).toHaveAccessibleDescription(
      "No negócio de Bia I.: R$ 9.100,00. O Imobflix só registra a resposta: não faz pagamento. A imobiliária vê a sua resposta.",
    );
    expect(sent).toEqual([]);
    deals = [{ ...held, commission: { ...commission, answer: "accepted", answered_on: "2026-12-23" } }];
    await confirm("Aceitar");
    expect(await screen.findByText("Você aceitou em 23/12/2026.")).toBeInTheDocument();
    expect(sent).toEqual([
      { path: "departures/retido/commission-answer", body: { commission_id: "comissao", answer: "accepted" } },
    ]);
    expect(screen.queryByRole("region", { name: "Esperando você" })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Casa Exemplo" })).toHaveFocus());
  });

  it("says that another commission was recorded, and shows it", async () => {
    deals = [{ ...held, commission }];
    openMine();
    await press("Não concordo: comissão de Bia I.");
    refuse = () => refused("A imobiliária registrou outra comissão.");
    deals = [{ ...held, commission: { ...commission, id: "outra", value: { amount_cents: null, percentage: "2.5000" } } }];
    await confirm("Não concordo");
    const alert = await screen.findByText("A imobiliária registrou outra comissão.");
    expect(alert.closest("[tabindex='-1']")).toHaveFocus();
    expect(screen.getByText("2,5% dos honorários")).toBeInTheDocument();
  });

  it("contests a hold with a reason, and keeps the text when it is refused", async () => {
    openMine();
    await press("Contestar a retenção: Bia I.");
    await press("Enviar contestação");
    expect(await screen.findByText("Conte o motivo.")).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText("Motivo"), "Eu levei a proposta.");
    refuse = () => refused("A retenção deste negócio já terminou.");
    await press("Enviar contestação");
    expect(await screen.findByText("A retenção deste negócio já terminou.")).toBeInTheDocument();
    expect(screen.getByLabelText("Motivo")).toHaveValue("Eu levei a proposta.");
    refuse = undefined;
    deals = [{ ...held, contest }];
    await press("Enviar contestação");
    expect(await screen.findByText("Você contestou em 22/12/2026. Esperando a imobiliária.")).toBeInTheDocument();
    expect(sent.at(-1)).toEqual({ path: "departures/retido/contest", body: { reason: "Eu levei a proposta." } });
    expect(screen.queryByRole("button", { name: /^Contestar/ })).not.toBeInTheDocument();
  });

  it("asks for a commission of a deal that the agency ended before", async () => {
    deals = [lost];
    openMine();
    expect(await region("Negócios encerrados pela imobiliária antes da sua saída")).toHaveTextContent(
      "Marcado como perdido em 10/12/2026",
    );
    await press("Contestar e pedir comissão: Davi T.");
    await userEvent.type(await screen.findByLabelText("Motivo"), "Eu trouxe.");
    await press("Enviar contestação");
    expect(await screen.findByText("Escolha valor ou porcentagem.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Porcentagem dos honorários" }));
    await userEvent.type(screen.getByLabelText("Porcentagem"), "101");
    await press("Enviar contestação");
    expect(await screen.findByText("Use mais de 0 e até 100.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.clear(screen.getByLabelText("Porcentagem"));
    await userEvent.type(screen.getByLabelText("Porcentagem"), "2,5");
    await press("Enviar contestação");
    await waitFor(() =>
      expect(sent).toEqual([
        { path: "departures/perdido/contest", body: { reason: "Eu trouxe.", commission: { percentage: "2.5" } } },
      ]),
    );
  });

  it("does not say the property of a deal the person could not open, and says when a reason was not kept", async () => {
    deals = [{ ...held, is_seen: false, property_title: null, customer_name: null, contest: { ...contest, reason: null } }];
    openMine();
    expect(await screen.findByText("Negócio que você não acompanha mais")).toBeInTheDocument();
    expect(
      screen.getByText("O texto não foi guardado, porque os dados de um cliente deste negócio foram apagados."),
    ).toBeInTheDocument();
  });

  it("does not exist for anyone else", async () => {
    server.use(http.get("*/api/departures/:id", () => HttpResponse.json({}, { status: 404 })));
    openMine();
    expect(await screen.findByText("Saída não encontrada")).toBeInTheDocument();
  });
});

describe("who left, for the agency", () => {
  it("is only for owner and administrator, and asks nothing for the others", async () => {
    let asked = 0;
    server.use(http.get("*/api/member-departures", () => (asked++, list([theirs]))));
    const { unmount } = renderSignedIn(<MemberDeparturesPage />, ["customer:read"], "agency");
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    expect(asked).toBe(0);
    unmount();
    renderSignedIn(<MemberDeparturesPage />, admin, "agency");
    const row = (await screen.findByText("Caio Teste")).closest("li")!;
    for (const text of ["Saiu em 20/12/2026", "1 negócio retido", "Esperam por você: 2", "Comissão pendente", "Contestação para responder"]) {
      expect(row).toHaveTextContent(text);
    }
  });

  it("puts each deal in its group, with a link only to what can be opened", async () => {
    const gone = { ...held, deal_id: "foi", property_title: null, customer_name: null, hold: null, has_left: true, in_agency: { can_open: false, has_assignee: true, waits_for_agency: false } };
    const stays = { ...held, deal_id: "fica", property_title: "Sala Exemplo", customer_name: "Eva T.", hold: null, in_agency: { can_open: true, has_assignee: true, waits_for_agency: true } };
    const alone = { ...stays, deal_id: "sozinho", customer_name: "Rui T.", takes_commission: false, in_agency: { can_open: true, has_assignee: false, waits_for_agency: false } };
    const settledOne = { ...stays, deal_id: "certo", commission: { ...commission, answer: "accepted" as const }, in_agency: { can_open: true, has_assignee: true, waits_for_agency: false } };
    deals = [settledOne, alone, held, stays, { ...gone, takes_commission: false }];
    openTheirs();
    expect(await screen.findByText("Saiu em 20/12/2026. Removido por Ana Exemplo.")).toBeInTheDocument();
    expect(await region("Negócios retidos")).toHaveTextContent("Sem responsável");
    expect(screen.getByRole("link", { name: "Ver negócios sem responsável" })).toHaveAttribute("href", "/negocios?responsavel=ninguem");
    expect(within(await region("Esperam por você")).getAllByRole("heading", { level: 3 }).map((title) => title.textContent)).toEqual(["Sala Exemplo"]);
    expect(screen.getAllByRole("heading", { level: 2 }).map((title) => title.textContent)).toEqual([
      "Esperam por você",
      "Clientes que Caio Teste trouxe",
      "Sem responsável",
      "Negócios retidos",
      "Outros negócios da imobiliária",
      "Negócios que saíram com o corretor",
    ]);
    for (const name of [
      "Outros negócios da imobiliária 2 negócios · 1 sem responsável",
      "Negócios que saíram com o corretor 1 negócio",
    ]) {
      expect(screen.getByRole("button", { name, expanded: false })).toBeInTheDocument();
    }
    expect(screen.queryByRole("link", { name: "Ver negócio de Rui T." })).not.toBeInTheDocument();
    await press(/^Outros negócios da imobiliária/);
    expect(screen.getByRole("link", { name: "Ver negócio de Rui T." })).toBeVisible();
    const left = await region("Negócios que saíram com o corretor");
    expect(left).toHaveTextContent("Negócio sem imóvel definido");
    expect(within(left).queryByRole("link")).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver negócio de Bia I." })).toHaveAttribute("href", "/negocios/retido");
  });

  it("records a commission, and offers no other after it was accepted", async () => {
    openTheirs();
    await press("Registrar comissão: Bia I.");
    await userEvent.click(await screen.findByRole("radio", { name: "Valor" }));
    await userEvent.type(screen.getByLabelText("Valor em reais"), "9.100,00");
    deals = [{ ...held, commission: { ...commission, answer: "accepted", answered_on: "2026-12-23" } }];
    await press("Salvar");
    expect(await screen.findByText("R$ 9.100,00 · aceita em 23/12/2026")).toBeInTheDocument();
    expect(sent).toEqual([{ path: "member-departures/retido/commission", body: { commission: { amount_cents: 910_000 }, replaces_id: null } }]);
    expect(screen.queryByRole("button", { name: /comissão: Bia/ })).not.toBeInTheDocument();
  });

  it("keeps a hold after a contest, and answers a commission asked for", async () => {
    deals = [
      waiting({ ...held, contest }),
      waiting({ ...lost, contest: { ...contest, reason: null, asked: { amount_cents: null, percentage: "2.5000" } } }),
    ];
    openTheirs();
    await press("Manter retido: Bia I.");
    await confirm("Manter retido");
    await waitFor(() => expect(sent).toEqual([{ path: "member-departures/retido/contest-answer", body: { answer: "kept" } }]));
    const contested = await region("Esperam por você");
    expect(contested).toHaveTextContent("Caio Teste contestou em 22/12/2026 e pediu 2,5% dos honorários.");
    expect(contested).toHaveTextContent("O texto não foi guardado");
    await press("Recusar: Davi T.");
    deals = [deals[0]!, { ...deals[1]!, in_agency: lost.in_agency, contest: { ...deals[1]!.contest!, answer: "refused", answered_on: "2026-12-23" } }];
    await confirm("Recusar");
    expect(await screen.findByText("A imobiliária recusou em 23/12/2026.")).toBeInTheDocument();
    // It is over, in a group that was closed: open now, with the focus on it.
    await waitFor(() => expect(screen.getByRole("heading", { name: "Lote Exemplo" })).toHaveFocus());
    expect(within(await region("Outros negócios da imobiliária")).getByRole("heading", { name: "Lote Exemplo" })).toBeVisible();
    await waitFor(() =>
      expect(sent.at(-1)).toEqual({ path: "member-departures/perdido/contest-answer", body: { answer: "refused" } }),
    );
  });

  it("replaces only the commission it showed, and shows another one before it is replaced", async () => {
    deals = [{ ...held, commission }];
    openTheirs();
    await press("Alterar comissão: Bia I.");
    const sheet = within(await screen.findByRole("dialog", { name: "Alterar comissão" }));
    expect(sheet.getByText("R$ 9.100,00 · esperando resposta")).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("radio", { name: "Valor" }));
    await userEvent.type(sheet.getByLabelText("Valor em reais"), "100,00");
    deals = [{ ...held, commission: { ...commission, id: "outra", value: { amount_cents: 200_000, percentage: null } } }];
    refuse = () => refused("Outra pessoa mudou esta comissão. Confira antes de salvar.");
    await press("Salvar");
    const alert = await sheet.findByText("Outra pessoa mudou esta comissão. Confira antes de salvar.");
    expect(alert.closest("[tabindex='-1']")).toHaveFocus();
    expect(sheet.getByText("R$ 2.000,00 · esperando resposta")).toBeInTheDocument();
    expect(alert.closest("[tabindex='-1']")).toHaveTextContent(
      "Agora ela é R$ 2.000,00 · esperando resposta. Se você salvar, a sua entra no lugar.",
    );
    expect(sheet.getByLabelText("Valor em reais")).toHaveValue("100,00");
    refuse = undefined;
    await press("Salvar");
    expect(await screen.findByText("Comissão registrada.")).toBeInTheDocument();
    const body = { commission: { amount_cents: 10_000 } };
    expect(sent.map(({ body }) => body)).toEqual([
      { ...body, replaces_id: "comissao" },
      { ...body, replaces_id: "outra" },
    ]);
  });

  it.each([
    ["recorded", true],
    ["not recorded", false],
  ])("says that a commission may have been recorded when the answer is lost, and which one is there (%s)", async (_, isRecorded) => {
    const mine = { ...commission, id: "minha", value: { amount_cents: 10_000, percentage: null } };
    deals = [{ ...held, commission }];
    openTheirs();
    await press("Alterar comissão: Bia I.");
    const sheet = within(await screen.findByRole("dialog", { name: "Alterar comissão" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Valor" }));
    await userEvent.type(sheet.getByLabelText("Valor em reais"), "100,00");
    refuse = () => {
      if (isRecorded) deals = [{ ...held, commission: mine }];
      return HttpResponse.error() as Response;
    };
    await press("Salvar");
    const unsure = "Não deu para confirmar se a comissão foi registrada. Verifique sua conexão e confira o negócio antes de repetir.";
    expect(await sheet.findByText(unsure)).toBeInTheDocument();
    expect(sheet.getByText(`${isRecorded ? "R$ 100,00" : "R$ 9.100,00"} · esperando resposta`)).toBeInTheDocument();
    expect(sheet.queryAllByText("Agora ela é R$ 100,00 · esperando resposta. Se você salvar, a sua entra no lugar.")).toHaveLength(isRecorded ? 1 : 0);
    expect(sheet.getByLabelText("Valor em reais")).toHaveValue("100,00");
    refuse = undefined;
    await press("Salvar");
    await waitFor(() => expect(sent.at(-1)?.body).toMatchObject({ replaces_id: isRecorded ? "minha" : "comissao" }));
  });

  it("does not show the commission of before as the current one when the network goes away with the answer", async () => {
    deals = [{ ...held, commission }];
    openTheirs();
    await press("Alterar comissão: Bia I.");
    const sheet = within(await screen.findByRole("dialog", { name: "Alterar comissão" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Valor" }));
    await userEvent.type(sheet.getByLabelText("Valor em reais"), "100,00");
    refuse = () => {
      deals = [{ ...held, commission: { ...commission, id: "minha", value: { amount_cents: 10_000, percentage: null } } }];
      onlineManager.setOnline(false);
      return HttpResponse.error() as Response;
    };
    try {
      await press("Salvar");
      expect(await sheet.findByText("Não foi possível carregar a comissão atual.")).toBeInTheDocument();
      expect(sheet.getByText(/^Não deu para confirmar se a comissão foi registrada\./)).toBeInTheDocument();
      expect(sheet.queryByText("Comissão registrada")).not.toBeInTheDocument();
    } finally {
      act(() => onlineManager.setOnline(true));
    }
    await press("Tentar novamente");
    expect(await sheet.findByText("R$ 100,00 · esperando resposta")).toBeInTheDocument();
    expect(sheet.getByLabelText("Valor em reais")).toHaveValue("100,00");
  });

  it("does not promise to replace a commission that was accepted, and follows the first one in the title", async () => {
    openTheirs();
    await press("Registrar comissão: Bia I.");
    await userEvent.click(await screen.findByRole("radio", { name: "Valor" }));
    await userEvent.type(screen.getByLabelText("Valor em reais"), "100,00");
    deals = [{ ...held, commission: { ...commission, answer: "accepted", answered_on: "2026-12-23" } }];
    refuse = () => refused("Esta comissão já foi aceita e não muda mais.");
    await press("Salvar");
    const sheet = within(await screen.findByRole("dialog", { name: "Alterar comissão" }));
    expect(sheet.getByText("Agora ela é R$ 9.100,00 · aceita em 23/12/2026.")).toBeInTheDocument();
    expect(sheet.queryByText(/entra no lugar/)).not.toBeInTheDocument();
    expect(sheet.getByLabelText("Valor em reais")).toHaveValue("100,00");
  });

  it("does not show the old commission when the new one could not be read, and tries again", async () => {
    deals = [{ ...held, commission }];
    openTheirs();
    await press("Alterar comissão: Bia I.");
    const sheet = within(await screen.findByRole("dialog", { name: "Alterar comissão" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Valor" }));
    await userEvent.type(sheet.getByLabelText("Valor em reais"), "100,00");
    refuse = () => refused("Outra pessoa mudou esta comissão. Confira antes de salvar.");
    server.use(http.get("*/api/member-departures/:id", () => HttpResponse.json({}, { status: 500 }), { once: true }));
    await press("Salvar");
    expect(await sheet.findByText("Não foi possível carregar a comissão atual.")).toBeInTheDocument();
    expect(sheet.queryByText("Comissão registrada")).not.toBeInTheDocument();
    deals = [{ ...held, commission: { ...commission, id: "outra", value: { amount_cents: 200_000, percentage: null } } }];
    await userEvent.click(sheet.getByRole("button", { name: "Tentar novamente" }));
    const news = await sheet.findByText(/^Agora ela é R\$ 2\.000,00/);
    await waitFor(() => expect(news.closest("[tabindex='-1']")).toHaveFocus());
    expect(sheet.getByText("Comissão registrada")).toBeInTheDocument();
    refuse = undefined;
    await press("Salvar");
    await waitFor(() => expect(sent.at(-1)?.body).toMatchObject({ replaces_id: "outra" }));
  });

  it("does not take the focus from who types while the new commission is read", async () => {
    deals = [{ ...held, commission }];
    openTheirs();
    await press("Alterar comissão: Bia I.");
    const sheet = within(await screen.findByRole("dialog", { name: "Alterar comissão" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Valor" }));
    const value = sheet.getByLabelText("Valor em reais");
    await userEvent.type(value, "100,00");
    refuse = () => refused("Outra pessoa mudou esta comissão. Confira antes de salvar.");
    server.use(http.get("*/api/member-departures/:id", () => HttpResponse.json({}, { status: 500 }), { once: true }));
    await press("Salvar");
    const again = await sheet.findByRole("button", { name: "Tentar novamente" });
    let release = () => {};
    const waiting = new Promise<void>((resolve) => (release = resolve));
    deals = [{ ...held, commission: { ...commission, id: "outra", value: { amount_cents: 200_000, percentage: null } } }];
    server.use(http.get("*/api/member-departures/:id", () => waiting.then(() => HttpResponse.json({ data: theirs, deals, properties }))));
    await userEvent.click(again);
    await userEvent.click(value);
    release();
    expect(await sheet.findByText(/^Agora ela é R\$ 2\.000,00/)).toBeInTheDocument();
    expect(value).toHaveFocus();
  });

  it("does not take the focus from who went on while the answer was sent", async () => {
    deals = [waiting({ ...held, contest })];
    openTheirs();
    await press("Manter retido: Bia I.");
    const release = holdPost("contest-answer");
    await confirm("Manter retido");
    const link = screen.getByRole("link", { name: "Quem saiu" });
    link.focus();
    deals = [{ ...held, contest: { ...contest, answer: "kept", answered_on: "2026-12-23" } }];
    release();
    expect(await screen.findByText("A imobiliária manteve a retenção em 23/12/2026.")).toBeInTheDocument();
    expect(link).toHaveFocus();
  });

  it("keeps the focus when the page is read again after a failure", async () => {
    server.use(http.get("*/api/member-departures/:id", () => HttpResponse.json({}, { status: 500 }), { once: true }));
    openTheirs();
    await press("Tentar novamente");
    expect(await region("Negócios retidos")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
  });

  it("keeps the commission of another deal open when an answer is late", async () => {
    deals = [held, { ...held, deal_id: "outro", customer_name: "Davi T." }];
    const release = holdPost("commission");
    openTheirs();
    for (const [customer, value] of [["Bia I.", "100,00"], ["Davi T.", "200,00"]]) {
      await press(`Registrar comissão: ${customer}`);
      await userEvent.click(await screen.findByRole("radio", { name: "Valor" }));
      await userEvent.type(screen.getByLabelText("Valor em reais"), value!);
      if (customer === "Davi T.") break;
      await press("Salvar");
      await press("Cancelar");
      await press("Descartar");
    }
    release();
    expect(await screen.findByText("Comissão registrada.")).toBeInTheDocument();
    expect(screen.getByLabelText("Valor em reais")).toHaveValue("200,00");
  });

  it("says why an answer was refused also when the deal went to another group", async () => {
    deals = [waiting({ ...held, contest })];
    openTheirs();
    await press("Manter retido: Bia I.");
    refuse = () => refused("A retenção deste negócio já terminou.");
    deals = [{ ...held, contest, takes_commission: false, hold: { ...held.hold!, state: "ended", ended_on: "2026-12-23" } }];
    await confirm("Manter retido");
    const others = await region("Outros negócios da imobiliária");
    const alert = await within(others).findByText("A retenção deste negócio já terminou.");
    expect(alert).toBeVisible();
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
  });

  it.each([
    ["no answer", () => HttpResponse.error() as Response, "Verifique sua conexão e confira se ela aparece aqui antes de repetir."],
    ["a 502", () => HttpResponse.json({}, { status: 502 }) as Response, "Confira se ela aparece aqui antes de repetir."],
  ])("shows an answer that was recorded and then lost (%s)", async (_, lose, advice) => {
    const asked = { ...lost, contest: { ...contest, asked: { amount_cents: 50_000, percentage: null } } };
    deals = [waiting(asked)];
    openTheirs();
    await press("Recusar: Davi T.");
    refuse = () => {
      deals = [{ ...asked, contest: { ...asked.contest, answer: "refused", answered_on: "2026-12-23" } }];
      return lose();
    };
    await confirm("Recusar");
    const others = await region("Outros negócios da imobiliária");
    const alert = await within(others).findByText(`Não deu para confirmar se a resposta foi enviada. ${advice}`);
    expect(alert).toBeVisible();
    expect(within(others).getByText("A imobiliária recusou em 23/12/2026.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Recusar: Davi T." })).not.toBeInTheDocument();
    expect(screen.queryByText("Resposta enviada.")).not.toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it("says that an answer may have been sent without waiting for the network, and then shows it", async () => {
    const asked = { ...lost, contest: { ...contest, asked: { amount_cents: 50_000, percentage: null } } };
    deals = [waiting(asked)];
    const { client } = openTheirs();
    await press("Recusar: Davi T.");
    const back = loseNetworkIn(client, "*/api/member-departures/:id");
    refuse = () => {
      deals = [{ ...asked, contest: { ...asked.contest, answer: "refused", answered_on: "2026-12-23" } }];
      return HttpResponse.error() as Response;
    };
    await confirm("Recusar");
    const unsure = /^Não deu para confirmar se a resposta foi enviada\./;
    const alert = (await screen.findByText(unsure)).closest("[tabindex='-1']");
    await waitFor(() => expect(alert).toHaveFocus());
    expect(onlineManager.isOnline()).toBe(false);
    expect(screen.getByRole("button", { name: "Recusar: Davi T." })).toHaveAttribute("aria-disabled", "false");
    back();
    expect(await screen.findByText("A imobiliária recusou em 23/12/2026.")).toBeVisible();
    await waitFor(() => expect(screen.getByText(unsure).closest("[tabindex='-1']")).toHaveFocus());
  });

  it("leaves the focus where the person is when the network comes back and the deal changes its place", async () => {
    const asked = { ...lost, contest: { ...contest, asked: { amount_cents: 50_000, percentage: null } } };
    deals = [waiting(asked)];
    const { client } = openTheirs();
    await press("Recusar: Davi T.");
    const back = loseNetworkIn(client, "*/api/member-departures/:id");
    refuse = () => {
      deals = [{ ...asked, contest: { ...asked.contest, answer: "refused", answered_on: "2026-12-23" } }];
      return HttpResponse.error() as Response;
    };
    await confirm("Recusar");
    const alert = (await screen.findByText(/^Não deu para confirmar se a resposta foi enviada\./)).closest("[tabindex='-1']");
    await waitFor(() => expect(alert).toHaveFocus());
    await waitFor(() => expect(onlineManager.isOnline()).toBe(false));
    const elsewhere = screen.getAllByRole("link")[0]!;
    act(() => elsewhere.focus());
    back();
    expect(await screen.findByText("A imobiliária recusou em 23/12/2026.")).toBeVisible();
    expect(alert).not.toBeInTheDocument();
    expect(elsewhere).toHaveFocus();
  });

  it("reads the page again when a contest was recorded and its answer was lost, with what was written still there", async () => {
    openMine();
    await press("Contestar a retenção: Bia I.");
    await userEvent.type(screen.getByLabelText("Motivo"), "Eu levei a proposta.");
    refuse = () => {
      deals = [{ ...held, contest }];
      return HttpResponse.error() as Response;
    };
    await press("Enviar contestação");
    expect(
      await screen.findByText("Não deu para confirmar se a contestação foi enviada. Verifique sua conexão e confira o negócio antes de repetir."),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Motivo")).toHaveValue("Eu levei a proposta.");
    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.queryByRole("button", { name: "Contestar a retenção: Bia I." })).not.toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it("opens the group again when a deal is answered after the person closed it", async () => {
    const waits = waiting({ ...lost, contest: { ...contest, asked: { amount_cents: 50_000, percentage: null } } });
    const other = { ...waits, deal_id: "outro", property_title: "Sítio Exemplo", customer_name: "Eva T." };
    const answered = (deal: SettledDeal) => ({ ...deal, in_agency: lost.in_agency, contest: { ...deal.contest!, answer: "refused" as const, answered_on: "2026-12-23" } });
    deals = [waits, other];
    openTheirs();
    await press("Recusar: Davi T.");
    deals = [answered(waits), other];
    await confirm("Recusar");
    await waitFor(() => expect(screen.getByRole("heading", { name: "Lote Exemplo" })).toHaveFocus());
    await press("Outros negócios da imobiliária");
    expect(screen.getByRole("heading", { name: "Lote Exemplo", hidden: true })).not.toBeVisible();
    await press("Recusar: Eva T.");
    deals = [answered(waits), answered(other)];
    await confirm("Recusar");
    await waitFor(() => expect(screen.getByRole("heading", { name: "Sítio Exemplo" })).toHaveFocus());
    expect(screen.queryByRole("region", { name: "Esperam por você" })).not.toBeInTheDocument();
  });

  it("keeps the focus on the button when the answer went but the page could not be read again, and moves it afterwards", async () => {
    const asked = { ...lost, contest: { ...contest, asked: { amount_cents: 50_000, percentage: null } } };
    deals = [waiting(asked)];
    const { client } = openTheirs();
    await press("Recusar: Davi T.");
    server.use(http.get("*/api/member-departures/:id", () => HttpResponse.json({}, { status: 422 }), { once: true }));
    deals = [{ ...asked, contest: { ...asked.contest, answer: "refused", answered_on: "2026-12-23" } }];
    await confirm("Recusar");
    expect(await screen.findByText("Resposta enviada.")).toBeInTheDocument();
    const button = within(await region("Esperam por você")).getByRole("button", { name: "Recusar: Davi T." });
    await waitFor(() => expect(button).toHaveFocus());
    await act(() => client.invalidateQueries({ queryKey: ["customers"] }));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Lote Exemplo" })).toHaveFocus());
    expect(within(await region("Outros negócios da imobiliária")).getByRole("heading", { name: "Lote Exemplo" })).toBeVisible();
  });

  it("takes the line of Início away with the last answer, of a contest and of a commission not agreed with", async () => {
    server.use(
      http.get("*/api/owner-notices", () => {
        const deals_to_answer = deals.filter(({ in_agency }) => in_agency?.waits_for_agency).length;
        const waiting_in_departures = { customer_requests: 0, erasures_to_confirm: 0, deals_to_answer };
        return HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total: 0 }, waiting_in_departures });
      }),
    );
    const refusedOne = { ...lost, takes_commission: true, commission: { ...commission, answer: "disagreed" as const, answered_on: "2026-12-22" } };
    deals = [waiting({ ...held, contest }), waiting(refusedOne)];
    renderSignedIn(<><DeparturesBlock /><MemberDeparturePage id="saida" /></>, admin, "agency");
    expect(await region("Esperam por você em Quem saiu (2)")).toBeInTheDocument();
    await press("Manter retido: Bia I.");
    deals = [{ ...held, contest: { ...contest, answer: "kept", answered_on: "2026-12-23" } }, deals[1]!];
    await confirm("Manter retido");
    expect(await region("Esperam por você em Quem saiu (1)")).toBeInTheDocument();
    await press("Alterar comissão: Davi T.");
    await userEvent.click(await screen.findByRole("radio", { name: "Valor" }));
    await userEvent.type(screen.getByLabelText("Valor em reais"), "100,00");
    deals = [deals[0]!, { ...refusedOne, commission: { ...commission, id: "outra" } }];
    await press("Salvar");
    await waitFor(() => expect(screen.queryByRole("region", { name: /^Esperam por você/ })).not.toBeInTheDocument());
  });

  it("is in Membros only when somebody left and that could be read", async () => {
    const { unmount } = renderSignedIn(<MemberDeparturesLink />, admin, "agency");
    expect(await screen.findByRole("link", { name: "Quem saiu" })).toHaveAttribute("href", "/configuracoes/membros/saidas");
    unmount();
    for (const answer of [() => list([]), () => HttpResponse.json({}, { status: 500 })]) {
      server.use(http.get("*/api/member-departures", answer));
      const { client, unmount: leave } = renderSignedIn(<MemberDeparturesLink />, admin, "agency");
      await waitFor(() => expect(client.getQueryCache().getAll().some(({ queryKey, state }) => queryKey[1] === "departure-record" && state.status !== "pending")).toBe(true));
      expect(screen.queryByRole("link", { name: "Quem saiu" })).not.toBeInTheDocument();
      leave();
    }
  });
});

it("counts the requests of customers in Suas saídas, and says the nearest last day", async () => {
  server.use(http.get("*/api/departures", () => list([{ ...mine, open_requests: 2, requests_until: "2027-01-02" }])));
  renderSignedIn(<MyDeparturesPage />, []);
  expect(await screen.findByText("3 coisas esperando você")).toBeInTheDocument();
  expect(
    screen.getByText("Há pedido de cliente para responder até o fim do dia 02/01/2027. Sem resposta, os dados são apagados quando nada mais obrigar a guardá-los."),
  ).toBeInTheDocument();
});

describe("the search of a customer who left", () => {
  const number = "529.982.247-25";
  const nobody = /^Não encontramos um cliente que saiu com estes dados\. .* na página da saída dele\.$/;
  const page = <><MemberDeparturesPage /><Toaster /></>;
  const openSearch = (isOn = false) => renderSignedIn(page, admin, "agency", isOn);
  const field = () => screen.findByLabelText("CPF, CNPJ ou WhatsApp inteiro");
  const openLine = () => press(/^Procurar cliente que saiu Quando/);
  async function search(typed = number) {
    if (!screen.queryByLabelText("CPF, CNPJ ou WhatsApp inteiro")) await openLine();
    await userEvent.type(await field(), typed);
    await press("Procurar");
  }

  it("records the two kinds of request, each with its own words, and empties the search", async () => {
    const { client } = openSearch();
    await search();
    expect(await screen.findByText("Os dados foram para Caio Teste em 20/12/2026.")).toBeInTheDocument();
    expect(JSON.stringify(client.getQueryCache().getAll().map(({ queryKey }) => queryKey))).not.toContain("529");
    expect(window.location.href).not.toContain("529");
    await press(/^Registrar pedido/);
    const sheet = within(await screen.findByRole("dialog", { name: "Registrar pedido" }));
    await userEvent.click(sheet.getByRole("button", { name: "Registrar pedido" }));
    expect(await sheet.findByText("Escolha o que a pessoa pediu.")).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("radio", { name: "Corrigir dados" }));
    expect(sheet.queryByLabelText("Senha atual")).not.toBeInTheDocument();
    await userEvent.click(sheet.getByRole("button", { name: "Registrar pedido" }));
    expect(await sheet.findByText("Diga o que corrigir.")).toBeInTheDocument();
    await userEvent.type(sheet.getByLabelText("O que corrigir"), "O endereço.");
    await userEvent.click(sheet.getByRole("button", { name: "Registrar pedido" }));
    const done = "Pedido registrado. O corretor responde na página da saída dele.";
    await waitFor(() => expect(screen.getByText(done)).toHaveFocus());
    expect(await field()).toHaveValue("");
    expect(screen.queryByText(/^Os dados foram para/)).not.toBeInTheDocument();

    await search();
    expect(screen.queryByText(done)).not.toBeInTheDocument();
    await press(/^Registrar pedido/);
    const erase = within(await screen.findByRole("dialog", { name: "Registrar pedido" }));
    await userEvent.click(erase.getByRole("radio", { name: "Apagar dados" }));
    await userEvent.type(await erase.findByLabelText("Senha atual"), "antiga");
    await userEvent.click(erase.getByRole("radio", { name: "Corrigir dados" }));
    await userEvent.click(erase.getByRole("radio", { name: "Apagar dados" }));
    expect(await erase.findByLabelText("Senha atual")).toHaveValue("");
    await userEvent.type(await erase.findByLabelText("Senha atual"), "certa");
    expect(erase.queryByRole("button", { name: "Registrar pedido" })).not.toBeInTheDocument();
    await userEvent.click(erase.getByRole("button", { name: "Registrar e apagar" }));
    const erased = "Pedido registrado. A cópia da imobiliária não depende da resposta do corretor: ele responde só sobre a cópia dele.";
    await waitFor(() => expect(screen.getByText(erased)).toHaveFocus());
    expect(screen.queryByText(done)).not.toBeInTheDocument();
    expect(sent.filter(({ path }) => path !== "search")).toEqual([
      { path: "saida/bia", body: { kind: "correction", note: "O endereço." } },
      { path: "saida/bia", body: { kind: "erasure", current_password: "certa", ...noIds } },
    ]);
  });

  it("shows what leaves of the properties, sends only that, and asks again when it changed", async () => {
    const owned = (id: string, code: string) => ({ id, code, title: "Casa", is_removed: false, has_left: false, has_other_owners: false });
    items = { ...noItems, properties: [owned("casa", "IM-0001")] };
    openSearch();
    await search();
    await press(/^Registrar pedido/);
    const sheet = within(await screen.findByRole("dialog", { name: "Registrar pedido" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Corrigir dados" }));
    expect(sheet.queryByText("IM-0001, Casa")).not.toBeInTheDocument();
    await userEvent.click(sheet.getByRole("radio", { name: "Apagar dados" }));
    expect(await sheet.findByText("IM-0001, Casa")).toBeInTheDocument();
    const send = () => sheet.getByRole("button", { name: "Registrar e apagar" });
    expect(send()).toHaveAccessibleDescription(/^Ao registrar, .*Nestes imóveis não há outro proprietário/);
    items = { ...items, properties: [owned("casa", "IM-0001"), owned("lote", "IM-0003")] };
    await userEvent.type(sheet.getByLabelText("Senha atual"), "certa");
    act(() => void window.dispatchEvent(new Event("visibilitychange")));
    expect(await sheet.findByText("IM-0003, Casa")).toBeInTheDocument();
    expect(sheet.getByLabelText("Senha atual")).toHaveValue("");
    refuse = () => {
      items = { ...items, properties: [...items.properties, owned("sala", "IM-0002")] };
      return HttpResponse.json({ error: { code: "conflict", field: null, message: "" } }, { status: 409 });
    };
    await userEvent.type(sheet.getByLabelText("Senha atual"), "certa");
    await userEvent.click(send());
    expect(await sheet.findByText("IM-0002, Casa")).toBeInTheDocument();
    // The notice was there already: it is another one, and takes the focus.
    await waitFor(() =>
      expect(sheet.getByText("O que será apagado mudou. Confira a lista e confirme de novo.").closest("[tabindex='-1']")).toHaveFocus(),
    );
    expect(sheet.getByLabelText("Senha atual")).toHaveValue("");
    refuse = undefined;
    await userEvent.type(sheet.getByLabelText("Senha atual"), "certa");
    await userEvent.click(send());
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const ids = sent.slice(1).map(({ body }) => (body as { erased_property_ids: string[] }).erased_property_ids);
    expect(ids).toEqual([["casa", "lote"], ["casa", "lote", "sala"]]);
  });

  it("says that nobody has the number, and what is wrong with a part of one", async () => {
    found = [];
    openSearch();
    await openLine();
    await press("Procurar");
    expect(await screen.findByText("Digite o número inteiro.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await search();
    expect(await screen.findByText(nobody)).toBeInTheDocument();
    refuse = () =>
      HttpResponse.json({ error: { code: "validation", field: "number", message: "Digite o número inteiro." } }, { status: 422 });
    await userEvent.type(await field(), "0");
    expect(screen.queryByText(nobody)).not.toBeInTheDocument();
    await press("Procurar");
    expect(await screen.findByText("Digite o número inteiro.")).toBeInTheDocument();
    expect(await field()).toHaveFocus();
  });

  it.each([
    [false, "Se um negócio fechado ainda precisar"],
    [true, "Se um negócio fechado, uma locação ou a cópia de um imóvel ainda precisar"],
  ])("says before erasing that it does not wait for the broker, and of properties only with the area on (%s)", async (isOn, keeps) => {
    openSearch(isOn);
    await search();
    await press(/^Registrar pedido/);
    const sheet = within(await screen.findByRole("dialog", { name: "Registrar pedido" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Corrigir dados" }));
    expect(sheet.queryByText(/^Ao registrar/)).not.toBeInTheDocument();
    await userEvent.click(sheet.getByRole("radio", { name: "Apagar dados" }));
    expect(sheet.getByText(/^Ao registrar/)).toHaveTextContent(
      `Ao registrar, a cópia que ficou na imobiliária é apagada, sem esperar a resposta do corretor. ${keeps} destes dados, eles ficam guardados por enquanto e são apagados depois. Não dá para desfazer. O corretor recebe o mesmo pedido e responde só sobre a cópia dele.`,
    );
  });

  it.each([
    ["Corrigir dados", "O que corrigir", "Pode enviar de novo com as mesmas palavras: o pedido não se repete."],
    ["Apagar dados", "Senha atual", "Procure de novo com os mesmos dados: se o cliente não aparecer, o pedido foi registrado."],
  ])("says how to go on when the answer is lost (%s)", async (kind, label, advice) => {
    openSearch();
    await search();
    await press(/^Registrar pedido/);
    const sheet = within(await screen.findByRole("dialog", { name: "Registrar pedido" }));
    await userEvent.click(sheet.getByRole("radio", { name: kind }));
    expect(sheet.queryAllByText(/^Ao registrar, a cópia que ficou na imobiliária é apagada/)).toHaveLength(kind === "Apagar dados" ? 1 : 0);
    await userEvent.type(await sheet.findByLabelText(label), "x");
    refuse = () => HttpResponse.error() as Response;
    await userEvent.click(sheet.getByRole("button", { name: kind === "Apagar dados" ? "Registrar e apagar" : "Registrar pedido" }));
    expect(await sheet.findByText(`Não deu para confirmar se o pedido foi registrado. ${advice}`)).toBeInTheDocument();
  });

  it("asks for the name when the number may be a WhatsApp, and warns before erasing", async () => {
    const message = "Digite também o nome da pessoa, ou procure pelo CPF ou CNPJ inteiro.";
    refuse = () => HttpResponse.json({ error: { code: "validation", field: "name", message } }, { status: 422 });
    openSearch();
    await search("(11) 91234-5678");
    const name = screen.getByLabelText("Nome de quem está pedindo");
    expect(screen.getByLabelText("CPF, CNPJ ou WhatsApp inteiro")).toHaveAccessibleDescription(/^Prefira o CPF ou CNPJ: mais de uma pessoa pode usar o mesmo WhatsApp\./);
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(name).toHaveFocus();
    refuse = undefined;
    await userEvent.type(name, "Bia Inventada");
    await press("Procurar");
    await press(/^Registrar pedido/);
    expect(sent.at(-1)).toEqual({ path: "search", body: { number: "(11) 91234-5678", name: "Bia Inventada" } });
    const sheet = within(await screen.findByRole("dialog", { name: "Registrar pedido" }));
    const warning = "Mais de uma pessoa pode usar este número. Procure antes pelo CPF ou CNPJ. Se não aparecer, confirme com quem pediu o nome completo e o corretor que atendia: apagar a pessoa errada não tem volta.";
    await userEvent.click(sheet.getByRole("radio", { name: "Corrigir dados" }));
    expect(sheet.queryByText(warning)).not.toBeInTheDocument();
    await userEvent.click(sheet.getByRole("radio", { name: "Apagar dados" }));
    expect(sheet.getByText(warning)).toBeInTheDocument();
    await userEvent.type(await sheet.findByLabelText("Senha atual"), "certa");
    await userEvent.click(sheet.getByRole("button", { name: "Registrar e apagar" }));
    await waitFor(() => expect(name).toHaveValue(""));
    expect(await field()).toHaveValue("");
  });

  it.each([
    ["a CPF alone", "529.982.247-25", "", 0],
    ["a CPF that is not a phone, with a name", "111.444.777-35", "Bia", 0],
    ["a CPF that may be a phone, with a name", "529.982.247-25", "Bia", 1],
  ])("warns about the WhatsApp only when it may be one (%s)", async (_, typed, name, warnings) => {
    openSearch();
    await openLine();
    await userEvent.type(await field(), typed);
    if (name) await userEvent.type(screen.getByLabelText("Nome de quem está pedindo"), name);
    await press("Procurar");
    await press(/^Registrar pedido/);
    const sheet = within(await screen.findByRole("dialog", { name: "Registrar pedido" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Apagar dados" }));
    expect(sheet.queryAllByText(/^Mais de uma pessoa pode usar este número/)).toHaveLength(warnings);
  });

  it("does not leave the number nor the name in the still copy of the page", async () => {
    openSearch();
    await openLine();
    await userEvent.type(await field(), number);
    await userEvent.type(screen.getByLabelText("Nome de quem está pedindo"), "Bia Inventada");
    const { copies } = freezePage();
    expect(copies.some((copy) => copy.querySelector("[data-not-kept]"))).toBe(true);
    for (const copy of copies) {
      expect(copy.outerHTML).not.toMatch(/529|Bia Inventada/);
      for (const input of copy.querySelectorAll("input")) expect(input.value).toBe("");
    }
    expect(await field()).toHaveValue(number);
  });

  it("does not wait with the number in a page that Next keeps hidden", async () => {
    const at = (mode: "visible" | "hidden") => <Activity mode={mode}>{page}</Activity>;
    const { rerender } = renderSignedIn(at("visible"), admin, "agency");
    await search();
    await screen.findByText(/^Os dados foram para/);
    rerender(at("hidden"));
    expect(document.body).not.toHaveTextContent("Os dados foram para");
    rerender(at("visible"));
    expect(await field()).toHaveValue("");
  });

  it("is one closed line after who left, and forgets what was typed when it closes", async () => {
    openSearch();
    await search();
    await screen.findByText(/^Os dados foram para/);
    const line = screen.getByRole("button", { name: "Procurar cliente que saiu", expanded: true });
    expect(screen.getByRole("link", { name: /^Ver saída de/ }).compareDocumentPosition(line)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    // Safari would give the focus of a press to the title around it, which opens the section.
    expect(line.closest("h2")).toBeNull();
    await userEvent.click(line);
    expect(screen.queryByText(/^Os dados foram para/)).not.toBeInTheDocument();
    await openLine();
    expect(await field()).toHaveValue("");
    expect(screen.queryByText(/^Os dados foram para/)).not.toBeInTheDocument();
  });

  it("is open, with the focus, for who comes from Clientes removidos", async () => {
    window.history.replaceState(null, "", "#procurar");
    openSearch();
    expect(await field()).toBeVisible();
    expect(screen.getByRole("heading", { name: "Procurar cliente que saiu" })).toHaveFocus();
    window.history.replaceState(null, "", window.location.pathname);
  });

  it("is only where somebody left, also as a hint", async () => {
    const hint = renderSignedIn(<WhoLeftHint />, admin, "agency");
    expect(await screen.findByRole("link", { name: "Quem saiu" })).toHaveAttribute("href", "/configuracoes/membros/saidas#procurar");
    hint.unmount();
    server.use(http.get("*/api/member-departures", () => list([])));
    openSearch();
    expect(await screen.findByText("Ninguém saiu")).toBeInTheDocument();
    expect(screen.queryByText("Procurar cliente que saiu")).not.toBeInTheDocument();
  });
});
