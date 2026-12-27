import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { server } from "@/test/server";
import { broker, list, refuse, renderSignedIn } from "../../shared/test-support";
import type { Development, FloorPlan, PriceListDetail } from "../api/use-developments";
import { inventado, twoBedrooms } from "../test-support";
import { DevelopmentPage } from "./development-page";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), back: vi.fn(), push: vi.fn() }) }));

const three: FloorPlan = { ...twoBedrooms, id: "0193e0a0-0000-7000-8000-0000000000a3", name: "3 quartos", bedrooms: 3 };
const four: FloorPlan = { ...twoBedrooms, id: "0193e0a0-0000-7000-8000-0000000000a4", name: "4 quartos", bedrooms: 4, price: null };
const priceOf = (plan: FloorPlan, price_cents: number) => ({
  floor_plan_id: plan.id,
  floor_plan_name: plan.name,
  is_floor_plan_removed: false,
  price_cents,
  down_payment_cents: 6_000_000,
  installment_cents: 250_000,
});
const january: PriceListDetail = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  starts_on: "2027-01-01",
  ends_on: "2027-01-31",
  state: "in_force",
  can_remove: false,
  saved_at: "2026-12-20T15:00:00Z",
  saved_by: { name: "Ana Exemplo" },
  catalog_version: 7,
  prices: [priceOf(twoBedrooms, 59_600_000), priceOf(three, 80_000_000)],
};
const takenBackText = "A tabela mudou e o reajuste foi desfeito. Confira os preços antes de aplicar de novo.";
const at = `*/api/developments/${inventado.id}`;
let saved: Development;
let source: PriceListDetail;
let sent: { catalog_version: number; prices: unknown[] }[];

beforeEach(() => {
  sent = [];
  source = january;
  saved = { ...inventado, catalog_version: 7, floor_plans: [twoBedrooms, three, four], price_list: january, price_lists_count: 1 };
  server.use(
    http.get("*/api/developments/places", () => HttpResponse.json({ data: [] })),
    http.get("*/api/developers", () => list([])),
    http.get(at, () => HttpResponse.json({ data: saved })),
    http.get(`${at}/photos`, () => HttpResponse.json({ data: [], meta: { version: 1 } })),
    http.get(`${at}/history`, () => list([])),
    http.get(`${at}/price-lists/:id`, () => HttpResponse.json({ data: source })),
    http.post(`${at}/price-lists`, async ({ request }) => {
      sent.push((await request.json()) as (typeof sent)[number]);
      return HttpResponse.json({ data: { ...january, starts_on: "2027-02-01", state: "waiting" } }, { status: 201 });
    }),
  );
});
afterEach(() => {
  toast.dismiss();
});

async function openForm(button = "Nova tabela", title = button) {
  renderSignedIn(
    <>
      <DevelopmentPage id={inventado.id} />
      <Toaster />
    </>,
    broker,
    true,
    true,
  );
  await userEvent.click(await screen.findByRole("button", { name: button }));
  const dialog = await screen.findByRole("dialog", { name: title });
  await within(dialog).findByRole("group", { name: /^2 quartos com suíte/ });
  return within(dialog);
}
type Form = Awaited<ReturnType<typeof openForm>>;
const line = (form: Form) => form.getByRole("button", { name: /^Reajustar por percentual/ });
const field = (form: Form, plan: RegExp, label: string) =>
  within(form.getByRole("group", { name: plan })).getByLabelText(label);
const press = (form: Form, name: string) => userEvent.click(form.getByRole("button", { name }));

