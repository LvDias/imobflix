import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import type { FoundProperty, PropertySlots } from "@/features/customers/shared/components/property-slots";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { DealPage } from "./deal-page";
import { bia, caio, openDeal, refuse, serveDeal } from "./test-support";

type Schemas = components["schemas"];

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), push: vi.fn(), back: vi.fn() }) }));

const flat: FoundProperty = {
  id: "0193e0a0-0000-7000-8000-0000000000f1",
  code: "IM-0042",
  title: "Apartamento de 3 quartos, Setor Bueno",
  use: "commercial",
  type: "Apartamento",
  sale_price_cents: 65_000_000,
};
const linked = { id: flat.id, code: flat.code, is_removed: false, lacks_owner_in_deal: true };
const rui = { contact_id: "0193e0a0-0000-7000-8000-0000000000c1", name: "Rui Inventado" };
const buyer = { contact_id: bia.contact_id, role: "buyer" };

const slots: PropertySlots = {
  Search: ({ onPick, error, ref }) => (
    <label>
      Buscar imóvel
      <input ref={ref} />
      <span>{error}</span>
      <button type="button" onClick={() => onPick(flat)}>
        {flat.title}
      </button>
    </label>
  ),
  Linked: ({ id, code }) => <a href={`/imoveis/${id}`}>{code}</a>,
};

let deal: Schemas["DealDto"];
let changes: Record<string, unknown>[];
let owners: { contact_id: string; name: string }[];

const permissions = ["customer:read", "customer:write", "deal:close", "property:read", "property:write"];
const open = (enabled = true) =>
  renderSignedIn(
    <NuqsTestingAdapter hasMemory>
      <DealPage id={openDeal.id} property={slots} />
      <Toaster />
    </NuqsTestingAdapter>,
    permissions,
    "individual",
    enabled,
  );
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const section = (name: string) => screen.findByRole("region", { name });

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
  serveMembers([member("membro-ana", "Ana Exemplo", true)]);
  deal = { ...openDeal, parties: openDeal.parties.slice(0, 1) };
  changes = [];
  owners = [rui];
  serveDeal(() => deal);
  server.use(
    http.get("*/api/properties/:id/owners", () =>
      HttpResponse.json({
        data: {
          property_version: 1,
          owners: owners.map((owner) => ({ ...owner, whatsapp: "+5562999990000", is_removed: false })),
        },
      }),
    ),
    http.patch("*/api/deals/:id", async ({ request }) => {
      const body = (await request.json()) as Record<string, unknown>;
      changes.push(body);
      deal = { ...deal, version: deal.version + 1 };
      if ("property_id" in body) deal.linked_property = body.property_id ? linked : null;
      return HttpResponse.json({ data: { id: deal.id, version: deal.version, stage_id: deal.stage_id } });
    }),
  );
});

