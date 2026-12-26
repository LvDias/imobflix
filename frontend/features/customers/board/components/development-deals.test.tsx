import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { CreateDevelopmentDeal, DevelopmentDeals } from "./development-deals";

type Card = components["schemas"]["DealCardDto"];

const push = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));

const plan = { id: "planta", name: "2 quartos com suíte", availability: "available" as const, price: { price_cents: 59_600_000 } };
const palms = {
  id: "empreendimento",
  name: "Residencial das Palmeiras",
  developer: { name: "Construtora Exemplo" },
  floor_plans: [plan],
  price_list: { state: "in_force", ends_on: "2027-01-31" },
};
const card = (n: number, linked_floor_plan_id?: string): Card => ({
  id: `negocio-${n}`,
  version: 1,
  stage_id: "visita",
  customer: { contact_id: `cliente-${n}`, name: `Cliente ${n}` },
  linked_floor_plan_id,
  has_removed_floor_plan: false,
  labels: [],
  assignees: [],
  checklist: { done: 0, total: 0 },
  is_late: false,
  possible_duplicate: false,
  updated_at: "2026-12-20T15:00:00Z",
});

let deals: Card[];
let created: unknown[];
let reads: number;

const open = (ui: React.ReactNode, enabled = true) =>
  renderSignedIn(ui, ["customer:read", "customer:write", "property:read"], "individual", true, enabled);

beforeEach(() => {
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
  push.mockReset();
  deals = [];
  created = [];
  reads = 0;
  const bia = { id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", profiles: [] };
  const found = () => HttpResponse.json({ data: [bia], meta: { page: 1, per_page: 5, total: 1 } });
  server.use(
    http.get("*/api/deals", ({ request }) => {
      reads += 1;
      expect(new URL(request.url).searchParams.get("development_id")).toBe(palms.id);
      return HttpResponse.json({ data: deals, meta: { page: 1, per_page: 5, total: deals.length }, counts: { open: deals.length, closed: 0 } });
    }),
    http.get("*/api/stages", () => HttpResponse.json({ data: [{ id: "visita", name: "Visita", kind: "open" }] })),
    http.get("*/api/contacts", found),
    http.post("*/api/contacts/searches", found),
    http.post("*/api/deals", async ({ request }) => {
      created.push(await request.json());
      return HttpResponse.json({ data: { id: "novo-negocio" } }, { status: 201 });
    }),
  );
});

const fillDeal = async (dialog: HTMLElement) => {
  await userEvent.type(within(dialog).getByRole("searchbox"), "Bia");
  await userEvent.click(await within(dialog).findByRole("button", { name: /Bia Inventada/ }));
  await userEvent.click(within(dialog).getByRole("radio", { name: "Comprar" }));
};

it("says the floor plan of each deal, or that it was not chosen or was removed", async () => {
  deals = [card(1, plan.id), card(2), { ...card(3), has_removed_floor_plan: true }];
  open(<DevelopmentDeals id="negocios" title="Negócios" development={palms} />);
  const rows = await screen.findAllByRole("listitem");
  expect(rows[0]).toHaveTextContent(`Cliente 1${plan.name}`);
  expect(rows[1]).toHaveTextContent("Cliente 2Planta não escolhida");
  expect(rows[2]).toHaveTextContent("Cliente 3Planta removida");
});

it("offers the first deal, still without a floor plan", async () => {
  open(<DevelopmentDeals id="negocios" title="Negócios" development={palms} />);
  expect(await screen.findByText("Nenhum negócio com este empreendimento.")).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Criar negócio" }));
  const dialog = await screen.findByRole("dialog", { name: "Novo negócio" });
  expect(dialog).toHaveTextContent("Planta não escolhida");
  await fillDeal(dialog);
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  await waitFor(() =>
    expect(created).toEqual([
      { contact_id: "bia", intent: "buy", source: null, development_id: palms.id, floor_plan_id: null, value_cents: null, action_id: expect.any(String) },
    ]),
  );
});

it("offers it in the header too, without a floor plan and without a value", async () => {
  open(<CreateDevelopmentDeal development={palms} />);
  await userEvent.click(screen.getByRole("button", { name: "Criar negócio" }));
  const dialog = await screen.findByRole("dialog", { name: "Novo negócio" });
  expect(dialog).toHaveTextContent(palms.name);
  expect(within(dialog).getByText("Planta não escolhida. Você pode escolher depois, no negócio.")).toBeInTheDocument();
  expect(within(dialog).getByLabelText("Valor em reais (opcional)")).toHaveValue("");
  expect(dialog).not.toHaveTextContent("Tabela vencida");
});

it("creates a deal of a floor plan with its price in force", async () => {
  open(<CreateDevelopmentDeal development={palms} plan={plan} />);
  await userEvent.click(screen.getByRole("button", { name: `Criar negócio ${plan.name}` }));
  const dialog = await screen.findByRole("dialog", { name: "Novo negócio" });
  expect(dialog).toHaveTextContent(palms.name);
  expect(dialog).not.toHaveTextContent("Você pode escolher depois");
  expect(within(dialog).queryByLabelText("Imóvel (opcional)")).not.toBeInTheDocument();
  expect(within(dialog).getByLabelText("Valor em reais (opcional)")).toHaveValue("596.000,00");
  await fillDeal(dialog);
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(push).toHaveBeenCalledExactlyOnceWith("/negocios/novo-negocio"));
  expect(created).toEqual([
    { contact_id: "bia", intent: "buy", source: null, development_id: palms.id, floor_plan_id: plan.id, value_cents: 59_600_000, action_id: expect.any(String) },
  ]);
});

it("leaves the value of an expired list to who types it, and warns of an unavailable floor plan", async () => {
  const expired = { ...palms, price_list: { state: "expired", ends_on: "2027-01-31" } };
  open(<CreateDevelopmentDeal development={expired} plan={{ ...plan, availability: "unavailable" }} />);
  await userEvent.click(screen.getByRole("button", { name: /^Criar negócio/ }));
  const value = await screen.findByLabelText("Valor em reais (opcional)");
  expect(value).toHaveValue("");
  expect(value).toHaveAccessibleDescription(
    "O valor não foi preenchido: a tabela venceu em 31/01/2027. O último preço era R$ 596.000,00.",
  );
  expect(screen.getByText("Esta planta está marcada como Indisponível. Confirme com a construtora.")).toBeInTheDocument();
});

it.each([
  ["without a floor plan", undefined],
  ["of a floor plan without a price", { ...plan, price: null }],
])("says that the price list expired beside the value of a deal %s", async (_, chosen) => {
  const expired = { ...palms, price_list: { state: "expired", ends_on: "2027-01-31" } };
  open(<CreateDevelopmentDeal development={expired} plan={chosen} />);
  await userEvent.click(screen.getByRole("button", { name: /^Criar negócio/ }));
  const value = await screen.findByLabelText("Valor em reais (opcional)");
  expect(value).toHaveValue("");
  expect(value).toHaveAccessibleDescription("Tabela vencida em 31/01/2027. Confirme com a construtora.");
});

it("asks for nothing while developments are turned off", async () => {
  const { client } = open(<DevelopmentDeals id="negocios" title="Negócios" development={palms} />, false);
  await waitFor(() => expect(client.isFetching()).toBe(0));
  expect(reads).toBe(0);
});
