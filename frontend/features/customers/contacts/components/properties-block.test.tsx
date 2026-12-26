import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import type { ContactProperty } from "../api/use-record";
import { ContactPage } from "./contact-page";
import { bia, list, refuse, serveRecord } from "./test-support";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn() }) }));

const broker = ["customer:read", "customer:write", "customer:document", "property:read", "property:write"];
const property = (number: number, change: Partial<ContactProperty> = {}): ContactProperty => ({
  id: `imovel-${number}`,
  code: `IM-000${number}`,
  status: "available",
  title: `Apartamento Exemplo ${number}`,
  purpose: "sale",
  category: "apartment",
  state: "GO",
  city: "Goiânia",
  district: "Centro",
  total_area_unit: "square_meter",
  sale_price_cents: 65_000_000,
  updated_at: "2026-12-22T15:00:00Z",
  is_new_arrival: false,
  ...change,
});

let asked: string[];
const serve = (properties: ContactProperty[]) =>
  server.use(
    http.get("*/api/properties/of-owner/:id", ({ params }) => {
      asked.push(String(params.id));
      return list(properties);
    }),
  );
const open = (permissions = broker, kind: "individual" | "agency" = "individual", enabled = true) =>
  (openRowsWhenShown(), renderSignedIn(<ContactPage id={bia.id} />, permissions, kind, enabled));