it("shows before and after, fills the form, and stores nothing before the list is saved", async () => {
  const form = await openForm();
  await userEvent.click(line(form));
  await userEvent.type(form.getByLabelText("Reajuste (%)"), "3");
  expect(form.getAllByRole("checkbox", { name: /quartos/ })).toHaveLength(2);
  expect(
    form.getByRole("checkbox", { name: /^2 quartos com suíte\s+Antes: R\$ 596\.000,00\s+Depois: R\$ 613\.880,00/ }),
  ).toBeChecked();
  await userEvent.click(form.getByRole("checkbox", { name: /^3 quartos/ }));
  expect(form.getByRole("checkbox", { name: /^3 quartos/ })).not.toHaveAccessibleName(/Depois/);
  await press(form, "Aplicar nos preços");

  expect(line(form)).toHaveFocus();
  expect(line(form)).toHaveAttribute("aria-expanded", "false");
  expect(form.getByText("Reajuste de 3% aplicado em 1 planta. Falta salvar a tabela. Confira com a tabela da construtora antes de salvar.")).toBeInTheDocument();
  const price = field(form, /^2 quartos com suíte/, "Preço");
  expect(price).toHaveValue("613.880,00");
  expect(price).toHaveAccessibleDescription("Antes: R$ 596.000,00");
  expect(field(form, /^2 quartos com suíte/, "Entrada (opcional)")).toHaveValue("60.000,00");
  expect(field(form, /^3 quartos/, "Preço")).toHaveValue("800.000,00");
  expect(field(form, /^4 quartos/, "Preço")).toHaveValue("");
  expect(sent).toEqual([]);

  await userEvent.type(form.getByLabelText("Vale a partir de"), "2027-02-01");
  await press(form, "Salvar tabela");
  expect(await screen.findByText("Tabela salva. Ela entra em 01/02/2027.")).toBeInTheDocument();
  expect(sent).toEqual([
    {
      action_id: expect.any(String),
      catalog_version: 7,
      starts_on: "2027-02-01",
      ends_on: null,
      prices: [
        { floor_plan_id: twoBedrooms.id, price_cents: 61_388_000, down_payment_cents: 6_000_000, installment_cents: 250_000 },
        { floor_plan_id: three.id, price_cents: 80_000_000, down_payment_cents: 6_000_000, installment_cents: 250_000 },
        { floor_plan_id: four.id, price_cents: null, down_payment_cents: null, installment_cents: null },
      ],
    },
  ]);
});

it("lowers the down payment and the installment too when asked, and undoes all but what was typed after", async () => {
  const form = await openForm();
  await userEvent.click(line(form));
  await userEvent.type(form.getByLabelText("Reajuste (%)"), "-10");
  await userEvent.click(form.getByRole("checkbox", { name: "Reajustar também a entrada e a parcela" }));
  expect(form.getByRole("checkbox", { name: /^2 quartos com suíte/ })).toHaveAccessibleName(
    /Entrada antes: R\$ 60\.000,00\s+Entrada depois: R\$ 54\.000,00\s+Parcela antes: R\$ 2\.500,00\s+Parcela depois: R\$ 2\.250,00/,
  );
  await press(form, "Aplicar nos preços");
  expect(form.getByText("Reajuste de -10% aplicado em 2 plantas. Falta salvar a tabela. Confira com a tabela da construtora antes de salvar.")).toBeInTheDocument();
  expect(field(form, /^3 quartos/, "Parcela por mês (opcional)")).toHaveValue("2.250,00");
  const typed = field(form, /^3 quartos/, "Preço");
  await userEvent.clear(typed);
  await userEvent.type(typed, "700000");

  await press(form, "Desfazer reajuste");
  expect(line(form)).toHaveFocus();
  expect(form.getByText("Último reajuste desfeito.")).toBeInTheDocument();
  expect(form.queryByRole("button", { name: "Desfazer reajuste" })).not.toBeInTheDocument();
  expect(typed).toHaveValue("700.000,00");
  expect(field(form, /^3 quartos/, "Parcela por mês (opcional)")).toHaveValue("2.500,00");
  expect(field(form, /^2 quartos com suíte/, "Preço")).toHaveValue("596.000,00");
});

