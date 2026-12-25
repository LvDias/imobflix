import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import type { MyDepartedProperty, MyDeparture } from "../api/use-record";
import { MyArrivalsBlock } from "./my-arrivals-block";
import { MyDeparturePage } from "./my-departure-page";

const { leavePage } = vi.hoisted(() => ({ leavePage: vi.fn() }));
vi.mock("@/lib/api/send", async (original) => ({ ...(await original<object>()), leavePage }));

const nothing: MyDeparture = {
  id: "saida",
  agency_name: "Imobiliária Exemplo",
  left_on: "2026-12-20",
  was_removed: false,
  held_deals: 0,
  commissions_to_answer: 0,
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
const agency = { id: "agencia", name: "Outra Imobiliária", role: "broker", kind: "agency" };
const own = { id: "minha", name: "Ana Exemplo", role: "owner", kind: "individual" };
const ofSomebody = { ...own, id: "de-outra", role: "assistant" };
const place = (code: string, more: Partial<MyDepartedProperty> = {}): MyDepartedProperty => ({
  code,
  has_left: true,
  arrived_as: null,
  ...more,
});

let departure: MyDeparture;
let properties: MyDepartedProperty[];
let reads: number;

beforeEach(() => {
  leavePage.mockReset();
  departure = nothing;
  properties = [];
  reads = 0;
  server.use(
    http.get("*/api/departures", () => HttpResponse.json({ data: [departure], meta: { page: 1, per_page: 20, total: 1 } })),
    http.get("*/api/departures/saida", () => {
      reads += 1;
      return HttpResponse.json({ data: departure, deals: [], properties });
    }),
    http.get("*/api/departures/saida/requests", () => HttpResponse.json({ data: [] })),
    http.put("*/api/active-workspace", () => HttpResponse.json({ data: {} })),
  );
});

function open(ui: React.ReactNode, active: { id: string } = agency, workspaces: object[] = [agency, own]) {
  const view = renderSignedIn(ui, ["customer:read"], "agency");
  view.client.setQueryData(currentUserKey, (user: object) => ({
    ...user,
    workspace: { id: active.id, role: "owner", permissions: ["customer:read"] },
    workspaces,
  }));
  return view;
}
const page = <MyDeparturePage id="saida" />;
const region = async (name: string) => within(await screen.findByRole("region", { name }));

describe("while the delivery is paused", () => {
  const promises = /algumas horas|estão chegando|tentando de novo|demorando|continua guardado|chegam? na sua conta|chegam? depois|para receber/;
  const paused =
    "A entrega está parada no momento. Se um cliente pedir para apagar os dados dele, o prazo para você responder continua valendo: sem resposta, os dados desse cliente são apagados quando nada mais obrigar a guardá-los.";

  it("Início says how many arrived, without promising the others", async () => {
    departure = { ...nothing, customers_waiting: 1, customers_arrived: 4, is_delivery_paused: true };
    const { container } = open(<MyArrivalsBlock />);
    expect(await screen.findByText("Chegaram 4 de 5 clientes. Você já pode usar a conta.")).toBeInTheDocument();
    expect(container).not.toHaveTextContent(promises);
  });

  it("still invites to create the account, without saying that it brings anything", async () => {
    departure = { ...nothing, customers_waiting: 2, properties_total: 1, is_delivery_paused: true };
    properties = [place("IM-0042")];
    for (const ui of [<MyArrivalsBlock key="inicio" />, page]) {
      const { container, unmount } = open(ui, agency, [agency]);
      expect(await screen.findByRole("link", { name: "Criar conta individual" })).toBeInTheDocument();
      expect(container).toHaveTextContent("Crie a sua conta individual, que é grátis.");
      expect(container).not.toHaveTextContent(promises);
      unmount();
    }
    open(page, agency, [agency]);
    const shown = await region("Seus imóveis");
    expect(shown.getByText(/Enquanto espera, ninguém abre os dados dele/)).toBeInTheDocument();
    expect(shown.getByText(/^Um imóvel com locação em vigor ainda não chega à sua conta\./)).toBeInTheDocument();
  });

  it.each([
    [{ customers_waiting: 1 }, paused],
    [{ held_deals: 1 }, paused],
    [{ open_requests: 1, requests_until: "2027-01-04" }, paused],
    [{ properties_total: 1 }, "A entrega está parada no momento."],
    [{ open_requests: 1, requests_until: null }, undefined],
    [{ customers_arrived: 3, properties_arrived: 1, properties_total: 1 }, undefined],
  ])("the page speaks of the term only where silence erases: %o", async (more, said) => {
    departure = { ...nothing, ...more, is_delivery_paused: true };
    open(page);
    expect(await screen.findByRole("heading", { level: 1, name: "Sua saída de Imobiliária Exemplo" })).toBeInTheDocument();
    expect(screen.queryByText(/^A entrega está parada/)?.textContent).toBe(said);
  });

  it("the page does not leave the term of a hold as if it still ended it", async () => {
    const deal = {
      deal_id: "retido", property_title: "Casa Exemplo", customer_name: "Bia I.", is_seen: true, has_left: false, takes_commission: false,
      hold: { state: "in_progress", until: "2027-03-20", ended_on: null, reasons: ["proposal"] },
      in_agency: null, commission: null, contest: null, contestable: null,
    };
    server.use(http.get("*/api/departures/saida", () => HttpResponse.json({ data: departure, deals: [deal], properties })));
    const text = "Enquanto a entrega está parada, a retenção não termina pelo prazo.";
    const { unmount } = open(page);
    await region("Negócios retidos");
    expect(screen.queryByText(text)).not.toBeInTheDocument();
    unmount();
    departure = { ...nothing, held_deals: 1, is_delivery_paused: true };
    open(page);
    expect((await region("Negócios retidos")).getByText(text)).toBeInTheDocument();
  });

  it("the page says it without any request too, and does not say that it is trying again", async () => {
    departure = { ...nothing, customers_waiting: 2, properties_total: 1, is_late: true, is_delivery_paused: true };
    properties = [place("IM-0042")];
    const { container, unmount } = open(page);
    expect(await screen.findByText(paused)).toBeInTheDocument();
    await region("Seus clientes");
    expect(container).not.toHaveTextContent(promises);
    unmount();
    departure = { ...nothing, properties_total: 1, is_late: true, is_delivery_paused: true };
    const alone = open(page);
    await region("Seus imóveis");
    expect(alone.container).not.toHaveTextContent(promises);
    alone.unmount();
    departure = { ...departure, is_delivery_paused: false };
    open(page);
    await region("Seus imóveis");
    expect(screen.getByText(/Estamos tentando de novo/)).toBeInTheDocument();
    expect(screen.queryByText(paused)).not.toBeInTheDocument();
  });
});

describe("the customers of who left", () => {
  it("wait for an individual account, and helping in the one of somebody else is not one", async () => {
    departure = { ...nothing, customers_waiting: 12, documents_until: "2027-03-20", documents_until_customers: 12 };
    open(page, agency, [agency, ofSomebody]);
    const shown = await region("Seus clientes");
    expect(shown.getByText("12 clientes esperam por você.")).toBeInTheDocument();
    expect(shown.getByText("Crie até o fim do dia 20/03/2027.")).toBeInTheDocument();
    expect(shown.getByRole("link", { name: "Criar conta individual" })).toHaveAttribute("href", "/criar-conta?tipo=individual");
    expect(shown.queryByText(/Chegaram/)).not.toBeInTheDocument();
  });

  it("say the day only of the ones that have it, and none without a term", async () => {
    departure = { ...nothing, customers_waiting: 3, documents_until: "2027-03-20", documents_until_customers: 1 };
    const { unmount } = open(page, agency, [agency]);
    expect(await screen.findByText("Para 1 deles, crie até o fim do dia 20/03/2027.")).toBeInTheDocument();
    unmount();
    departure = { ...nothing, customers_waiting: 1, properties_total: 1 };
    properties = [place("IM-0042")];
    const { container } = open(page, agency, [agency]);
    expect(await screen.findByText("1 cliente espera por você.")).toBeInTheDocument();
    expect(container).not.toHaveTextContent(/prazo|até o fim do dia|apagados/);
  });

  it("arrive while the page is open, and open in the individual account", async () => {
    departure = { ...nothing, customers_waiting: 2, customers_arrived: 1, is_late: true };
    const { client } = open(page);
    const shown = await region("Seus clientes");
    expect(shown.getByText("Chegou 1 de 3 clientes. Você pode sair desta página.")).toBeInTheDocument();
    expect(shown.getByText(/^Alguns clientes estão demorando para chegar\./)).toBeInTheDocument();
    expect(shown.getByRole("status")).toBeEmptyDOMElement();
    expect(shown.getByRole("button", { name: "Abrir a conta individual" })).toBeInTheDocument();
    departure = { ...nothing, customers_arrived: 3 };
    await client.invalidateQueries();
    await waitFor(() => expect(shown.getByRole("status")).toHaveTextContent("Seus 3 clientes chegaram."));
    await userEvent.click(shown.getByRole("button", { name: "Ver os clientes que chegaram" }));
    await waitFor(() => expect(leavePage).toHaveBeenCalledWith("/clientes?chegada=pendentes"));
  });

  it("are only a link in the individual account itself", async () => {
    departure = { ...nothing, customers_arrived: 1 };
    open(page, own);
    expect(await screen.findByRole("link", { name: "Ver o cliente que chegou" })).toHaveAttribute(
      "href",
      "/clientes?chegada=pendentes",
    );
  });
});

describe("the properties of who left", () => {
  beforeEach(() => {
    departure = { ...nothing, properties_total: 3, properties_arrived: 1 };
    properties = [
      place("IM-0042", { arrived_as: { property_id: "novo", code: "IM-0007" } }),
      place("IM-0043"),
      place("IM-0044", { has_left: false }),
    ];
  });
  const lines = async () =>
    (await region("Seus imóveis")).getAllByRole("listitem").map(({ textContent }) => textContent);

  it("say the new code only where the link opens", async () => {
    const { unmount } = open(page);
    expect(await lines()).toEqual(["IM-0042: chegou", "IM-0043: ainda não chegou", "IM-0044: espera um negócio retido terminar"]);
    expect(screen.queryByRole("link", { name: "IM-0007" })).not.toBeInTheDocument();
    unmount();
    open(page, own);
    expect((await lines())[0]).toBe("IM-0042: chegou como IM-0007");
    expect(screen.getByRole("link", { name: "IM-0007" })).toHaveAttribute("href", "/imoveis/novo");
    expect(screen.getByText(/^Um imóvel chega depois dos clientes ligados a ele\./)).toBeInTheDocument();
  });

  it("do not repeat the button of the customers", async () => {
    departure = { ...departure, customers_waiting: 2 };
    open(page, agency, [agency]);
    expect((await region("Seus imóveis")).getByText("2 imóveis esperam por você.")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Criar conta individual" })).toHaveLength(1);
  });
});

it("reads the page again only while something can arrive", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  try {
    departure = { ...nothing, properties_total: 1 };
    properties = [place("IM-0044", { has_left: false })];
    const { unmount } = open(page);
    await region("Seus imóveis");
    await vi.advanceTimersByTimeAsync(31_000);
    expect(reads).toBe(1);
    unmount();
    properties = [place("IM-0044")];
    open(page);
    await region("Seus imóveis");
    await vi.advanceTimersByTimeAsync(31_000);
    expect(reads).toBe(3);
  } finally {
    vi.useRealTimers();
  }
});

it("notices by itself that the delivery is back, and only while the page says that it is paused", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  try {
    departure = { ...nothing, customers_arrived: 1, open_requests: 1, is_delivery_paused: true };
    const { unmount } = open(page);
    await region("Seus clientes");
    await vi.advanceTimersByTimeAsync(301_000);
    expect(reads).toBe(1);
    unmount();
    departure = { ...departure, held_deals: 1 };
    const held = open(page);
    await region("Seus clientes");
    await vi.advanceTimersByTimeAsync(301_000);
    expect(reads).toBe(3);
    held.unmount();
    departure = { ...departure, customers_waiting: 1 };
    open(page);
    await region("Seus clientes");
    await vi.advanceTimersByTimeAsync(31_000);
    expect(reads).toBe(4);
    departure = { ...departure, is_delivery_paused: false };
    await vi.advanceTimersByTimeAsync(270_000);
    await waitFor(() => expect(screen.queryByText(/A entrega está parada/)).not.toBeInTheDocument());
    expect(reads).toBe(5);
    await vi.advanceTimersByTimeAsync(31_000);
    expect(reads).toBe(6);
  } finally {
    vi.useRealTimers();
  }
});

