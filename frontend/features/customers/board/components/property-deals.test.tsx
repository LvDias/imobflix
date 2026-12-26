import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { toast } from "sonner";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { CreateDeal, DealCounts, PropertyDeals } from "./property-deals";

type Card = components["schemas"]["DealCardDto"];

const push = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));

const flat = {
  id: "0193e0a0-0000-7000-8000-0000000000f1",
  code: "IM-0042",
  title: "Apartamento de 3 quartos, Setor Bueno",
  purpose: "sale" as const,
  sale_price_cents: 65_000_000,
};
const card = (n: number, more: Partial<Card> = {}): Card => ({
  id: `negocio-${n}`,
  version: 1,
  stage_id: "visita",
  customer: { contact_id: `cliente-${n}`, name: `Cliente ${n}` },
  value_cents: 35_000_000,
  labels: [],
  assignees: [{ id: "membro-ana", name: "Ana Exemplo" }],
  checklist: { done: 0, total: 0 },
  is_late: false,
  has_removed_floor_plan: false,
  possible_duplicate: false,
  updated_at: "2026-12-20T15:00:00Z",
  ...more,
});

let deals: Card[];
let created: unknown[];
let asked: string[];

const open = (
  property: Partial<Parameters<typeof PropertyDeals>[0]["property"]> = {},
  enabled = true,
  kind?: "agency",
  more: string[] = [],
) =>
  renderSignedIn(
    <>
      <CreateDeal property={{ ...flat, ...property }} />
      <PropertyDeals id="negocios" title="Negócios" property={{ ...flat, ...property }} />
      <DealCounts propertyId={flat.id}>
        {({ open, closed, total }) => <p>{`${open} abertos, ${closed} fechados, ${total} no total`}</p>}
      </DealCounts>
      <Toaster />
    </>,
    ["customer:read", "customer:write", "property:read", ...more],
    kind,
    enabled,
  );
const names = () => screen.getAllByRole("link").map((link) => link.textContent);

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
  push.mockReset();
  deals = [];
  created = [];
  asked = [];
  const bia = { id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", profiles: [] };
  server.use(
    http.get("*/api/deals", ({ request }) => {
      const params = new URL(request.url).searchParams;
      const [page, size] = [Number(params.get("page")), Number(params.get("per_page"))];
      expect(params.get("property_id")).toBe(flat.id);
      expect(params.get("sort")).toBe("open_first");
      asked.push(`${page} of ${size}`);
      const isOpen = ({ closed_on, loss_reason }: Card) => !closed_on && !loss_reason;
      const sorted = [...deals.filter(isOpen), ...deals.filter((deal) => !isOpen(deal))];
      const [open, closed] = [deals.filter(isOpen).length, deals.filter(({ closed_on }) => closed_on).length];
      return HttpResponse.json({
        data: sorted.slice((page - 1) * size, page * size),
        meta: { page, per_page: size, total: deals.length },
        counts: { open, closed },
      });
    }),
    http.get("*/api/stages", () => HttpResponse.json({ data: [{ id: "visita", name: "Visita", kind: "open" }] })),
    http.get("*/api/contacts", () => HttpResponse.json({ data: [bia], meta: { page: 1, per_page: 1, total: 1 } })),
    http.post("*/api/contacts/searches", () =>
      HttpResponse.json({ data: [bia], meta: { page: 1, per_page: 5, total: 1 } }),
    ),
    http.get("*/api/properties/:id/owners", () =>
      HttpResponse.json({
        data: { property_version: 1, owners: [{ contact_id: bia.id, name: bia.name, whatsapp: bia.whatsapp, is_removed: false }] },
      }),
    ),
    http.post("*/api/deals", async ({ request }) => {
      created.push(await request.json());
      return HttpResponse.json({ data: { id: "novo-negocio" } }, { status: 201 });
    }),
  );
});

it("lists the open ones first, and all of them when asked", async () => {
  deals = [card(1, { closed_on: "2026-12-01" }), card(2, { loss_reason: "price" }), card(3), card(4), card(5), card(6)];
  open();
  await screen.findByText("4 abertos, 1 fechados, 6 no total");
  expect(names()).toEqual(["Cliente 3", "Cliente 4", "Cliente 5", "Cliente 6", "Cliente 1"]);
  expect(await screen.findAllByText("Visita · Ana Exemplo")).toHaveLength(5);
  await userEvent.click(screen.getByRole("button", { name: "Ver todos (6)" }));
  await waitFor(() => expect(screen.getAllByRole("listitem")[5]).toHaveFocus());
  expect(names()).toHaveLength(6);
  expect(screen.queryByRole("button", { name: /^Ver todos|^Carregar mais/ })).not.toBeInTheDocument();
});

it("reads only the first five of many, and the others by pages", async () => {
  deals = Array.from({ length: 130 }, (_, index) => card(index));
  open();
  expect(await screen.findByText("130 abertos, 0 fechados, 130 no total")).toBeInTheDocument();
  expect(asked).toEqual(["1 of 5"]);
  await userEvent.click(screen.getByRole("button", { name: "Ver todos (130)" }));
  await waitFor(() => expect(names()).toHaveLength(20));
  await userEvent.click(screen.getByRole("button", { name: "Carregar mais" }));
  await waitFor(() => expect(screen.getAllByRole("listitem")[20]).toHaveFocus());
  expect(asked).toEqual(["1 of 5", "1 of 20", "2 of 20"]);
});

it("keeps the first five when the others fail, and tries again", async () => {
  deals = Array.from({ length: 6 }, (_, index) => card(index));
  open();
  const button = await screen.findByRole("button", { name: "Ver todos (6)" });
  server.use(http.get("*/api/deals", () => HttpResponse.json({ error: { code: "error" } }, { status: 400 }), { once: true }));
  await userEvent.click(button);
  expect(await screen.findByText("Não foi possível carregar mais.")).toBeInTheDocument();
  expect(names()).toHaveLength(5);
  await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
  await waitFor(() => expect(names()).toHaveLength(6));
});