it("says what is missing, and does not adjust the same prices with a second press", async () => {
  const form = await openForm();
  await userEvent.click(line(form));
  await press(form, "Aplicar nos preços");
  const percentage = form.getByLabelText("Reajuste (%)");
  expect(percentage).toHaveFocus();
  expect(form.getByText("Use até 4 casas decimais, como 4,82.")).toBeInTheDocument();
  await userEvent.type(percentage, "3");
  await press(form, "Aplicar nos preços");
  await userEvent.click(line(form));
  await press(form, "Aplicar nos preços");
  expect(form.getByText("Escolha pelo menos uma planta.")).toBeInTheDocument();
  expect(form.getByRole("button", { name: "Marcar todas" })).toHaveFocus();
  expect(field(form, /^2 quartos com suíte/, "Preço")).toHaveValue("613.880,00");
  await press(form, "Marcar todas");
  expect(form.getByRole("checkbox", { name: /^2 quartos com suíte\s+Antes: R\$ 613\.880,00/ })).toBeChecked();
});

it("takes the adjustment back after a conflict, over what somebody else saved, and keeps what was typed", async () => {
  server.use(http.post(`${at}/price-lists`, () => refuse(409, "Conflito", null, "conflict"), { once: true }));
  const five: FloorPlan = { ...three, id: "0193e0a0-0000-7000-8000-0000000000a5", name: "5 quartos", bedrooms: 5 };
  saved = { ...saved, floor_plans: [twoBedrooms, three, four, five] };
  source = { ...january, prices: [...january.prices, priceOf(five, 90_000_000)] };
  const form = await openForm();
  await userEvent.type(form.getByLabelText("Vale a partir de"), "2027-02-01");
  await userEvent.click(line(form));
  await userEvent.type(form.getByLabelText("Reajuste (%)"), "3");
  await userEvent.click(form.getByRole("checkbox", { name: "Reajustar também a entrada e a parcela" }));
  await userEvent.click(form.getByRole("checkbox", { name: /^5 quartos/ }));
  await press(form, "Aplicar nos preços");
  const typed = field(form, /^3 quartos/, "Preço");
  await userEvent.clear(typed);
  await userEvent.type(typed, "700000");
  await press(form, "Salvar tabela");
  const reload = await form.findByRole("button", { name: "Recarregar" });
  const six: FloorPlan = { ...three, id: "0193e0a0-0000-7000-8000-0000000000a6", name: "6 quartos", bedrooms: 6 };
  saved = { ...saved, catalog_version: 8, floor_plans: [...saved.floor_plans, six] };
  source = {
    ...source,
    catalog_version: 8,
    prices: [
      { ...priceOf(twoBedrooms, 61_388_000), down_payment_cents: 7_000_000, installment_cents: 300_000 },
      priceOf(three, 82_400_000),
      priceOf(five, 90_000_000),
      priceOf(six, 95_000_000),
    ],
  };
  await userEvent.click(reload);
  expect(await form.findByText(takenBackText)).toBeInTheDocument();
  expect(form.queryByRole("button", { name: "Desfazer reajuste" })).not.toBeInTheDocument();
  const of = (label: string) => field(form, /^2 quartos com suíte/, label);
  expect(of("Preço")).toHaveValue("613.880,00");
  expect(of("Preço")).not.toHaveAccessibleDescription();
  expect(of("Entrada (opcional)")).toHaveValue("70.000,00");
  expect(of("Parcela por mês (opcional)")).toHaveValue("3.000,00");
  expect(field(form, /^3 quartos/, "Preço")).toHaveValue("700.000,00");
  expect(field(form, /^3 quartos/, "Entrada (opcional)")).toHaveValue("60.000,00");

  await userEvent.click(line(form));
  expect(form.getByRole("checkbox", { name: /^2 quartos com suíte/ })).toBeChecked();
  expect(form.getByRole("checkbox", { name: /^3 quartos/ })).not.toBeChecked();
  expect(form.getByRole("checkbox", { name: /^5 quartos/ })).not.toBeChecked();
  expect(form.getByRole("checkbox", { name: /^6 quartos/ })).not.toBeChecked();
  await press(form, "Aplicar nos preços");
  expect(of("Preço")).toHaveValue("632.296,40");
  expect(field(form, /^6 quartos/, "Preço")).toHaveValue("950.000,00");
  await press(form, "Salvar tabela");
  await waitFor(() => expect(sent).toHaveLength(1));
  expect(sent[0].catalog_version).toBe(8);
});

