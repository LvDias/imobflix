import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import type { ChosenPlan, DevelopmentSlots, PropertySlots } from "@/features/customers/shared/components/property-slots";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { DealPage } from "./deal-page";
import { openDeal, refuse, serveDeal } from "./test-support";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";

type Schemas = components["schemas"];

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), push: vi.fn(), back: vi.fn() }) }));

const palms = { id: "0193e0a0-0000-7000-8000-0000000000e1", name: "Residencial das Palmeiras", developer_name: "Construtora Exemplo" };
const plan = { id: "0193e0a0-0000-7000-8000-0000000000a1", name: "2 quartos com suíte" };
const linked: Schemas["LinkedDevelopmentDto"] = {
  ...palms,
  is_removed: false,
  floor_plan: { ...plan, is_removed: false },
  current_price: null,
};
const properties: PropertySlots = { Search: () => null, Linked: ({ code }) => <p>{code}</p> };

let choice: ChosenPlan;
let deal: Schemas["DealDto"];
let changes: unknown[];

const slots: DevelopmentSlots = {
  Unit: ({ deal, onChoose }) => (
    <button type="button" onClick={() => void onChoose(deal.version, "u1")}>
      {deal.unit_id ?? "Sem unidade"}, {deal.is_open ? "aberto" : "encerrado"}
    </button>
  ),
  Search: ({ error, onPick, ref }) => (
    <label>
      Buscar empreendimento
      <input ref={ref} />
      <span>{error}</span>
      <button type="button" onClick={() => onPick(palms)}>
        {palms.name}
      </button>
    </label>
  ),
  Plans: ({ developmentId, error, onChange }) => (
    <div>
      <p>Plantas de {developmentId}</p>
      <p>{error}</p>
      <button type="button" onClick={() => onChange(choice)}>
        {plan.name}
      </button>
      <button type="button" onClick={() => onChange({ ...choice, plan: null, price: null })}>
        Ainda não sei
      </button>
    </div>
  ),
};

const open = (developments = true, units = false) =>
  (openRowsWhenShown("Ver tudo"), renderSignedIn(
    <NuqsTestingAdapter hasMemory>
      <DealPage id={openDeal.id} property={properties} development={slots} />
      <Toaster />
    </NuqsTestingAdapter>,
    ["customer:read", "customer:write", "deal:close", "property:read", "property:write"],
    "individual",
    true,
    developments,
    false,
    undefined,
    undefined,
    undefined,
    units,
  ));
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const section = () => screen.findByRole("region", { name: "Imóvel e valores" });

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
  serveMembers([member("membro-ana", "Ana Exemplo", true)]);
  choice = {
    plan,
    use: "residential",
    type: "Apartamento",
    price: { price_cents: 59_600_000, expired_on: null },
    is_unavailable: false,
  };
  deal = openDeal;
  changes = [];
  serveDeal(() => deal);
  server.use(
    http.patch("*/api/deals/:id", async ({ request }) => {
      const body = (await request.json()) as Record<string, unknown>;
      changes.push(body);
      deal = { ...deal, version: deal.version + 1, linked_development: body.development_id ? linked : null };
      return HttpResponse.json({ data: { id: deal.id, version: deal.version, stage_id: deal.stage_id } });
    }),
  );
});