it("creates a deal of the property, with its price, and opens it", async () => {
  open();
  const region = await screen.findByRole("region", { name: "Negócios" });
  expect(await within(region).findByText("Nenhum negócio com este imóvel.")).toBeInTheDocument();
  await userEvent.click(within(region).getByRole("button", { name: "Criar negócio" }));
  const dialog = await screen.findByRole("dialog", { name: "Novo negócio" });
  expect(dialog).toHaveTextContent(flat.title);
  expect(within(dialog).queryByLabelText("Imóvel (opcional)")).not.toBeInTheDocument();
  expect(within(dialog).getByLabelText("Valor em reais (opcional)")).toHaveValue("650.000,00");
  await userEvent.type(within(dialog).getByRole("searchbox"), "Bia");
  await userEvent.click(await within(dialog).findByRole("button", { name: /Bia Inventada/ }));
  const wants = within(dialog).getByRole("radiogroup", { name: "O cliente quer" });
  await waitFor(() => expect(wants.contains(document.activeElement)).toBe(true));
  expect(within(wants).queryByRole("radio", { checked: true })).not.toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("radio", { name: "Comprar" }));
  expect(await within(dialog).findByText("Bia Inventada é proprietário deste imóvel.")).toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("radio", { name: "Vender" }));
  expect(within(dialog).queryByText(/é proprietário/)).not.toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("radio", { name: "Comprar" }));
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(push).toHaveBeenCalledExactlyOnceWith("/negocios/novo-negocio"));
  expect(created).toEqual([
    { contact_id: "bia", intent: "buy", source: null, property_id: flat.id, value_cents: 65_000_000, action_id: expect.any(String) },
  ]);
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});

it.each([
  ["sale_and_rent" as const, "Para alugar, marque follow-ups no cliente e, ao fechar, registre a locação na ficha do imóvel."],
  ["sale" as const, ""],
])("a deal of a property for %s says the way of a rental only when it may be one", async (purpose, text) => {
  open({ purpose }, true, undefined, ["property:write"]);
  await userEvent.click((await screen.findAllByRole("button", { name: "Criar negócio" }))[0]);
  const dialog = within(await screen.findByRole("dialog", { name: "Novo negócio" }));
  expect(dialog.getByRole("radiogroup", { name: "O cliente quer" })).toHaveAccessibleDescription(text);
});

it("offers no deal in the section of a property only for rent", async () => {
  open({ purpose: "rent" });
  const region = await screen.findByRole("region", { name: "Negócios" });
  expect(await within(region).findByText("Nenhum negócio com este imóvel.")).toBeInTheDocument();
  expect(within(region).queryByRole("button")).not.toBeInTheDocument();
});

it("keeps the deals of an anonymized property, without the button of the section", async () => {
  deals = [];
  open({ anonymized_at: "2026-12-20T15:00:00Z" });
  const region = await screen.findByRole("region", { name: "Negócios" });
  await within(region).findByText("Nenhum negócio com este imóvel.");
  expect(within(region).queryByRole("button")).not.toBeInTheDocument();
});

it("fails alone", async () => {
  server.use(http.get("*/api/deals", () => HttpResponse.json({ error: { code: "error" } }, { status: 500 })));
  open();
  expect(await screen.findByText("Não foi possível carregar os negócios deste imóvel.")).toBeInTheDocument();
  expect(screen.getByText("0 abertos, 0 fechados, 0 no total")).toBeInTheDocument();
});

it("creates a deal of a property of the agency, without asking for the owners that the person does not see", async () => {
  const asked = vi.fn();
  server.use(
    http.get("*/api/properties/:id/owners", () => {
      asked();
      return HttpResponse.json({ error: { code: "not_found" } }, { status: 404 });
    }),
  );
  open({ listing: { sees_everything: false } }, true, "agency");
  const region = await screen.findByRole("region", { name: "Negócios" });
  expect(await within(region).findByText("Nenhum negócio seu com este imóvel.")).toBeInTheDocument();
  await userEvent.click(within(region).getByRole("button", { name: "Criar negócio" }));
  const dialog = await screen.findByRole("dialog", { name: "Novo negócio" });
  await userEvent.type(within(dialog).getByRole("searchbox"), "Bia");
  await userEvent.click(await within(dialog).findByRole("button", { name: /Bia Inventada/ }));
  await userEvent.click(within(dialog).getByRole("radio", { name: "Comprar" }));
  await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(created).toEqual([expect.objectContaining({ contact_id: "bia", property_id: flat.id })]));
  expect(asked).not.toHaveBeenCalled();
});

it.each([
  ["a colleague", false, "caio", true],
  ["the captor", true, "caio", false],
  ["an admin as the captor", false, null, false],
])("before creating a deal, tells %s who will follow it", async (_, is_captor, following_captor_id, said) => {
  const listing = { sees_everything: is_captor, is_captor, captor: { name: "Caio Captador" }, following_captor_id };
  open({ listing }, true, "agency");
  const region = await screen.findByRole("region", { name: "Negócios" });
  await userEvent.click(await within(region).findByRole("button", { name: "Criar negócio" }));
  const dialog = await screen.findByRole("dialog", { name: "Novo negócio" });
  expect(dialog).toHaveTextContent(flat.title);
  if (said) expect(dialog).toHaveTextContent("Caio Captador vai acompanhar este negócio: vê a etapa, a data,");
  else expect(dialog).not.toHaveTextContent("vai acompanhar");
});