describe("linking", () => {
  const choose = async () => {
    await press("Ligar a um imóvel");
    await press(flat.title);
  };

  it("says what changes, links with the owner who was ticked, and lands on the section", async () => {
    open();
    await choose();
    expect(await screen.findByRole("heading", { name: "O que muda no negócio" })).toHaveFocus();
    const dialog = screen.getByRole("dialog", { name: "Ligar a um imóvel" });
    expect(dialog).toHaveTextContent("“Apartamento Exemplo” → para “Apartamento de 3 quartos, Setor Bueno”");
    expect(dialog).toHaveTextContent("Uso: de Residencial → para Comercial");
    expect(dialog).not.toHaveTextContent("Tipo:");
    expect(dialog).toHaveTextContent("O valor do negócio continua R$ 350.000,00. O imóvel está por R$ 650.000,00.");
    const owner = await within(dialog).findByRole("checkbox", { name: rui.name });
    expect(owner).not.toBeChecked();
    await userEvent.click(owner);
    await press("Ligar imóvel");
    expect(await screen.findByText("Imóvel ligado ao negócio.")).toBeInTheDocument();
    expect(changes).toEqual([
      { version: 4, property_id: flat.id, parties: [buyer, { contact_id: rui.contact_id, role: "seller" }] },
    ]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Imóvel e valores" })).toHaveFocus());
    expect(screen.getByRole("link", { name: flat.code })).toBeInTheDocument();
  });

  it("fills an empty value, and leaves the participants alone when nobody was ticked", async () => {
    deal = { ...deal, value_cents: null };
    open();
    await choose();
    expect(await screen.findByText("Valor: R$ 650.000,00")).toBeInTheDocument();
    await press("Ligar imóvel");
    await waitFor(() => expect(changes).toEqual([{ version: 4, property_id: flat.id }]));
  });

  it("has no checkbox for an owner who is already there", async () => {
    owners = [bia];
    open();
    await choose();
    expect(await screen.findByText(`${bia.name} já participa`)).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("asks for a property, and goes back to the search with the refusal", async () => {
    const message = "Este imóvel não está mais cadastrado.";
    server.use(http.patch("*/api/deals/:id", () => refuse(422, "validation", "property_id", message)));
    open();
    await press("Ligar a um imóvel");
    await press("Ligar imóvel");
    expect(await screen.findByText("Escolha um imóvel.")).toBeInTheDocument();
    await press(flat.title);
    await press("Ligar imóvel");
    expect(await screen.findByText(message)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByLabelText(/^Buscar imóvel/)).toHaveFocus());
  });

  it("gives the search back with another choice", async () => {
    open();
    await choose();
    await press("Escolher outro");
    await waitFor(() => expect(screen.getByLabelText(/^Buscar imóvel/)).toHaveFocus());
  });
});

describe("a linked property", () => {
  beforeEach(() => {
    deal = { ...deal, linked_property: linked };
  });

  it("is taken away after a question, and keeps the text", async () => {
    open();
    expect(await section("Imóvel e valores")).toHaveTextContent(
      "Estes dados são do negócio. Mudar o imóvel depois não muda aqui.",
    );
    await press("Desligar o imóvel");
    const dialog = await screen.findByRole("alertdialog", { name: "Desligar este imóvel?" });
    expect(dialog).toHaveTextContent("O título e os valores continuam no negócio.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desligar" }));
    expect(await screen.findByText("Imóvel desligado.")).toBeInTheDocument();
    expect(changes).toEqual([{ version: 4, property_id: null }]);
    expect(await screen.findByRole("button", { name: "Ligar a um imóvel" })).toBeInTheDocument();
  });

  it("says that it was removed, without a link to it", async () => {
    deal = { ...deal, linked_property: { ...linked, is_removed: true } };
    open();
    expect(await screen.findByText("O imóvel ligado foi removido.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: flat.code })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Trocar o imóvel ligado" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Incluir proprietário" })).not.toBeInTheDocument();
  });

  it("stays in a closed deal, without a button", async () => {
    deal = { ...deal, closed_on: "2026-12-20", missing: null };
    open();
    expect(await screen.findByRole("link", { name: flat.code })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Trocar|Desligar|Ligar a|Incluir/ })).not.toBeInTheDocument();
  });

  it("offers its owner among the participants while there is no seller", async () => {
    open();
    await press("Incluir proprietário");
    await press("Incluir");
    expect(await screen.findByText("Escolha quem incluir.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: rui.name }));
    await press("Incluir");
    expect(await screen.findByText("Proprietário incluído no negócio.")).toBeInTheDocument();
    expect(changes).toEqual([{ version: 4, parties: [buyer, { contact_id: rui.contact_id, role: "seller" }] }]);
  });

  it("does not offer the owner when somebody already sells", async () => {
    deal = { ...deal, parties: [...deal.parties, { ...caio, role: "seller", whatsapp: "+5562999990000", is_main: false }] };
    open();
    await section("Participantes");
    expect(screen.queryByRole("button", { name: "Incluir proprietário" })).not.toBeInTheDocument();
  });
});

it("shows nothing of it with properties turned off", async () => {
  open(false);
  await section("Imóvel e valores");
  expect(screen.queryByRole("button", { name: "Ligar a um imóvel" })).not.toBeInTheDocument();
});