describe("linking a deal to a development", () => {
  const choose = async () => {
    await press("Ligar a um empreendimento");
    await press(palms.name);
  };

  it("asks for the floor plan, says what changes, and lands on the section", async () => {
    open();
    await choose();
    const dialog = screen.getByRole("dialog", { name: "Ligar a um empreendimento" });
    await waitFor(() => expect(within(dialog).getByText(palms.name).closest("p")).toHaveFocus());
    await press("Ligar empreendimento");
    expect(await within(dialog).findByText("Escolha a planta ou Ainda não sei.")).toBeInTheDocument();
    expect(changes).toEqual([]);
    await press(plan.name);
    for (const text of [
      "“Apartamento Exemplo” → para “Residencial das Palmeiras, 2 quartos com suíte”",
      "“Residencial Inventado” → para “Residencial das Palmeiras”",
      "Planta: de não informado → para “2 quartos com suíte”",
      "O valor do negócio continua R$ 350.000,00. Na tabela, a planta está por R$ 596.000,00.",
    ]) {
      expect(dialog).toHaveTextContent(text);
    }
    expect(dialog).not.toHaveTextContent("Uso:");
    await press("Ligar empreendimento");
    expect(await screen.findByText("Empreendimento ligado ao negócio.")).toBeInTheDocument();
    expect(changes).toEqual([{ version: 4, development_id: palms.id, floor_plan_id: plan.id }]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Imóvel e valores" })).toHaveFocus());
    const area = await section();
    expect(within(area).getByRole("link", { name: palms.name })).toHaveAttribute(
      "href",
      `/imoveis/empreendimentos/${palms.id}`,
    );
    expect(within(area).getByText("Escreva o número da unidade na descrição, não no título.")).toBeInTheDocument();
    expect(within(area).queryByRole("button", { name: "Ligar a um imóvel" })).not.toBeInTheDocument();
  });

  it("fills an empty value only from a price list in force", async () => {
    deal = { ...deal, value_cents: null };
    open();
    await choose();
    await press(plan.name);
    expect(await screen.findByText("Valor: R$ 596.000,00")).toBeInTheDocument();
    choice = { ...choice, price: { price_cents: 59_600_000, expired_on: "2027-01-31" }, is_unavailable: true };
    await press(plan.name);
    expect(
      await screen.findByText(
        "O valor não foi preenchido: a tabela venceu em 31/01/2027. O último preço era R$ 596.000,00.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Esta planta está marcada como Indisponível. Confirme com a construtora."),
    ).toBeInTheDocument();
  });

  it("keeps the floor plan typed in the deal while the person does not know it", async () => {
    open();
    await choose();
    await press("Ainda não sei");
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent("→ para “Residencial das Palmeiras”");
    expect(dialog).not.toHaveTextContent("Planta: de");
    await press("Ligar empreendimento");
    await waitFor(() => expect(changes).toEqual([{ version: 4, development_id: palms.id, floor_plan_id: null }]));
  });

  it.each([
    ["the one copied from the linked floor plan goes", plan.name, true],
    ["one typed over it stays", "2 quartos, com lavabo", false],
  ])("without a floor plan, %s", async (_, floor_plan, goes) => {
    deal = { ...deal, floor_plan, linked_development: linked };
    open();
    await press("Trocar o empreendimento ligado");
    await press(palms.name);
    await press("Ainda não sei");
    const dialog = screen.getByRole("dialog");
    if (goes) expect(dialog).toHaveTextContent("Planta: de “2 quartos com suíte” → para não informado");
    else expect(dialog).not.toHaveTextContent("Planta: de");
  });

  it("goes back to the search when the development is refused", async () => {
    const gone = "Este empreendimento não está mais cadastrado.";
    server.use(http.patch("*/api/deals/:id", () => refuse(422, "validation_error", "development_id", gone)));
    open();
    await choose();
    await press(plan.name);
    await press("Ligar empreendimento");
    expect(await screen.findByText(gone)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByLabelText(/Buscar empreendimento/)).toHaveFocus());
  });
});

