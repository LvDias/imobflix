import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { broker, list, renderSignedIn } from "../../shared/test-support";
import { developmentKey, type Development, type FloorPlan } from "../api/use-developments";
import { inventado, twoBedrooms } from "../test-support";
import { DevelopmentPage } from "./development-page";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), back: vi.fn(), push: vi.fn() }) }));

const store: FloorPlan = { ...twoBedrooms, id: "0193e0a0-0000-7000-8000-0000000000a2", name: "Loja", price: null };
const january: NonNullable<Development["price_list"]> = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  starts_on: "2027-01-01",
  ends_on: "2027-01-31",
  state: "in_force",
  can_remove: false,
  saved_at: "2026-12-20T15:00:00Z",
  saved_by: null,
};
const at = `*/api/developments/${inventado.id}`;
let writes: string[];

beforeEach(() => {
  writes = [];
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-01-15T15:00:00Z") });
});
afterEach(() => {
  vi.useRealTimers();
});

function open(development: Partial<Development> = {}, permissions = ["property:read"]) {
  const data: Development = { ...inventado, floor_plans: [twoBedrooms, store], price_list: january, price_lists_count: 1, ...development };
  server.use(
    http.get("*/api/developments/places", () => HttpResponse.json({ data: [] })),
    http.get("*/api/developers", () => list([])),
    http.get(at, () => HttpResponse.json({ data })),
    http.get(`${at}/photos`, () => HttpResponse.json({ data: [], meta: { version: 1 } })),
    http.get(`${at}/history`, () => list([])),
  );
  server.use(
    http.all("*", ({ request }) => {
      if (request.method !== "GET") writes.push(`${request.method} ${request.url}`);
    }),
  );
  const { client } = renderSignedIn(<DevelopmentPage id={inventado.id} />, permissions, true, true);
  // As when the page reads the development again.
  return (floor_plans: FloorPlan[]) =>
    act(async () => {
      client.setQueryData(developmentKey(inventado.id), { ...data, floor_plans });
    });
}
const name = `Simular parcelas ${twoBedrooms.name}`;
async function openSheet() {
  await userEvent.click(await screen.findByRole("button", { name }));
  return within(await screen.findByRole("dialog", { name: `Simular parcelas: ${twoBedrooms.name}` }));
}

it("lets who only reads simulate from the price list, with nothing sent and nothing kept", async () => {
  open();
  const sheet = await openSheet();
  expect(screen.queryByRole("button", { name: /Loja$/, hidden: true })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Nova tabela", hidden: true })).not.toBeInTheDocument();
  expect(sheet.getByText("Preço na tabela: R$ 596.000,00")).toBeInTheDocument();
  expect(sheet.getByText("Tabela de 01/01/2027 a 31/01/2027")).toBeInTheDocument();
  expect(sheet.queryByRole("note")).not.toBeInTheDocument();
  expect(sheet.getByText(/^É só uma simulação, sem juros nem correção\. O que vale é a tabela da construtora/)).toBeInTheDocument();
  expect(sheet.getByLabelText("Entrada (opcional)")).toHaveValue("60.000,00");
  expect(sheet.getByLabelText("Parcela por mês (opcional)")).toHaveValue("2.500,00");

  const count = sheet.getByLabelText("Quantas parcelas");
  await userEvent.click(sheet.getByRole("button", { name: "Simular" }));
  expect(await sheet.findByText("Informe de 1 a 600 parcelas.")).toBeInTheDocument();
  await waitFor(() => expect(count).toHaveFocus());
  await userEvent.type(count, "36{Enter}");
  const result = sheet.getAllByRole("status").at(-1)!;
  await waitFor(() => expect(result).toHaveTextContent("36 de R$ 2.500,00"));
  expect(result).toHaveTextContent("Total das parcelasR$ 90.000,00");
  expect(result).toHaveTextContent("Saldo a pagarR$ 446.000,00");
  expect(within(result).getByText("Sem juros nem correção.")).toBeInTheDocument();

  await userEvent.clear(sheet.getByLabelText("Parcela por mês (opcional)"));
  expect(result).toBeEmptyDOMElement();
  await userEvent.click(sheet.getByRole("button", { name: "Simular" }));
  await waitFor(() => expect(result).toHaveTextContent("35 de R$ 14.888,88 e a última de R$ 14.889,20"));
  expect(result).toHaveTextContent("Saldo a pagarR$ 0,00");

  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.getByRole("button", { name })).toHaveFocus());
  const again = await openSheet();
  expect(again.getByLabelText("Quantas parcelas")).toHaveValue("");
  expect(again.getByLabelText("Parcela por mês (opcional)")).toHaveValue("2.500,00");
  expect(writes).toEqual([]);
  expect(window.location.search).toBe("");
});

it.each<[string, Partial<Development>, string]>([
  ["expired", { price_list: { ...january, state: "expired", ends_on: "2027-01-10" } }, "Tabela vencida em 10/01/2027. Confirme com a construtora."],
  ["ended with the page open", { price_list: { ...january, ends_on: "2027-01-14" } }, "Tabela vencida em 14/01/2027. Confirme com a construtora."],
  [
    "followed by the next one",
    { next_price_list: { ...january, id: "0193e0a0-0000-7000-8000-0000000000b2", starts_on: "2027-01-15", state: "waiting" } },
    "Uma tabela nova começou em 15/01/2027. Atualize a página para usar os preços dela.",
  ],
])("says that the list is not in force: %s", async (_, development, text) => {
  open(development);
  const sheet = await openSheet();
  expect(sheet.getByRole("note")).toHaveTextContent(text);
});

it.each<[string, FloorPlan[]]>([
  ["lost its price", [{ ...twoBedrooms, price: null }, store]],
  ["was removed", [store]],
])("does not simulate the old price of a floor plan that %s", async (_, plans) => {
  const readAgain = open();
  const sheet = await openSheet();
  await userEvent.type(sheet.getByLabelText("Quantas parcelas"), "36{Enter}");
  expect(await sheet.findByText("36 de R$ 2.500,00")).toBeInTheDocument();
  await readAgain(plans);
  expect(await sheet.findByText("Esta planta não tem mais preço na tabela.")).toBeInTheDocument();
  expect(sheet.queryByText(/R\$/)).not.toBeInTheDocument();
  expect(sheet.queryByRole("button", { name: "Simular" })).not.toBeInTheDocument();
});

it.each([["down_payment_cents"], ["installment_cents"], ["price_cents"]] as const)(
  "starts over when the %s of the list changed",
  async (changed) => {
    const readAgain = open();
    const sheet = await openSheet();
    await userEvent.type(sheet.getByLabelText("Quantas parcelas"), "36{Enter}");
    expect(await sheet.findByText("36 de R$ 2.500,00")).toBeInTheDocument();
    await readAgain([{ ...twoBedrooms, price: { ...twoBedrooms.price!, [changed]: 7_000_000 } }, store]);
    await waitFor(() => expect(sheet.getByLabelText("Quantas parcelas")).toHaveValue(""));
    expect(sheet.queryByText("36 de R$ 2.500,00")).not.toBeInTheDocument();
  },
);

it("is under Mais ações for who edits", async () => {
  open({}, broker);
  const more = await screen.findByRole("button", { name: `Mais ações ${twoBedrooms.name}` });
  expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
  await userEvent.click(more);
  await openSheet();
});
