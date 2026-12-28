import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import Link from "next/link";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { HomePage } from "@/features/home/components/home-page";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { heldRequest } from "@/test/late-failure";
import { server } from "@/test/server";
import { ArrivalsBlock, BirthdaysBlock, DeparturesBlock, ErasuresBlock, FirstCustomer, NewLeadsBlock, NextSteps, NoticesBlock, OpenProposalsBlock, RequestsBlock, StoppedDealsBlock, TodayBlock } from "./home-blocks";
import { ana, birthday, followUp, newLead, pageOf, serveFollowUps, stoppedDeal } from "./test-support";

const permission = "customer:read";
const entries = [
  { id: "today", permission, block: <TodayBlock /> },
  { id: "stopped-deals", permission, block: <StoppedDealsBlock /> },
  { id: "birthdays", permission, block: <BirthdaysBlock /> },
];
const open = (permissions = [permission]) =>
  renderSignedIn(<HomePage entries={entries} start={<FirstCustomer />} />, permissions);

let contacts: { id: string }[];

describe("Início", () => {
  beforeEach(() => {
    vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
    vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
    contacts = [{ id: "bia" }];
    serveMembers([member(ana, "Ana Exemplo", true)]);
    serveFollowUps(() => [followUp("ontem", -1), followUp("hoje", 0), followUp("amanha", 1)]);
    server.use(
      http.get("*/api/contacts", ({ request }) => pageOf(request, contacts)),
      http.get("*/api/contacts/birthdays", ({ request }) => pageOf(request, [birthday("a", 0), birthday("b", 1)])),
      http.get("*/api/stages", () => HttpResponse.json({ data: [{ id: "visita", kind: "open", name: "Visita" }] })),
      http.get("*/api/deals", ({ request }) => {
        const query = new URL(request.url).searchParams;
        expect([query.get("stopped"), query.get("sort")]).toEqual(["true", "longest_stopped"]);
        return pageOf(request, Array.from({ length: 7 }, (_, index) => stoppedDeal(String(index), 20 - index)));
      }),
    );
    return () => vi.useRealTimers();
  });

  it("shows each block with its number and link", async () => {
    open();
    const today = await screen.findByRole("region", { name: "Para hoje (2)" });
    expect(within(today).getAllByRole("listitem")).toHaveLength(2);
    expect(within(today).getByText("Atrasado")).toBeInTheDocument();
    expect(within(today).getByRole("link", { name: "Ver agenda" })).toHaveAttribute("href", "/agenda?ver=follow-ups");
    const stopped = await screen.findByRole("region", { name: "Negócios parados (7)" });
    expect(within(stopped).getAllByRole("listitem")[0]).toHaveTextContent("Cliente 0Casa 0VisitaParado há 20 dias");
    expect(within(stopped).getByRole("link", { name: "Casa 0" })).toHaveAttribute("href", "/negocios/0");
    const birthdays = await screen.findByRole("region", { name: "Aniversários de hoje (1)" });
    expect(within(birthdays).getByRole("link", { name: "Cliente a" })).toBeInTheDocument();
    expect(within(birthdays).getByRole("link", { name: "Ver próximos" })).toHaveAttribute(
      "href",
      "/agenda?ver=aniversarios",
    );
    expect(screen.queryByText("Comece pelo primeiro cliente")).not.toBeInTheDocument();
  });

  it("does not offer to remove a follow-up, which cannot be undone", async () => {
    open();
    const today = await screen.findByRole("region", { name: "Para hoje (2)" });
    expect(within(today).getAllByRole("button", { name: /^Editar/ })).toHaveLength(2);
    expect(within(today).queryByRole("button", { name: /^Remover/ })).not.toBeInTheDocument();
  });

  it("shows the visits of today first, and all of them", async () => {
    const visits = Array.from({ length: 6 }, (_, index) => followUp(`v${index}`, 0, { action: `Visita: Casa ${index}`, visit: {} }));
    serveFollowUps(() => [followUp("ontem", -1), followUp("hoje", 0), ...visits]);
    open();
    const today = await screen.findByRole("region", { name: "Para hoje (8)" });
    const rows = within(today).getAllByRole("listitem").map((row) => row.textContent);
    expect(rows).toHaveLength(7);
    for (const index of visits.keys()) expect(rows[index]).toContain(`Casa ${index}`);
    expect(within(today).getByRole("link", { name: "Ver agenda (mais 1)" })).toBeInTheDocument();
  });

  it("calls who is for today without opening the record", async () => {
    const contact = { id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000" };
    serveFollowUps(() => [followUp("hoje", 0, { contact })]);
    open();
    const today = await screen.findByRole("region", { name: "Para hoje (1)" });
    expect(within(today).getByRole("link", { name: "Ligar: Bia Inventada" })).toHaveAttribute("href", "tel:+5562999990000");
  });

  it("counts every late one and today's, and the next one takes the place of who was completed", async () => {
    let rows = [...Array.from({ length: 105 }, (_, index) => followUp(`velho-${index}`, -2)), followUp("hoje", 0)];
    serveFollowUps(() => rows);
    server.use(
      http.post("*/api/follow-ups/:id/complete", ({ params }) => {
        rows = rows.filter(({ id }) => id !== params.id);
        return HttpResponse.json({ data: followUp("velho-0", -2) });
      }),
    );
    open();
    const today = await screen.findByRole("region", { name: "Para hoje (106)" });
    const shown = () => within(today).getAllByRole("listitem").map((row) => row.textContent?.match(/^Ação (hoje|velho-\d+)/)?.[1]);
    expect(shown()).toEqual(["hoje", "velho-0", "velho-1", "velho-2"]);
    expect(within(today).getByRole("link", { name: "Ver agenda (mais 102)" })).toHaveAttribute("href", "/agenda?ver=follow-ups");
    await userEvent.click(within(today).getByRole("button", { name: "Concluir: Ação velho-0" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Concluir" }));
    expect(await screen.findByRole("region", { name: "Para hoje (105)" })).toBe(today);
    expect(shown()).toEqual(["hoje", "velho-1", "velho-2", "velho-3"]);
  });

  it("keeps the visit of today before the old ones, also once its hour has passed", async () => {
    // It is 12:00 in São Paulo.
    const today = [
      followUp("visita", 0, { due_time: "10:00" }),
      ...Array.from({ length: 6 }, (_, index) => followUp(`tarde-${index}`, 0)),
    ];
    serveFollowUps(() => [...Array.from({ length: 5 }, (_, index) => followUp(`velho-${index}`, -3)), ...today]);
    open();
    const block = await screen.findByRole("region", { name: "Para hoje (12)" });
    const rows = within(block).getAllByRole("listitem");
    expect(rows).toHaveLength(8);
    expect(rows[0]).toHaveTextContent("Ação visitaPassou da horaHoje às 10:00");
    expect(rows[0]).not.toHaveTextContent("Atrasado");
    expect(rows[4]).toHaveTextContent("Ação tarde-3");
    expect(rows[5]).toHaveTextContent("Ação velho-0");
    expect(within(block).getByRole("link", { name: "Ver agenda (mais 4)" })).toBeInTheDocument();
  });

  it("shows who arrived only when there is somebody, and never asks in an agency", async () => {
    const asked: string[] = [];
    let total = 0;
    server.use(
      http.get("*/api/contacts", ({ request }) => {
        const query = new URL(request.url).searchParams;
        if (!query.has("arrival")) return pageOf(request, contacts);
        asked.push(query.toString());
        return HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total } });
      }),
    );
    const home = (kind?: "agency") =>
      renderSignedIn(<HomePage entries={entries} start={<ArrivalsBlock />} />, [permission], kind);
    const none = home();
    await screen.findByRole("region", { name: "Para hoje (2)" });
    await waitFor(() => expect(asked).toEqual(["arrival=pending&per_page=1"]));
    expect(screen.queryByText(/Clientes que chegaram/)).not.toBeInTheDocument();
    none.unmount();
    total = 12;
    const some = home();
    const block = await screen.findByRole("region", { name: "Clientes que chegaram (12)" });
    expect(block).toHaveTextContent("Avise cada um e confira o cadastro.");
    expect(within(block).getByRole("link", { name: "Ver clientes" })).toHaveAttribute("href", "/clientes?chegada=pendentes");
    some.unmount();
    home("agency");
    await screen.findByRole("region", { name: "Para hoje (2)" });
    expect(asked).toHaveLength(2);
  });

  it("shows the requests to answer only in an agency, and only when there are some", async () => {
    const asked: string[] = [];
    let total = 0;
    server.use(
      http.get("*/api/ownership-requests", ({ request }) => {
        asked.push(new URL(request.url).search);
        const row = {
          id: "pedido",
          contact_id: "bia",
          contact_name: "Bia Inventada",
          to: "agency",
          broker_id: ana,
          created_at: "2026-12-23T15:00:00Z",
        };
        return HttpResponse.json({ data: total ? [row] : [], meta: { page: 1, per_page: 5, total } });
      }),
    );
    const home = (kind: "agency" | "individual") =>
      renderSignedIn(<HomePage entries={entries} start={<RequestsBlock />} />, [permission], kind);
    const individual = home("individual");
    await screen.findByRole("region", { name: "Para hoje (2)" });
    expect(asked).toEqual([]);
    individual.unmount();
    const none = home("agency");
    await screen.findByRole("region", { name: "Para hoje (2)" });
    await waitFor(() => expect(asked).toEqual(["?answerable=true&per_page=5"]));
    expect(screen.queryByRole("region", { name: /Pedidos/ })).not.toBeInTheDocument();
    none.unmount();
    total = 1;
    home("agency");
    const block = within(await screen.findByRole("region", { name: "Pedidos para responder (1)" }));
    expect(block.getByRole("link", { name: "Bia Inventada" })).toHaveAttribute("href", "/clientes/bia#atendimento");
    expect(await block.findByText(/^De/)).toHaveTextContent("De Ana Exemplo (você) para a imobiliária");
    expect(block.getByRole("link", { name: "Ver pedidos" })).toHaveAttribute("href", "/clientes/pedidos");
  });

  it("shows the requests about properties with the ones of customers, and also alone", async () => {
    let ofCustomers = 1;
    const row = (id: string, belongs_to: string) => ({
      id,
      property: { id: `imovel-${id}`, code: `IM-${id}`, title: "Casa inventada" },
      belongs_to,
      captor: { name: "Caio Teste" },
      requested_by: { name: "Caio Teste" },
      answered_by: null,
      status: "open",
      created_at: "2026-12-23T15:00:00Z",
      answered_at: null,
      can_answer: true,
      can_cancel: false,
    });
    server.use(
      http.get("*/api/ownership-requests", () =>
        HttpResponse.json({
          data: ofCustomers
            ? [{ id: "p", contact_id: "bia", contact_name: "Bia Inventada", to: "agency", broker_id: ana, created_at: "2026-12-23T15:00:00Z" }]
            : [],
          meta: { page: 1, per_page: 5, total: ofCustomers },
        }),
      ),
      http.get("*/api/properties/side-requests", ({ request }) => {
        expect(new URL(request.url).search).toBe("?answerable=true&per_page=5");
        return HttpResponse.json({
          data: [row("0042", "agency"), row("0043", "captor")],
          meta: { page: 1, per_page: 5, total: 3 },
        });
      }),
    );
    const home = () => renderSignedIn(<RequestsBlock />, [permission, "property:read"], "agency", true);
    const both = home();
    const block = within(await screen.findByRole("region", { name: "Pedidos para responder (4)" }));
    expect(block.getByRole("link", { name: "IM-0042: passar o imóvel para a imobiliária" })).toHaveAttribute(
      "href",
      "/imoveis/imovel-0042#captacao",
    );
    expect(block.getByRole("link", { name: "IM-0043: passar o imóvel para Caio Teste" })).toBeInTheDocument();
    expect(block.getByText("Há mais 1 pedido sobre um imóvel.")).toBeInTheDocument();
    expect(block.getByRole("link", { name: "Ver pedidos" })).toBeInTheDocument();
    both.unmount();
    ofCustomers = 0;
    home();
    await screen.findByRole("region", { name: "Pedidos para responder (3)" });
    expect(screen.queryByRole("link", { name: "Ver pedidos" })).not.toBeInTheDocument();
  });

  it("shows the new notices only in an agency, without the replaced values", async () => {
    const asked: string[] = [];
    let total = 0;
    const notice = {
      id: "aviso",
      kind: "contact_edited",
      actor_id: ana,
      left_deal: false,
      waits_in_departures: false,
      is_seen: false,
      occurred_at: "2026-12-23T17:32:00Z",
      about: {
        contact_id: "bia",
        contact_name: "Bia Inventada",
        is_contact_removed: false,
        deal: null,
        fields: ["name"],
        previous: { name: "Beatriz Antiga", whatsapp: null, email: null },
      },
    };
    server.use(
      http.get("*/api/ownership-requests", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 5, total: 0 } })),
      http.get("*/api/owner-notices", ({ request }) => {
        asked.push(new URL(request.url).search);
        const property = { property_id: "imovel", code: "IM-0042", title: "Casa Inventada", is_property_removed: false, sections: ["price"] };
        const ofProperty = { ...notice, id: "imovel", kind: "property_edited", about: null, property };
        const data = total ? [notice, { ...notice, id: "outro", about: null }, ofProperty] : [];
        return HttpResponse.json({ data, meta: { page: 1, per_page: 5, total } });
      }),
    );
    const home = (kind: "agency" | "individual") =>
      renderSignedIn(<HomePage entries={entries} start={<NoticesBlock />} />, [permission], kind);
    const individual = home("individual");
    await screen.findByRole("region", { name: "Para hoje (2)" });
    expect(asked).toEqual([]);
    individual.unmount();
    const none = home("agency");
    await screen.findByRole("region", { name: "Para hoje (2)" });
    await waitFor(() => expect(asked).toEqual(["?unseen=true&per_page=1"]));
    expect(screen.queryByRole("region", { name: /Avisos/ })).not.toBeInTheDocument();
    none.unmount();
    total = 3;
    home("agency");
    const block = within(await screen.findByRole("region", { name: "Avisos novos (3)" }));
    expect(block.queryByRole("listitem")).not.toBeInTheDocument();
    expect(block.queryByText(/Bia Inventada|Casa Inventada|Cadastro alterado/)).not.toBeInTheDocument();
    expect(block.getByRole("link", { name: "Ver avisos" })).toHaveAttribute("href", "/clientes/avisos");
  });

  it("says what waits in Quem saiu with every notice already seen, only to who may answer", async () => {
    let waiting: { customer_requests: number; erasures_to_confirm: number; deals_to_answer: number } | null = { customer_requests: 2, erasures_to_confirm: 1, deals_to_answer: 4 };
    let read = 0;
    server.use(
      http.get("*/api/owner-notices", () => {
        read++;
        return HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total: 0 }, waiting_in_departures: waiting });
      }),
    );
    const home = () => renderSignedIn(<><DeparturesBlock /><NoticesBlock /></>, [permission], "agency");
    const some = home();
    const block = within(await screen.findByRole("region", { name: "Esperam por você em Quem saiu (7)" }));
    expect(block.getByRole("link", { name: "Ver em Quem saiu" })).toHaveAttribute("href", "/configuracoes/membros/saidas");
    expect(screen.queryByRole("region", { name: /Avisos novos/ })).not.toBeInTheDocument();
    some.unmount();
    for (const nothing of [null, { customer_requests: 0, erasures_to_confirm: 0, deals_to_answer: 0 }]) {
      [waiting, read] = [nothing, 0];
      const { client, unmount } = home();
      await waitFor(() => expect(read).toBe(1));
      await waitFor(() => expect(client.isFetching()).toBe(0));
      expect(screen.queryByRole("region")).not.toBeInTheDocument();
      unmount();
    }
  });

  it("puts what has a term running first by date, and asks nothing in an individual account", async () => {
    const asked: string[] = [];
    let total = 0;
    const request = { id: "1", status: "open", contact_id: "bia", contact_name: "Bia Inventada", contest_until: "2027-01-09" };
    server.use(
      http.get("*/api/erasure-requests", ({ request: { url } }) => {
        asked.push(new URL(url).search);
        const data = [
          { ...request, can_contest: true },
          { ...request, id: "2", contact_name: null, block: "rg", contest_until: "2026-12-30", attach_until: "2027-01-08" },
        ];
        return HttpResponse.json({ data: total ? data : [], meta: { page: 1, per_page: 5, total } });
      }),
    );
    const home = (kind: "agency" | "individual") =>
      renderSignedIn(<HomePage entries={entries} start={<ErasuresBlock />} />, [permission], kind);
    const individual = home("individual");
    await screen.findByRole("region", { name: "Para hoje (2)" });
    expect(asked).toEqual([]);
    individual.unmount();
    const none = home("agency");
    await waitFor(() => expect(asked).toEqual(["?answerable=true&per_page=100"]));
    await screen.findByRole("region", { name: "Para hoje (2)" });
    expect(screen.queryByRole("region", { name: /apagar/ })).not.toBeInTheDocument();
    none.unmount();
    total = 2;
    home("agency");
    const block = within(await screen.findByRole("region", { name: "Pedidos para apagar dados (2)" }));
    const [first, second] = block.getAllByRole("listitem");
    expect(first).toHaveTextContent("Apagar RGCliente que você não atende maisAnexar até 08/01/2027");
    expect(second).toHaveTextContent("Apagar todos os dados do clienteBia InventadaContestar até 09/01/2027");
    expect(block.getByRole("link", { name: "Ver pedidos" })).toHaveAttribute("href", "/clientes/apagamentos");
  });

  it("puts first the requests that wait for an answer", async () => {
    const request = { id: "1", status: "open", contact_id: "bia", contact_name: "Bia Inventada", contest_until: "2027-01-09" };
    const waits = { ...request, id: "3", contact_name: "Davi Modelo", waits_for_answer: true, is_late: true };
    server.use(
      http.get("*/api/erasure-requests", () =>
        HttpResponse.json({ data: [{ ...request, can_contest: true, waits_for_answer: false }, waits], meta: { page: 1, per_page: 100, total: 2 } }),
      ),
    );
    renderSignedIn(<HomePage entries={entries} start={<ErasuresBlock />} />, [permission], "agency");
    const block = within(await screen.findByRole("region", { name: "Pedidos para apagar dados (2)" }));
    const [first] = block.getAllByRole("listitem");
    expect(first).toHaveTextContent("Davi Modelo");
    expect(first).toHaveTextContent("Atrasado");
    expect(within(first!).getByRole("link", { name: /^Responder ao pedido/ })).toHaveAttribute("href", "/clientes/bia");
  });

  it("asks to check what leaves, and before a term that is running", async () => {
    const request = { status: "open", contact_id: "bia", contact_name: "Bia Inventada", contest_until: "2027-01-09" };
    const changed = { ...request, id: "3", items_waiting_since: "2027-01-01T15:00:00Z", waits_for_answer: false };
    server.use(
      http.get("*/api/erasure-requests", () =>
        HttpResponse.json({ data: [{ ...request, id: "1", can_contest: true }, changed], meta: { page: 1, per_page: 100, total: 2 } }),
      ),
    );
    renderSignedIn(<HomePage entries={entries} start={<ErasuresBlock />} />, [permission], "agency");
    const block = within(await screen.findByRole("region", { name: "Pedidos para apagar dados (2)" }));
    const [first] = block.getAllByRole("listitem");
    expect(within(first!).getByRole("link", { name: /^Conferir o pedido/ })).toHaveAttribute("href", "/clientes/bia");
  });

  it.each([
    ["was removed", { is_contact_removed: true }, "Bia Inventada"],
    ["left with a broker", { is_only_agency_copy: true, contact_name: null }, "Cliente que saiu da imobiliária"],
    ["left with a broker and still has a name", { is_only_agency_copy: true }, "Bia Inventada"],
  ])("answers in the list of requests when the customer %s, whose record does not open", async (_, change, name) => {
    const request = { status: "waiting", contact_id: "bia", contact_name: "Bia Inventada", waits_for_answer: true };
    const checked = { ...request, status: "open", waits_for_answer: false, items_waiting_since: "2027-01-01T15:00:00Z" };
    server.use(
      http.get("*/api/erasure-requests", () =>
        HttpResponse.json({
          data: [{ ...request, ...change, id: "1" }, { ...checked, ...change, id: "2" }],
          meta: { page: 1, per_page: 100, total: 2 },
        }),
      ),
    );
    renderSignedIn(<HomePage entries={entries} start={<ErasuresBlock />} />, [permission], "agency");
    const block = within(await screen.findByRole("region", { name: "Pedidos para apagar dados (2)" }));
    expect(block.getAllByText(name)).toHaveLength(2);
    for (const answer of [/^Responder ao pedido/, /^Conferir o pedido/]) {
      expect(block.getByRole("link", { name: answer })).toHaveAttribute("href", "/clientes/apagamentos");
    }
    expect(block.queryByRole("link", { name: "Bia Inventada" })).not.toBeInTheDocument();
  });

  it("shows the five nearest terms, even when they are the oldest requests", async () => {
    const row = (day: number) => ({
      id: String(day),
      status: "open",
      contact_id: "bia",
      contact_name: `Cliente ${day}`,
      is_contact_removed: day === 5,
      broker_id: "membro-ana",
      requested_by_id: "membro-ana",
      created_at: "2026-12-29T15:00:00Z",
      contest_until: `2027-01-${10 + day}`,
      can_contest: true,
    });
    server.use(
      http.get("*/api/erasure-requests", ({ request }) => {
        const size = Number(new URL(request.url).searchParams.get("per_page"));
        const data = [9, 8, 7, 6, 5, 4, 3].map(row).slice(0, size);
        return HttpResponse.json({ data, meta: { page: 1, per_page: size, total: 7 } });
      }),
    );
    renderSignedIn(<HomePage entries={entries} start={<ErasuresBlock />} />, [permission], "agency");
    const block = within(await screen.findByRole("region", { name: "Pedidos para apagar dados (7)" }));
    expect(block.getAllByText(/^Cliente/).map(({ textContent }) => textContent)).toEqual(
      [3, 4, 5, 6, 7].map((day) => `Cliente ${day}`),
    );
    // The record of a removed customer no longer opens.
    expect(block.queryByRole("link", { name: "Cliente 5" })).not.toBeInTheDocument();
    expect(block.getByRole("link", { name: "Cliente 4" })).toBeInTheDocument();
  });

  it("names the customer in the link of a deal without a property", async () => {
    server.use(
      http.get("*/api/deals", ({ request }) => pageOf(request, [{ ...stoppedDeal("0", 9), property_title: null }])),
    );
    open();
    expect(await screen.findByRole("link", { name: "Negócio de Cliente 0" })).toHaveAttribute("href", "/negocios/0");
  });

  it("shows more stopped deals and moves the focus to the first new one", async () => {
    open();
    const stopped = await screen.findByRole("region", { name: "Negócios parados (7)" });
    expect(within(stopped).getAllByRole("listitem")).toHaveLength(5);
    await userEvent.click(within(stopped).getByRole("button", { name: "Mostrar mais" }));
    await waitFor(() => expect(within(stopped).getAllByRole("listitem")[5]).toHaveFocus());
    expect(within(stopped).getAllByRole("listitem")).toHaveLength(7);
  });

  describe("who wrote through the site", () => {
    const minute = 60_000;
    const serveLeads = (answer: (request: Request) => Response) => {
      const asked: string[] = [];
      server.use(
        http.get("*/api/deals", ({ request }) => {
          const query = new URL(request.url).searchParams;
          if (!query.has("new_leads")) return pageOf(request, []);
          asked.push(query.toString());
          return answer(request);
        }),
      );
      return asked;
    };
    const home = (permissions = [permission]) =>
      renderSignedIn(<HomePage entries={[...entries, { id: "x", permission: "finance:access", block: null }]} start={<NewLeadsBlock />} />, permissions);

    it("is above the work of the day, with how long each one waits, in the order of the answer", async () => {
      const waits = [3 * 1440 + 100, 1440, 125, 60, 59, 1, 0.5].map((minutes) => minutes * minute);
      const asked = serveLeads((request) => pageOf(request, waits.map((wait, index) => newLead(String(index), wait))));
      home();
      const block = await screen.findByRole("region", { name: "Contatos novos pelo site (7)" });
      expect(asked).toEqual(["new_leads=true&sort=longest_waiting&page=1&per_page=5"]);
      expect(block).toHaveTextContent("Anote a conversa ou marque um follow-up, e a pessoa sai daqui.");
      expect(within(block).getAllByRole("listitem")).toHaveLength(5);
      expect(within(block).getByRole("link", { name: "Casa 0" })).toHaveAttribute("href", "/negocios/0");
      await userEvent.click(within(block).getByRole("button", { name: "Mostrar mais" }));
      await waitFor(() => expect(within(block).getAllByRole("listitem")[5]).toHaveFocus());
      expect(within(block).getAllByRole("listitem").map((row) => row.textContent?.replace(/^.*Espera/, "Espera"))).toEqual([
        "Espera há 3 dias",
        "Espera há 1 dia",
        "Espera há 2 horas",
        "Espera há 1 hora",
        "Espera há 59 minutos",
        "Espera há 1 minuto",
        "Espera há menos de 1 minuto",
      ]);
      const today = await screen.findByRole("region", { name: "Para hoje (2)" });
      expect(block.compareDocumentPosition(today)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    });

    it("names who wrote, and not the main customer of the deal", async () => {
      serveLeads((request) => pageOf(request, [{ ...newLead("0", minute), property_title: null, waiting_name: "Vendedora Inventada" }]));
      home();
      const block = await screen.findByRole("region", { name: "Contatos novos pelo site (1)" });
      expect(within(block).getByRole("listitem")).toHaveTextContent("Vendedora InventadaNegócio de Cliente 0Espera há 1 minuto");
    });

    it("counts the time again when the same list is read again", async () => {
      const lead = newLead("0", minute);
      serveLeads((request) => pageOf(request, [lead]));
      const { client } = home();
      expect(await screen.findByText("Espera há 1 minuto")).toBeInTheDocument();
      vi.setSystemTime(Date.now() + 2 * 60 * minute);
      await act(() => client.refetchQueries({ queryKey: ["customers", "new-leads"] }));
      expect(await screen.findByText("Espera há 2 horas")).toBeInTheDocument();
    });

    it("holds the rest of the page only until the first answer or the first failure", async () => {
      const held = Promise.withResolvers<void>();
      server.use(http.get("*/api/deals", async ({ request }) => {
        if (!new URL(request.url).searchParams.has("new_leads")) return pageOf(request, []);
        await held.promise;
        return HttpResponse.json({}, { status: 500 });
      }));
      const { container } = home();
      await screen.findByRole("region", { name: "Para hoje (2)" });
      const waits = () =>
        [...container.querySelectorAll("[data-loading][hidden]")].some(({ parentElement }) => parentElement?.classList.contains("group/home"));
      expect(waits()).toBe(true);
      held.resolve();
      await waitFor(() => expect(waits()).toBe(false));
    });

    it("is not there with nobody waiting, and is not asked for who does not see customers", async () => {
      const asked = serveLeads((request) => pageOf(request, []));
      const none = home();
      await screen.findByRole("region", { name: "Para hoje (2)" });
      await waitFor(() => expect(none.client.isFetching()).toBe(0));
      expect(asked).toHaveLength(1);
      expect(screen.queryByText(/Contatos novos/)).not.toBeInTheDocument();
      none.unmount();
      const finance = home(["finance:access"]);
      await waitFor(() => expect(finance.client.isFetching()).toBe(0));
      expect(asked).toHaveLength(1);
      expect(screen.queryByText(/Contatos novos/)).not.toBeInTheDocument();
    });

    it("says that it could not read them, and tries again", async () => {
      let fails = true;
      serveLeads((request) => (fails ? HttpResponse.json({}, { status: 500 }) : pageOf(request, [newLead("0", minute)])));
      home();
      const failed = await screen.findByRole("region", { name: "Contatos novos pelo site" });
      expect(await within(failed).findByRole("alert")).toHaveTextContent("Não foi possível carregar.");
      fails = false;
      await userEvent.click(within(failed).getByRole("button", { name: "Tentar novamente" }));
      expect(await screen.findByRole("region", { name: "Contatos novos pelo site (1)" })).toBeInTheDocument();
    });
  });

  it("keeps the other blocks when one fails", async () => {
    let fails = true;
    server.use(
      http.get("*/api/stages", () =>
        fails
          ? HttpResponse.json({}, { status: 500 })
          : HttpResponse.json({ data: [{ id: "visita", kind: "open", name: "Visita" }] }),
      ),
    );
    open();
    expect(await screen.findByRole("alert")).toHaveTextContent("Não foi possível carregar.");
    expect(await screen.findByRole("region", { name: "Para hoje (2)" })).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: "Aniversários de hoje (1)" })).toBeInTheDocument();
    fails = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByRole("region", { name: "Negócios parados (7)" })).toBeInTheDocument();
  });

  it("leaves out birthdays and stopped deals when there are none", async () => {
    server.use(
      http.get("*/api/contacts/birthdays", ({ request }) => pageOf(request, [birthday("b", 1)])),
      http.get("*/api/deals", ({ request }) => pageOf(request, [])),
    );
    const { client } = open();
    expect(await screen.findByRole("region", { name: "Para hoje (2)" })).toBeInTheDocument();
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(screen.queryByRole("region", { name: /^(Negócios parados|Aniversários)/ })).not.toBeInTheDocument();
  });

  it("invites who has no customer yet", async () => {
    contacts = [];
    serveFollowUps(() => []);
    server.use(
      http.get("*/api/contacts/birthdays", ({ request }) => pageOf(request, [])),
      http.get("*/api/deals", ({ request }) => pageOf(request, [])),
    );
    open([permission, "customer:write"]);
    const start = within(await screen.findByRole("region", { name: "Comece pelo primeiro cliente" }));
    expect(start.getByRole("link", { name: "Cadastrar cliente e negócio" })).toHaveAttribute("href", "/negocios?novo=1");
    for (const name of [/^Para hoje/, /^Negócios parados/, /^Aniversários/]) {
      expect(screen.queryByRole("region", { name })).not.toBeInTheDocument();
    }
  });

  it.each([
    ["only after the first customer", [], 0],
    ["once there is one", [{ id: "bia" }], 1],
  ])("shows the next steps %s", async (_, registered, cards) => {
    contacts = registered;
    const { client } = renderSignedIn(
      <NextSteps>
        <Link href="/imoveis?novo=1">Cadastrar imóvel</Link>
      </NextSteps>,
      [permission],
    );
    await waitFor(() => expect(client.getQueryData(["customers", "has-no-contacts"])).toBe(cards === 0));
    await waitFor(() => expect(screen.queryAllByRole("region", { name: "Próximos passos" })).toHaveLength(cards));
  });

  it.each([
    ["is offered while there is none", ["customer:write"], 0, 1],
    ["is not once there is one, closed or not", ["customer:write"], 1, 0],
    ["is not for who cannot create it", [], 0, 0],
  ])("the first deal %s", async (_, more, total, links) => {
    const asked = vi.fn();
    server.use(
      http.get("*/api/deals", ({ request }) => {
        asked(new URL(request.url).search);
        return pageOf(request, Array.from({ length: total }, () => stoppedDeal("a", 1)));
      }),
    );
    const { client } = renderSignedIn(
      <NextSteps>
        <Link href="/imoveis?novo=1">Cadastrar imóvel</Link>
      </NextSteps>,
      [permission, ...more],
    );
    const steps = await screen.findByRole("region", { name: "Próximos passos" });
    await waitFor(() => expect(client.isFetching()).toBe(0));
    const deal = within(steps).queryAllByRole("link", { name: "Novo negócio" });
    expect(deal).toHaveLength(links);
    if (links) expect(deal[0]).toHaveAttribute("href", "/negocios?novo=1");
    expect(asked.mock.calls).toEqual(more.length ? [["?per_page=1"]] : []);
  });

  it("invites who has no follow-up to the first one, and then says that all is done", async () => {
    let rows: ReturnType<typeof followUp>[] = [];
    serveFollowUps(() => rows);
    server.use(
      http.post("*/api/follow-ups", () => {
        rows = [followUp("amanha", 1)];
        return HttpResponse.json({ data: rows[0] }, { status: 201 });
      }),
      http.get("*/api/deals", ({ request }) => pageOf(request, [])),
      http.get("*/api/contacts", ({ request }) =>
        pageOf(request, [{ id: "bia", name: "Bia Inventada", whatsapp: "+5511900000001", profiles: [] }]),
      ),
    );
    open();
    const today = await screen.findByRole("region", { name: "Para hoje (0)" });
    expect(today).toHaveTextContent("Nenhum follow-up marcado. Anote a próxima conversa e ela aparece aqui no dia.");
    expect(today).not.toHaveTextContent("Tudo em dia");
    await userEvent.click(within(today).getByRole("button", { name: "Novo follow-up" }));
    const sheet = within(await screen.findByRole("dialog", { name: "Novo follow-up" }));
    await userEvent.type(sheet.getByLabelText("O que fazer?"), "Ligar");
    await userEvent.click(sheet.getByRole("button", { name: "Amanhã" }));
    await userEvent.type(sheet.getByLabelText("Buscar cliente"), "Bia");
    await userEvent.click(await sheet.findByRole("button", { name: /Bia Inventada/ }));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await within(today).findByText("Tudo em dia. Nada para hoje.")).toBeInTheDocument();
    expect(today).toHaveTextContent("O próximo:Ação amanha");
    expect(within(today).getByRole("button", { name: "Concluir: Ação amanha" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Para hoje (0)" })).toHaveFocus());
  });

  it("says that nothing is for today when it cannot know of the other days", async () => {
    server.use(
      http.get("*/api/follow-ups", ({ request }) =>
        new URL(request.url).searchParams.has("when") ? pageOf(request, []) : HttpResponse.json({}, { status: 404 }),
      ),
    );
    open();
    expect(await screen.findByText("Tudo em dia. Nada para hoje.")).toBeInTheDocument();
    expect(screen.queryByText("O próximo:")).not.toBeInTheDocument();
  });

  it("says that all is done only after knowing that there are customers", async () => {
    serveFollowUps(() => [followUp("amanha", 1)]);
    const { held, release } = heldRequest();
    server.use(http.get("*/api/contacts", ({ request }) => held.then(() => pageOf(request, contacts))));
    open();
    await screen.findByRole("region", { name: "Negócios parados (7)" });
    expect(screen.queryByText("Tudo em dia. Nada para hoje.")).not.toBeInTheDocument();
    release();
    expect(await screen.findByText("Tudo em dia. Nada para hoje.")).toBeInTheDocument();
  });

  it("offers nothing to who cannot register", async () => {
    contacts = [];
    open();
    expect(await screen.findByRole("region", { name: "Nenhum cliente ainda" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar cliente e negócio" })).not.toBeInTheDocument();
  });

  it("asks for nothing when the role has no block", () => {
    const asked = vi.fn();
    server.events.on("request:start", asked);
    open(["finance:access"]);
    expect(screen.getByText("Disponível em breve")).toBeInTheDocument();
    expect(asked).not.toHaveBeenCalled();
    server.events.removeAllListeners();
  });

  describe("Propostas abertas", () => {
    const today = "2026-12-22";
    const proposal = (id: string, valid_until: string | null): components["schemas"]["OpenProposalDto"] => ({
      id,
      customer_name: `Cliente ${id}`,
      amount_cents: 40_000_000,
      deal: { id: `negocio-${id}`, property_title: id === "0" ? null : `Casa ${id}` },
      proposal: { made_by: "buyer", valid_until, status: valid_until && valid_until < today ? "expired" : "open" },
    });
    const openWith = (proposals_on_home_enabled?: boolean) => {
      const block = [{ id: "open-proposals", permission, block: <OpenProposalsBlock /> }];
      const { client } = renderSignedIn(<HomePage entries={block} start={null} />, [permission]);
      act(() => void client.setQueryData<object>(currentUserKey, (user) => user && { ...user, proposals_on_home_enabled }));
    };

    it("lists each one with its deal, says which expired, and brings the rest on request", async () => {
      const rows = [today, "2026-12-30", "2026-12-20", null, null, null].map((day, index) => proposal(String(index), day));
      server.use(http.get("*/api/proposals/open", ({ request }) => pageOf(request, rows)));
      openWith(true);
      const block = await screen.findByRole("region", { name: "Propostas abertas (6)" });
      const items = within(block).getAllByRole("listitem");
      expect(items).toHaveLength(5);
      expect(items[0]).toHaveTextContent("Cliente 0Negócio de Cliente 0Proposta do comprador: R$ 400.000,00Aberta. Prazo: até 22/12/2026");
      expect(within(block).getByRole("link", { name: "Negócio de Cliente 0" })).toHaveAttribute("href", "/negocios/negocio-0");
      expect(items[2]).toHaveTextContent("Prazo vencido em 20/12/2026");
      expect(within(block).getAllByText(/^Prazo vencido/)).toHaveLength(1);
      await userEvent.click(within(block).getByRole("button", { name: "Mostrar mais" }));
      expect(await within(block).findByRole("link", { name: "Casa 5" })).toBeInTheDocument();
    });

    it("is not there with nothing to show, and says when it could not be read", async () => {
      const answers = [HttpResponse.json({ error: { code: "error", message: "Erro", field: null } }, { status: 403 })];
      const asked = vi.fn();
      server.use(
        http.get("*/api/proposals/open", ({ request }) => {
          asked();
          return answers.pop() ?? pageOf(request, []);
        }),
      );
      openWith(true);
      const block = await screen.findByRole("region", { name: "Propostas abertas" });
      await userEvent.click(within(block).getByRole("button", { name: /Tentar/ }));
      await waitFor(() => expect(block).not.toBeInTheDocument());
      expect(asked).toHaveBeenCalledTimes(2);
    });

    it("asks for nothing while it is off", () => {
      const asked = vi.fn();
      server.events.on("request:start", asked);
      openWith();
      expect(screen.queryByText("Propostas abertas")).not.toBeInTheDocument();
      expect(asked).not.toHaveBeenCalled();
      server.events.removeAllListeners();
    });
  });
});