describe("a deal with a development", () => {
  it.each([
    ["another price in force", { price_cents: 61_000_000, state: "in_force" as const }, "Na tabela atual: R$ 610.000,00."],
    ["the price of the deal", { price_cents: 35_000_000, state: "in_force" as const }, null],
    [
      "an expired price",
      { price_cents: 35_000_000, state: "expired" as const, ends_on: "2027-01-31" },
      "Na última tabela: R$ 350.000,00, vencida em 31/01/2027.",
    ],
  ])("says the price of today: %s", async (_, current_price, text) => {
    deal = { ...deal, linked_development: { ...linked, current_price } };
    open();
    const area = await section();
    expect(await within(area).findByText(plan.name)).toBeInTheDocument();
    if (text) expect(area).toHaveTextContent(text);
    else expect(area).not.toHaveTextContent(/Na tabela atual|Na última tabela/);
  });

  it.each([
    ["was never chosen", null, "Planta não escolhida"],
    ["was removed", { ...plan, is_removed: true }, "A planta ligada foi removida."],
  ])("chooses the floor plan alone when it %s", async (_, floor_plan, text) => {
    deal = { ...deal, linked_development: { ...linked, floor_plan } };
    open();
    expect(await within(await section()).findByText(text)).toBeInTheDocument();
    await press("Escolher planta");
    const dialog = await screen.findByRole("dialog", { name: "Escolher planta" });
    expect(within(dialog).queryByLabelText(/Buscar empreendimento/)).not.toBeInTheDocument();
    await press(plan.name);
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(changes).toEqual([{ version: 4, development_id: palms.id, floor_plan_id: plan.id }]));
  });

  it("lets another one be chosen, and changed again, when the linked one is refused", async () => {
    const gone = "Este empreendimento não está mais cadastrado.";
    server.use(http.patch("*/api/deals/:id", () => refuse(422, "validation_error", "development_id", gone)));
    deal = { ...deal, linked_development: { ...linked, floor_plan: null } };
    open();
    await press("Escolher planta");
    const dialog = await screen.findByRole("dialog", { name: "Escolher planta" });
    expect(within(dialog).queryByRole("button", { name: "Escolher outro" })).not.toBeInTheDocument();
    await press(plan.name);
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText(gone)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: palms.name }));
    await userEvent.click(await within(dialog).findByRole("button", { name: "Escolher outro" }));
    await waitFor(() => expect(within(dialog).getByLabelText(/Buscar empreendimento/)).toHaveFocus());
  });

  it("is unlinked, and keeps the title and the values", async () => {
    deal = { ...deal, linked_development: linked };
    open();
    await press("Desligar o empreendimento");
    const question = await screen.findByRole("alertdialog", { name: "Desligar este empreendimento?" });
    expect(question).toHaveTextContent("O título e os valores continuam no negócio.");
    await userEvent.click(within(question).getByRole("button", { name: "Desligar" }));
    expect(await screen.findByText("Empreendimento desligado.")).toBeInTheDocument();
    expect(changes).toEqual([{ version: 4, development_id: null, floor_plan_id: null }]);
  });

  it("says when it was removed, and in a closed deal changes nothing", async () => {
    deal = { ...deal, closed_on: "2026-12-20", linked_development: { ...linked, is_removed: true } };
    open();
    const area = await section();
    expect(await within(area).findByText("O empreendimento ligado foi removido.")).toBeInTheDocument();
    expect(within(area).queryByRole("button", { name: /Trocar|Desligar|Escolher planta/ })).not.toBeInTheDocument();
  });

  it("gives the unit the deal and its version, only with a floor plan and the units turned on", async () => {
    deal = { ...deal, linked_development: { ...linked, unit_id: null } };
    const { unmount } = open(true, true);
    await userEvent.click(await within(await section()).findByRole("button", { name: "Sem unidade, aberto" }));
    await waitFor(() => expect(changes).toEqual([{ version: 4, unit_id: "u1" }]));
    unmount();
    for (const [linked_development, units] of [
      [{ ...linked, unit_id: null }, false],
      [{ ...linked, floor_plan: null }, true],
    ] as const) {
      deal = { ...openDeal, linked_development };
      const { unmount } = open(true, units);
      expect(await within(await section()).findByRole("link", { name: palms.name })).toBeInTheDocument();
      expect(screen.queryByText(/Sem unidade/)).not.toBeInTheDocument();
      unmount();
    }
  });

  it("offers nothing while developments are turned off", async () => {
    open(false);
    expect(await screen.findByRole("button", { name: "Ligar a um imóvel" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ligar a um empreendimento" })).not.toBeInTheDocument();
  });
});
