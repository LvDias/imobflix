import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";
import type { PropertySearch } from "@/features/customers/shared/components/search-text";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import type { MatchingProperty, StoredSearch } from "../api/use-property-search";
import { ContactPage } from "./contact-page";
import { bia, refuse, serveRecord } from "./test-support";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn() }) }));

const nothing: PropertySearch = { districts: [], categories: [] };
const house: MatchingProperty = {
  id: "casa",
  code: "IM-0042",
  title: "Casa Inventada",
  is_for_sale: true,
  is_for_rent: false,
  category: "house",
  state: "GO",
  city: "Goiânia",
  district: "Setor Bueno",
  bedrooms: 3,
  sale_price_cents: 48_000_000,
};
const fillFirst = "Preencha o que o cliente procura para ver os imóveis que combinam.";

let stored: StoredSearch | null;
let found: MatchingProperty[];
let refused: Response | undefined;
let sent: unknown[];
const asked = vi.fn();

function open({ isOn = true, permissions = ["customer:read", "customer:write", "property:read"] } = {}) {
  serveRecord();
  openRowsWhenShown();
  return renderSignedIn(
    <>
      <ContactPage id={bia.id} />
      <Toaster />
    </>,
    permissions,
    "individual",
    true,
    false,
    false,
    undefined,
    undefined,
    false,
    false,
    isOn || undefined,
  );
}

const block = async (name: string) => within(await screen.findByRole("region", { name }));
async function openSheet(button = "Preencher o que procura") {
  await userEvent.click(await (await block("O que procura")).findByRole("button", { name: button }));
  return within(await screen.findByRole("dialog", { name: "O que procura" }));
}
type Sheet = Awaited<ReturnType<typeof openSheet>>;
const save = (sheet: Sheet) => userEvent.click(sheet.getByRole("button", { name: "Salvar" }));

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  stored = null;
  found = [];
  refused = undefined;
  sent = [];
  asked.mockClear();
  server.use(
    http.get("*/api/properties/of-owner/:id", () => HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
    http.get("*/api/contacts/:id/property-search", () => {
      asked();
      return HttpResponse.json({ data: stored });
    }),
    http.get("*/api/contacts/:id/matching-properties", ({ request }) => {
      const page = Number(new URL(request.url).searchParams.get("page"));
      return HttpResponse.json({
        data: found.slice((page - 1) * 10, page * 10),
        meta: { page, per_page: 10, total: found.length },
      });
    }),
    http.put("*/api/contacts/:id/property-search", async ({ request }) => {
      const body = (await request.json()) as { search: PropertySearch };
      sent.push(body);
      if (refused) return refused.clone();
      stored = { version: (stored?.version ?? 0) + 1, search: body.search };
      return new HttpResponse(null, { status: 204 });
    }),
  );
});

it.each([
  ["while it is off", { isOn: false }],
  ["to who does not read properties", { permissions: ["customer:read", "customer:write"] }],
])("shows and asks nothing %s", async (_, options) => {
  open(options);
  await screen.findByRole("region", { name: "Perfil e origem" });
  expect(screen.queryByRole("region", { name: /procura|combinam/ })).not.toBeInTheDocument();
  expect(within(screen.getByLabelText("Ir para")).queryByRole("option", { name: /procura|combinam/ })).not.toBeInTheDocument();
  expect(asked).not.toHaveBeenCalled();
});

it("writes down what the customer said, and then shows what fits and why", async () => {
  open();
  const matching = await block("Imóveis que combinam");
  expect(await matching.findByText(fillFirst)).toBeInTheDocument();
  const sheet = await openSheet();
  await userEvent.click(sheet.getByRole("radio", { name: "Comprar" }));
  await userEvent.type(sheet.getByLabelText("Cidade"), "Goiânia");
  await userEvent.type(sheet.getByLabelText("Estado"), "GO");
  await userEvent.type(sheet.getByRole("textbox", { name: "Bairros" }), "Marista{Enter}");
  // Typed and not added: it is saved too.
  await userEvent.type(sheet.getByRole("textbox", { name: "Bairros" }), "Setor Bueno");
  const types = sheet.getByRole("button", { name: "Tipos de imóvel" });
  expect(types).toHaveAccessibleDescription("Nada ainda");
  await userEvent.click(types);
  await userEvent.click(sheet.getByRole("checkbox", { name: "Sobrado" }));
  await userEvent.click(sheet.getByRole("checkbox", { name: "Casa" }));
  await userEvent.click(types);
  expect(types).toHaveAccessibleDescription("Casa, Sobrado");
  expect(sheet.queryByRole("checkbox", { name: "Casa" })).not.toBeInTheDocument();
  await userEvent.selectOptions(sheet.getByLabelText("Quartos"), "3 ou mais");
  await userEvent.type(sheet.getByLabelText("Preço até"), "500000");
  found = [house];
  await save(sheet);
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(screen.getByText("O que procura foi salvo.")).toBeInTheDocument();
  expect(sent).toEqual([
    {
      version: null,
      search: {
        purpose: "sale",
        state: "GO",
        city: "Goiânia",
        districts: ["Marista", "Setor Bueno"],
        categories: ["house", "townhouse"],
        bedrooms_from: 3,
        price_from_cents: null,
        price_to_cents: 50_000_000,
      },
    },
  ]);

  const shown = await block("O que procura");
  expect(await shown.findByText("Goiânia, GO")).toBeInTheDocument();
  for (const text of ["Comprar", "Marista, Setor Bueno", "Casa, Sobrado", "3 ou mais", "Até R$ 500.000,00"]) {
    expect(shown.getByText(text)).toBeInTheDocument();
  }
  expect(await matching.findByRole("link", { name: "Casa Inventada" })).toHaveAttribute("href", "/imoveis/casa");
  expect(matching.getByText("IM-0042 · R$ 480.000,00")).toBeInTheDocument();
  const reasons = ["À venda", "Cidade: Goiânia", "Bairro: Setor Bueno", "Casa", "3 quartos", "Preço dentro do que procura"];
  for (const reason of reasons) expect(matching.getByText(reason)).toBeInTheDocument();
  expect(matching.getByText("O Imobflix não avisa o cliente.")).toBeInTheDocument();
});