it.each([
  ["nothing, when every adjusted value was typed over", false],
  ["that the adjustment was undone, when only a down payment went back", true],
])("says after a conflict %s", async (_, withTerms) => {
  server.use(http.post(`${at}/price-lists`, () => refuse(409, "Conflito", null, "conflict"), { once: true }));
  const form = await openForm();
  await userEvent.type(form.getByLabelText("Vale a partir de"), "2027-02-01");
  await userEvent.click(line(form));
  await userEvent.type(form.getByLabelText("Reajuste (%)"), "3");
  if (withTerms) await userEvent.click(form.getByRole("checkbox", { name: "Reajustar também a entrada e a parcela" }));
  await userEvent.click(form.getByRole("checkbox", { name: /^3 quartos/ }));
  await press(form, "Aplicar nos preços");
  const price = field(form, /^2 quartos com suíte/, "Preço");
  await userEvent.clear(price);
  await userEvent.type(price, "700000");
  await press(form, "Salvar tabela");
  const reload = await form.findByRole("button", { name: "Recarregar" });
  saved = { ...saved, catalog_version: 8 };
  source = { ...january, catalog_version: 8 };
  await userEvent.click(reload);
  await waitFor(() => expect(form.queryByRole("button", { name: "Desfazer reajuste" })).not.toBeInTheDocument());
  expect(form.queryAllByText(takenBackText)).toHaveLength(withTerms ? 1 : 0);
  expect(form.queryByText(/^Reajuste de 3%/)).not.toBeInTheDocument();
  expect(field(form, /^2 quartos com suíte/, "Preço")).toHaveValue("700.000,00");
  expect(field(form, /^2 quartos com suíte/, "Entrada (opcional)")).toHaveValue("60.000,00");
});

it("says in how many floor plans the percentage is over the one before", async () => {
  const form = await openForm();
  await userEvent.click(line(form));
  await userEvent.type(form.getByLabelText("Reajuste (%)"), "3");
  await userEvent.click(form.getByRole("checkbox", { name: /^3 quartos/ }));
  await press(form, "Aplicar nos preços");
  await userEvent.click(line(form));
  await press(form, "Marcar todas");
  await press(form, "Aplicar nos preços");
  expect(form.getByText(/^Reajuste de 3% aplicado em 2 plantas, em 1 sobre o anterior\./)).toBeInTheDocument();
  expect(field(form, /^3 quartos/, "Preço")).toHaveValue("824.000,00");
});

it("undoes only the last of two percentages, and takes both back after a conflict", async () => {
  server.use(http.post(`${at}/price-lists`, () => refuse(409, "Conflito", null, "conflict"), { once: true }));
  const form = await openForm();
  await userEvent.type(form.getByLabelText("Vale a partir de"), "2027-02-01");
  const price = field(form, /^2 quartos com suíte/, "Preço");
  const apply = async (percentage: string) => {
    await userEvent.click(line(form));
    await userEvent.clear(form.getByLabelText("Reajuste (%)"));
    await userEvent.type(form.getByLabelText("Reajuste (%)"), percentage);
    const all = form.queryByRole("button", { name: "Marcar todas" });
    if (all) await userEvent.click(all);
    await press(form, "Aplicar nos preços");
  };
  await apply("3");
  await apply("10");
  expect(price).toHaveValue("675.268,00");
  expect(form.getByText(/^Reajuste de 10% aplicado sobre o anterior em 2 plantas\./)).toBeInTheDocument();
  await press(form, "Desfazer reajuste");
  expect(price).toHaveValue("613.880,00");
  await apply("10");
  await press(form, "Salvar tabela");
  const reload = await form.findByRole("button", { name: "Recarregar" });
  saved = { ...saved, catalog_version: 8 };
  source = { ...january, catalog_version: 8, prices: [priceOf(twoBedrooms, 60_000_000), priceOf(three, 80_000_000)] };
  await userEvent.click(reload);
  expect(await form.findByText(takenBackText)).toBeInTheDocument();
  expect(field(form, /^2 quartos com suíte/, "Preço")).toHaveValue("600.000,00");
  expect(field(form, /^3 quartos/, "Preço")).toHaveValue("800.000,00");
});