describe("on Início", () => {
  it("asks for the account while something waits", async () => {
    departure = { ...nothing, customers_waiting: 1, properties_total: 2 };
    open(<MyArrivalsBlock />, agency, [agency]);
    const shown = await region("Clientes de Imobiliária Exemplo");
    expect(shown.getByText(/^1 cliente e 2 imóveis esperam por você\. Crie a sua conta individual/)).toBeInTheDocument();
    expect(shown.getByRole("link", { name: "Criar conta individual" })).toBeInTheDocument();
  });

  it("says how many arrived, and leaves with the last customer", async () => {
    departure = { ...nothing, customers_waiting: 1, customers_arrived: 4, properties_total: 2 };
    const { client, container } = open(<MyArrivalsBlock />);
    const shown = await region("Clientes de Imobiliária Exemplo");
    expect(shown.getByText("Seus clientes estão chegando: 4 de 5. Isso pode levar algumas horas. Você não precisa fazer nada e já pode usar a conta.")).toBeInTheDocument();
    expect(shown.getByRole("link", { name: "Ver saída" })).toHaveAttribute("href", "/configuracoes/seguranca/saidas/saida");
    departure = { ...nothing, customers_arrived: 5, properties_total: 2 };
    await client.invalidateQueries();
    await waitFor(() => expect(container).toBeEmptyDOMElement());
  });
});