it("says what does not make sense alone, on the field, and sends nothing", async () => {
  open();
  const sheet = await openSheet();
  await userEvent.type(sheet.getByRole("textbox", { name: "Bairros" }), "Centro");
  await userEvent.type(sheet.getByLabelText("Preço de"), "3000");
  await userEvent.type(sheet.getByLabelText("Preço até"), "2000");
  await save(sheet);
  expect(await sheet.findByText("Escolha comprar ou alugar para usar o preço.")).toBeInTheDocument();
  expect(sheet.getByText("Escolha a cidade dos bairros.")).toBeInTheDocument();
  expect(sheet.getByText("O preço final deve ser igual ou maior que o inicial.")).toBeInTheDocument();
  await userEvent.click(sheet.getByRole("radio", { name: "Alugar" }));
  expect(sheet.getByText("Só o aluguel, sem condomínio e IPTU.")).toBeInTheDocument();
  expect(sent).toEqual([]);
});

it("shows on its field what the API refuses", async () => {
  refused = refuse(422, "Informe um valor maior que zero.", "price_to_cents");
  open();
  const sheet = await openSheet();
  await userEvent.click(sheet.getByRole("radio", { name: "Comprar" }));
  await userEvent.type(sheet.getByLabelText("Preço até"), "10");
  await save(sheet);
  expect(await sheet.findByText("Informe um valor maior que zero.")).toBeInTheDocument();
  expect(sheet.getByLabelText("Preço até")).toHaveFocus();
});

it("keeps what was typed when somebody changed it first, over what they wrote", async () => {
  stored = { version: 4, search: { ...nothing, bedrooms_from: 2, categories: ["house"] } };
  open();
  const sheet = await openSheet("Editar o que procura");
  await userEvent.selectOptions(sheet.getByLabelText("Quartos"), "4 ou mais");
  refused = refuse(409, "Mudou", null, "conflict");
  stored = { version: 5, search: { ...nothing, bedrooms_from: 1, categories: ["farm"] } };
  await save(sheet);
  await userEvent.click(await sheet.findByRole("button", { name: "Recarregar" }));
  await waitFor(() => expect(sheet.getByRole("checkbox", { name: "Fazenda" })).toBeChecked());
  expect(sheet.getByRole("checkbox", { name: "Casa" })).not.toBeChecked();
  expect(sheet.getByLabelText("Quartos")).toHaveValue("4");
  refused = undefined;
  await save(sheet);
  await waitFor(() => expect(sent).toHaveLength(2));
  expect(sent[1]).toMatchObject({ version: 5, search: { bedrooms_from: 4, categories: ["farm"] } });
});

it("empties it, and asks for no property then", async () => {
  stored = { version: 1, search: { ...nothing, bedrooms_from: 2 } };
  found = [house];
  open();
  const matching = await block("Imóveis que combinam");
  expect(await matching.findByRole("link", { name: "Casa Inventada" })).toBeInTheDocument();
  const sheet = await openSheet("Editar o que procura");
  await userEvent.selectOptions(sheet.getByLabelText("Quartos"), "Tanto faz");
  await save(sheet);
  expect(await matching.findByText(fillFirst)).toBeInTheDocument();
  expect(matching.queryByRole("link")).not.toBeInTheDocument();
  expect((await block("O que procura")).getByText("Nada informado.")).toBeInTheDocument();
});

it("says when nothing fits, and brings 10 at a time", async () => {
  stored = { version: 1, search: { ...nothing, purpose: "sale", categories: ["house"] } };
  const { unmount } = open();
  expect(
    await (await block("Imóveis que combinam")).findByText("Nenhum imóvel disponível combina com o que ele procura."),
  ).toBeInTheDocument();
  unmount();
  found = Array.from({ length: 11 }, (_, index) => ({ ...house, id: `casa-${index}`, title: `Casa ${index}` }));
  open();
  const matching = await block("Imóveis que combinam");
  await waitFor(() => expect(matching.getAllByRole("link")).toHaveLength(10));
  await userEvent.click(matching.getByRole("button", { name: "Carregar mais" }));
  await waitFor(() => expect(matching.getAllByRole("link")).toHaveLength(11));
});