it("refuses an adjusted price above the limit before sending it", async () => {
  source = { ...january, prices: [priceOf(twoBedrooms, 99_999_999_999), priceOf(three, 80_000_000)] };
  const form = await openForm();
  await userEvent.type(form.getByLabelText("Vale a partir de"), "2027-02-01");
  await userEvent.click(line(form));
  await userEvent.type(form.getByLabelText("Reajuste (%)"), "3");
  await press(form, "Aplicar nos preços");
  await press(form, "Salvar tabela");
  expect(await form.findByText("Informe um valor maior que zero, até R$ 999.999.999,99.")).toBeInTheDocument();
  await waitFor(() => expect(field(form, /^2 quartos com suíte/, "Preço")).toHaveFocus());
  expect(sent).toEqual([]);
});

it("keeps the adjusted prices in the form after a lost answer", async () => {
  server.use(http.post(`${at}/price-lists`, () => HttpResponse.error()));
  const form = await openForm();
  await userEvent.type(form.getByLabelText("Vale a partir de"), "2027-02-01");
  await userEvent.click(line(form));
  await userEvent.type(form.getByLabelText("Reajuste (%)"), "3");
  await press(form, "Aplicar nos preços");
  await press(form, "Salvar tabela");
  expect(await form.findByRole("alert")).toBeInTheDocument();
  expect(field(form, /^2 quartos com suíte/, "Preço")).toHaveValue("613.880,00");
});

it("is not offered to correct a list", async () => {
  const form = await openForm("Corrigir tabela");
  expect(form.queryByRole("button", { name: /^Reajustar/ })).not.toBeInTheDocument();
});

it("is not offered in the first list", async () => {
  saved = { ...saved, price_list: null, price_lists_count: 0 };
  const form = await openForm();
  expect(form.queryByRole("button", { name: /^Reajustar/ })).not.toBeInTheDocument();
});

it("adjusts the most floor plans there may be at once", async () => {
  const plans = Array.from({ length: 100 }, (_, index): FloorPlan => ({
    ...twoBedrooms,
    id: `0193e0a0-0000-7000-8000-000000001${String(index).padStart(3, "0")}`,
    name: `Planta ${index + 1}`,
  }));
  saved = { ...saved, floor_plans: plans };
  source = { ...january, prices: plans.map((plan, index) => priceOf(plan, 50_000_000 + index)) };
  renderSignedIn(<DevelopmentPage id={inventado.id} />, broker, true, true);
  await userEvent.click(await screen.findByRole("button", { name: "Nova tabela" }));
  const form = within(await screen.findByRole("dialog", { name: "Nova tabela" }));
  await userEvent.click(await form.findByRole("button", { name: /^Reajustar por percentual/ }));
  await userEvent.type(form.getByLabelText("Reajuste (%)"), "3");
  await press(form, "Aplicar nos preços");
  expect(form.getByText("Reajuste de 3% aplicado em 100 plantas. Falta salvar a tabela. Confira com a tabela da construtora antes de salvar.")).toBeInTheDocument();
  const values = form.getAllByLabelText("Preço").map((input) => (input as HTMLInputElement).value);
  expect(values).toHaveLength(100);
  expect([values[0], values[17], values[99]]).toEqual(["515.000,00", "515.000,18", "515.001,02"]);
}, 60_000);