const allow = (client: ReturnType<typeof open>["client"], permissions: string[]) =>
  act(async () => {
    client.setQueryData<components["schemas"]["CurrentUserDto"]>(currentUserKey, (user) =>
      user?.workspace
        ? { ...user, workspace: { ...user.workspace, permissions: permissions as typeof user.workspace.permissions } }
        : user,
    );
    // The cache tells the page in the next task.
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
const block = () => screen.findByRole("region", { name: "Imóveis" });

beforeEach(() => {
  asked = [];
  serveMembers([member("membro-ana", "Ana Exemplo", true)]);
  serveRecord();
});

it("lists what the customer owns after the deals, with the situation and the price", async () => {
  serve([
    property(1),
    property(2, { status: "rented", purpose: "sale_and_rent", rent_cents: 250_000 }),
    property(3, { status: "off_market", sale_price_cents: null }),
  ]);
  open();
  const rows = within(await block()).getAllByRole("listitem");
  expect(rows).toHaveLength(3);
  expect(within(rows[0]!).getByRole("link", { name: "Apartamento Exemplo 1" })).toHaveAttribute("href", "/imoveis/imovel-1");
  expect(rows[0]).toHaveTextContent("IM-0001DisponívelR$ 650.000,00");
  expect(rows[1]).toHaveTextContent("AlugadoVenda: R$ 650.000,00Locação: R$ 2.500,00 por mês");
  expect(rows[2]).toHaveTextContent("Fora do mercadoPreço não informado");
  expect(asked).toEqual([bia.id]);
  const titles = screen.getAllByRole("heading", { level: 2 }).map(({ textContent }) => textContent);
  expect(titles.indexOf("Imóveis")).toBe(titles.indexOf("Linha do tempo") + 1);
  expect(within(screen.getByLabelText("Ir para")).getByRole("option", { name: "Imóveis" })).toBeInTheDocument();
});

it("shows five, and the others when asked, with the focus on the first one that came", async () => {
  serve([1, 2, 3, 4, 5, 6].map((number) => property(number)));
  open();
  expect(within(await block()).getAllByRole("listitem")).toHaveLength(5);
  await userEvent.click(screen.getByRole("button", { name: "Ver todos (6)" }));
  const rows = within(await block()).getAllByRole("listitem");
  expect(rows).toHaveLength(6);
  await waitFor(() => expect(rows[5]).toHaveFocus());
  expect(screen.queryByRole("button", { name: /Ver todos/ })).not.toBeInTheDocument();
});

it("shows nothing for a customer who owns none", async () => {
  serve([]);
  open();
  await screen.findByRole("region", { name: "Negócios" });
  await waitFor(() => expect(asked).toHaveLength(1));
  expect(screen.queryByRole("region", { name: "Imóveis" })).not.toBeInTheDocument();
  expect(screen.queryByRole("option", { name: "Imóveis" })).not.toBeInTheDocument();
});

it.each([
  ["with none", []],
  ["with one", [property(1)]],
])("says to who does not see them all that others are not here, %s", async (_, properties) => {
  serve(properties);
  open(broker, "agency");
  const text = "Aqui aparecem só os imóveis cujo proprietário você pode ver.";
  await waitFor(async () => expect(within(await block()).queryAllByRole("listitem")).toHaveLength(properties.length));
  expect(await block()).toHaveTextContent(text);
  expect(within(await block()).queryAllByText("Nenhum imóvel para mostrar.")).toHaveLength(properties.length ? 0 : 1);
  expect(within(screen.getByLabelText("Ir para")).getByRole("option", { name: "Imóveis" })).toBeInTheDocument();
});

it("says nothing about others to who sees them all", async () => {
  serve([property(1)]);
  open([...broker, "property:manage"], "agency");
  expect(await within(await block()).findByRole("listitem")).toBeInTheDocument();
  expect(screen.queryByText(/Aqui aparecem só/)).not.toBeInTheDocument();
});

it("fails alone, and tries again", async () => {
  serve([property(1)]);
  server.use(http.get("*/api/properties/of-owner/:id", () => refuse(500), { once: true }));
  open();
  expect(await within(await block()).findByText("Não foi possível carregar os imóveis deste cliente.")).toBeInTheDocument();
  expect(screen.getByRole("region", { name: "Negócios" })).toBeInTheDocument();
  await userEvent.click(within(await block()).getByRole("button", { name: "Tentar novamente" }));
  expect(await screen.findByRole("link", { name: "Apartamento Exemplo 1" })).toBeInTheDocument();
});

it("stays out for a customer who owns none when reading again fails", async () => {
  serve([]);
  const { client } = open();
  await screen.findByRole("region", { name: "Negócios" });
  await waitFor(() => expect(asked).toHaveLength(1));
  const queryKey = ["customers", "contact-properties", bia.id];
  await waitFor(() => expect(client.getQueryState(queryKey)?.status).toBe("success"));
  server.use(http.get("*/api/properties/of-owner/:id", () => refuse(500)));
  await act(() => client.invalidateQueries({ queryKey }));
  expect(client.getQueryState(queryKey)?.status).toBe("error");
  expect(screen.queryByRole("region", { name: "Imóveis" })).not.toBeInTheDocument();
  expect(screen.queryByRole("option", { name: "Imóveis" })).not.toBeInTheDocument();
});

it("keeps what the customer owns, and says that it is not up to date, when reading again fails", async () => {
  serve([property(1)]);
  const { client } = open();
  await block();
  server.use(http.get("*/api/properties/of-owner/:id", () => refuse(500)));
  await act(() => client.invalidateQueries({ queryKey: ["customers", "contact-properties", bia.id] }));
  expect(await within(await block()).findByText("Não foi possível atualizar os imóveis deste cliente.")).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Apartamento Exemplo 1" })).toBeInTheDocument();
});

it("takes the focus to the title of the page when trying again finds none", async () => {
  serve([]);
  server.use(http.get("*/api/properties/of-owner/:id", () => refuse(500), { once: true }));
  open();
  await userEvent.click(await within(await block()).findByRole("button", { name: "Tentar novamente" }));
  await waitFor(() => expect(screen.queryByRole("region", { name: "Imóveis" })).not.toBeInTheDocument());
  expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
});

it("leaves the focus where the person was when the last property goes away", async () => {
  serve([property(1)]);
  const { client } = open();
  await userEvent.click(within(await block()).getByText("IM-0001"));
  await userEvent.click(document.body);
  serve([]);
  await act(() => client.invalidateQueries({ queryKey: ["customers", "contact-properties", bia.id] }));
  await waitFor(() => expect(screen.queryByRole("region", { name: "Imóveis" })).not.toBeInTheDocument());
  expect(document.body).toHaveFocus();
});

it("takes the focus to the title of the page when the last property goes away with the focus on it", async () => {
  serve([property(1)]);
  const { client } = open();
  within(await block()).getByRole("link", { name: "Apartamento Exemplo 1" }).focus();
  serve([]);
  await act(() => client.invalidateQueries({ queryKey: ["customers", "contact-properties", bia.id] }));
  await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
});

it.each([
  ["without the permission", ["customer:read", "customer:write"], "individual", true],
  ["in an agency", broker, "agency", false],
  ["with properties turned off", broker, "individual", false],
] as const)("asks for nothing %s", async (_, permissions, kind, enabled) => {
  serve([property(1)]);
  open([...permissions], kind, enabled);
  await screen.findByRole("region", { name: "Negócios" });
  await userEvent.click(screen.getByRole("button", { name: "Remover cliente" }));
  expect(await screen.findByRole("alertdialog")).not.toHaveTextContent("imóveis");
  expect(asked).toEqual([]);
  expect(screen.queryByRole("region", { name: "Imóveis" })).not.toBeInTheDocument();
});

it("says that who owns a property cannot be removed, and why it was refused", async () => {
  const reason = "Este cliente é proprietário de um imóvel. Tire o cliente do imóvel antes de remover.";
  serve([property(1)]);
  server.use(http.delete("*/api/contacts/:id", () => refuse(409, reason, null, "refused")));
  open();
  await block();
  await userEvent.click(screen.getByRole("button", { name: "Remover cliente" }));
  expect(await screen.findByRole("alertdialog")).toHaveTextContent(
    "Quem tem negócios, imóveis ou arquivos não pode ser removido.",
  );
  await userEvent.click(screen.getByRole("button", { name: "Remover" }));
  expect(await screen.findByText(reason)).toBeInTheDocument();
});

it("leaves the page that is open, with what was read, when the person does not see properties any more", async () => {
  serve([property(1)]);
  const { client } = open();
  await block();
  await allow(client, broker.filter((permission) => permission !== "property:read"));
  expect(screen.queryByRole("region", { name: "Imóveis" })).not.toBeInTheDocument();
  expect(client.getQueryData(["customers", "contact-properties", bia.id])).toBeUndefined();
});

describe("the rentals of the customer", () => {
  const rental = (number: number, change: Partial<components["schemas"]["ContactRentalDto"]> = {}) => ({
    rental_id: `locacao-${number}`,
    property_id: `imovel-${number}`,
    code: `IM-000${number}`,
    title: `Casa Exemplo ${number}`,
    roles: ["tenant" as const],
    state: "in_force" as const,
    starts_on: "2026-02-01",
    ends_on: null,
    ended_on: null,
    is_property_removed: false,
    ...change,
  });
  const path = "*/api/properties/rentals-of/:id";
  let read: string[];
  const serveRentals = (rentals: ReturnType<typeof rental>[]) =>
    server.use(
      http.get(path, ({ params }) => {
        read.push(String(params.id));
        return list(rentals);
      }),
    );
  const rentals = () => screen.findByRole("region", { name: "Locações" });

  beforeEach(() => {
    read = [];
    serve([]);
  });

  it("say which property it is, what the customer is in it, and lead to the rental", async () => {
    serveRentals([
      rental(1),
      rental(2, { roles: ["landlord", "guarantor"], state: "end_passed", ends_on: "2026-11-30" }),
      rental(3, { state: "ended", ended_on: "2026-06-30", is_property_removed: true }),
    ]);
    open();
    const rows = within(await rentals()).getAllByRole("listitem");
    expect(within(rows[0]!).getByRole("link", { name: "Casa Exemplo 1" })).toHaveAttribute(
      "href",
      "/imoveis/imovel-1?locacao=locacao-1",
    );
    expect(rows[0]).toHaveTextContent("IM-0001Em vigorInquilinoDe 01/02/2026, sem prazo");
    expect(rows[1]).toHaveTextContent("Prazo terminouLocador e FiadorDe 01/02/2026, até 30/11/2026");
    expect(rows[2]).toHaveTextContent("Casa Exemplo 3 (imóvel removido)IM-0003EncerradaInquilinoDe 01/02/2026, encerrada em 30/06/2026");
    expect(within(rows[2]!).queryByRole("link")).not.toBeInTheDocument();
    expect(read).toEqual([bia.id]);
    expect(within(screen.getByLabelText("Ir para")).getByRole("option", { name: "Locações" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Imóveis" })).not.toBeInTheDocument();
  });

  it("are not shown for who is in none", async () => {
    serveRentals([]);
    open();
    await screen.findByRole("region", { name: "Negócios" });
    await waitFor(() => expect(read).toHaveLength(1));
    expect(screen.queryByRole("region", { name: "Locações" })).not.toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Locações" })).not.toBeInTheDocument();
  });

  it("say to who does not see every property that others are not here", async () => {
    serveRentals([]);
    open(broker, "agency");
    expect(await rentals()).toHaveTextContent("Aqui aparecem só as locações dos imóveis que você pode ver.");
    expect(await within(await rentals()).findByText("Nenhuma locação para mostrar.")).toBeInTheDocument();
  });

  it("fail alone, and try again", async () => {
    serveRentals([rental(1)]);
    server.use(http.get(path, () => refuse(500), { once: true }));
    open();
    expect(await within(await rentals()).findByText("Não foi possível carregar as locações deste cliente.")).toBeInTheDocument();
    await userEvent.click(within(await rentals()).getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByRole("link", { name: "Casa Exemplo 1" })).toBeInTheDocument();
  });

  it.each(["individual", "agency"] as const)(
    "leave the page that is open, with what was read, when the person does not see documents any more (%s)",
    async (kind) => {
      serveRentals([rental(1)]);
      const { client } = open(broker, kind);
      (await within(await rentals()).findByRole("link", { name: "Casa Exemplo 1" })).focus();
      await allow(client, broker.filter((permission) => permission !== "customer:document"));
      expect(screen.queryByRole("region", { name: "Locações" })).not.toBeInTheDocument();
      expect(screen.queryByRole("option", { name: "Locações" })).not.toBeInTheDocument();
      expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
      expect(client.getQueryData(["customers", "contact-rentals", bia.id])).toBeUndefined();
      expect(read).toHaveLength(1);
      await allow(client, broker);
      expect(await within(await rentals()).findByRole("link", { name: "Casa Exemplo 1" })).toBeInTheDocument();
      expect(read).toHaveLength(2);
    },
  );

  it.each([
    ["with properties turned off", broker, false],
    ["without property:read", broker.filter((permission) => permission !== "property:read"), true],
    ["without the documents", broker.filter((permission) => permission !== "customer:document"), true],
  ] as const)("are not asked for %s", async (_, permissions, enabled) => {
    serveRentals([rental(1)]);
    open([...permissions], "individual", enabled);
    await screen.findByRole("region", { name: "Negócios" });
    await act(async () => {});
    expect(read).toEqual([]);
    expect(screen.queryByRole("region", { name: "Locações" })).not.toBeInTheDocument();
  });
});
