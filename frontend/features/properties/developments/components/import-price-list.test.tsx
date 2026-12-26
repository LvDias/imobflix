import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { Activity } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { freezePage } from "@/components/shared/freeze-page";
import { Toaster } from "@/components/ui/sonner";
import { server } from "@/test/server";
import { xlsxOf, type SheetExample } from "@/test/spreadsheet";
import { broker, list, refuse, renderSignedIn } from "../../shared/test-support";
import type { Development, FloorPlan, PriceListDetail } from "../api/use-developments";
import { inventado, twoBedrooms } from "../test-support";
import { DevelopmentPage } from "./development-page";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), back: vi.fn(), push: vi.fn() }) }));

const three: FloorPlan = { ...twoBedrooms, id: "0193e0a0-0000-7000-8000-0000000000a3", name: "3 quartos", bedrooms: 3, price: null };
const january: PriceListDetail = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  starts_on: "2027-01-01",
  ends_on: null,
  state: "in_force",
  can_remove: false,
  saved_at: "2026-12-20T15:00:00Z",
  saved_by: { name: "Ana Exemplo" },
  catalog_version: 7,
  prices: [
    {
      floor_plan_id: twoBedrooms.id,
      floor_plan_name: twoBedrooms.name,
      is_floor_plan_removed: false,
      price_cents: 59_600_000,
      down_payment_cents: 6_000_000,
      installment_cents: null,
    },
  ],
};
const at = `*/api/developments/${inventado.id}`;
const buyer = "Maria Compradora";
const units: SheetExample = {
  rows: [
    ["Residencial Inventado"],
    ["Unidade", "Tipo", "Valor", "Entrada", "Comprador"],
    ["101", "2 Quartos com Suite", 610000, 61000, buyer],
    ["102", "Cobertura", 900000, null, null],
    ["103", "3 dorms", 850000, null, null],
    ["104", "3 dorms", 800000, null, buyer],
    ["105", "Loja", null, null, null],
  ],
};
let saved: Development;
let current: PriceListDetail;
let sent: string[];

const signedIn = (page: React.ReactNode, permissions = broker) => renderSignedIn(page, permissions, true, true);
const page = (
  <>
    <DevelopmentPage id={inventado.id} />
    <Toaster />
  </>
);
const openSheet = async () => {
  await userEvent.click(await screen.findByRole("button", { name: "Importar planilha" }));
  return screen.findByRole("dialog", { name: "Importar planilha" });
};
const choose = async (dialog: HTMLElement, content: BlobPart, name = "tabela.xlsx") =>
  userEvent.upload(within(dialog).getByLabelText("Planilha"), new File([content], name));
// The main button of a step waits for a moment, against a double press.
async function press(dialog: HTMLElement, name: string) {
  await waitFor(() => expect(within(dialog).getByRole("button", { name })).toBeEnabled());
  await userEvent.click(within(dialog).getByRole("button", { name }));
}
const next = (dialog: HTMLElement) => press(dialog, "Continuar");
const select = (dialog: HTMLElement, label: string, option: string | RegExp) => {
  const field = within(dialog).getByLabelText(label);
  return userEvent.selectOptions(field, within(field).getByRole("option", { name: option }));
};
const group = (dialog: HTMLElement, name: RegExp) => within(dialog).findByRole("group", { name });

async function connect(dialog: HTMLElement) {
  await waitFor(() => expect(within(dialog).getByRole("heading", { name: "O que há em cada coluna?" })).toHaveFocus());
  await select(dialog, "Linha dos títulos", /^Linha 2/);
  await select(dialog, "Planta", "Coluna B: Tipo");
  await select(dialog, "Preço", "Coluna C: Valor");
  await select(dialog, "Entrada (opcional)", "Coluna D: Entrada");
  await next(dialog);
  await within(dialog).findByRole("heading", { name: "Qual é a planta de cada linha?" });
}

beforeEach(() => {
  sent = [];
  current = january;
  saved = { ...inventado, catalog_version: 7, floor_plans: [twoBedrooms, three], price_list: january, price_lists_count: 1 };
  server.use(
    http.get("*/api/developments/places", () => HttpResponse.json({ data: [] })),
    http.get("*/api/developers", () => list([])),
    http.get(at, () => HttpResponse.json({ data: saved })),
    http.get(`${at}/photos`, () => HttpResponse.json({ data: [], meta: { version: 1 } })),
    http.get(`${at}/history`, () => list([])),
    http.get(`${at}/price-lists`, () => list([current])),
    http.get(`${at}/price-lists/:id`, () => HttpResponse.json({ data: current })),
    http.post(`${at}/price-lists`, async ({ request }) => {
      sent.push(await request.text());
      return HttpResponse.json({ data: { ...january, starts_on: "2027-02-01", state: "waiting" } }, { status: 201 });
    }),
  );
});

afterEach(() => {
  vi.restoreAllMocks();
});

it("goes from the file to a new price list, and nothing else of the file leaves the browser", async () => {
  const said = (["log", "warn", "error"] as const).map((name) => vi.spyOn(console, name));
  const { baseElement } = signedIn(page);
  const dialog = await openSheet();
  await choose(dialog, xlsxOf(units));
  expect(await within(dialog).findByRole("cell", { name: "103" })).toBeInTheDocument();
  await connect(dialog);
  expect(within(dialog).queryByText(buyer)).not.toBeInTheDocument();
  expect(within(dialog).getByText("Sem nenhum valor, de fora: linha 7.")).toBeInTheDocument();
  const suggested = within(dialog).getByLabelText("2 Quartos com Suite");
  expect(suggested).toHaveValue(twoBedrooms.id);
  expect(suggested).toHaveAccessibleDescription("Linha 3: R$ 610.000,00. Sugestão pelo nome igual. Confira.");
  expect(within(dialog).getByLabelText("3 dorms")).toHaveAccessibleDescription(
    "Linhas 5 e 6: R$ 800.000,00 a R$ 850.000,00.",
  );

  await next(dialog);
  await waitFor(() => expect(within(dialog).getByLabelText("Cobertura")).toHaveFocus());
  expect(within(dialog).getAllByText("Escolha a planta ou “Não usar”.")).toHaveLength(2);
  await select(dialog, "Cobertura", "Não usar");
  await select(dialog, "3 dorms", "3 quartos");
  await next(dialog);

  await within(dialog).findByRole("heading", { name: "Qual preço vale para a planta?" });
  await next(dialog);
  expect(await within(dialog).findByText("Escolha o preço.")).toBeInTheDocument();
  const lowest = within(dialog).getByRole("radio", { name: /^O menor: R\$ 800\.000,00/ });
  expect(lowest).toHaveAccessibleDescription("Linha 6");
  await userEvent.click(lowest);
  await next(dialog);

  await waitFor(() => expect(within(dialog).getByRole("heading", { name: "Confira antes de salvar" })).toHaveFocus());
  const two = await group(dialog, /^2 quartos com suíte/);
  await waitFor(() => expect(within(two).getByLabelText("Preço")).toHaveValue("610.000,00"));
  expect(two).toHaveAccessibleDescription("Preço da planilha, linha 3.");
  expect(within(two).getByLabelText("Preço")).toHaveAccessibleDescription("Antes: R$ 596.000,00");
  expect(within(two).getByLabelText("Entrada (opcional)")).toHaveValue("61.000,00");
  expect(within(await group(dialog, /^3 quartos/)).getByLabelText("Preço")).toHaveValue("800.000,00");
  expect(await within(dialog).findByText("Mudaram 2 preços.")).toBeInTheDocument();
  expect(sent).toEqual([]);

  const first = within(dialog).getByLabelText("Vale a partir de");
  expect(first).toHaveValue("");
  await userEvent.type(first, "2027-02-01");
  await press(dialog, "Salvar tabela");
  expect(await screen.findByText("Tabela salva. Ela entra em 01/02/2027.")).toBeInTheDocument();
  expect(JSON.parse(sent[0])).toEqual({
    action_id: expect.any(String),
    catalog_version: 7,
    starts_on: "2027-02-01",
    ends_on: null,
    prices: [
      { floor_plan_id: twoBedrooms.id, price_cents: 61_000_000, down_payment_cents: 6_100_000, installment_cents: null },
      { floor_plan_id: three.id, price_cents: 80_000_000, down_payment_cents: null, installment_cents: null },
    ],
  });
  expect(sent).toHaveLength(1);
  expect(baseElement).not.toHaveTextContent(buyer);
  expect(JSON.stringify(said.flatMap(({ mock }) => mock.calls))).not.toContain(buyer);
});

it("leaves empty what the spreadsheet did not bring, instead of the price of the last list", async () => {
  signedIn(page);
  const dialog = await openSheet();
  await choose(dialog, "3 quartos;0.500\n3 quartos;850000,00", "tabela.csv");
  await within(dialog).findByLabelText("Linha dos títulos");
  await select(dialog, "Linha dos títulos", "Sem títulos");
  await select(dialog, "Planta", "Coluna A");
  await select(dialog, "Preço", "Coluna B");
  await next(dialog);
  await within(dialog).findByLabelText("3 quartos");
  await next(dialog);
  const two = await group(dialog, /^2 quartos com suíte/);
  await waitFor(() => expect(within(two).getByLabelText("Preço")).toHaveValue(""));
  expect(within(two).getByText("Esta planta fica sem preço nesta tabela.")).toBeInTheDocument();
  const other = await group(dialog, /^3 quartos/);
  expect(within(other).getByLabelText("Preço")).toHaveValue("850.000,00");
  expect(within(other).getByText("Linha 1: o valor pode ser lido de duas formas.")).toBeInTheDocument();
});

describe("prices as 596.000", () => {
  async function toAmounts() {
    signedIn(page);
    const dialog = await openSheet();
    await choose(dialog, "Planta;Preço;Entrada\n2 quartos com suíte;596.000;60.000\n3 quartos;800.000;", "tabela.csv");
    await within(dialog).findByLabelText("Linha dos títulos");
    await select(dialog, "Linha dos títulos", /^Linha 1/);
    await select(dialog, "Planta", /^Coluna A/);
    await select(dialog, "Preço", /^Coluna B/);
    await select(dialog, "Entrada (opcional)", /^Coluna C/);
    await next(dialog);
    const title = await within(dialog).findByRole("heading", { name: "Como estão os preços nesta planilha?" });
    await waitFor(() => expect(title).toHaveFocus());
    return dialog;
  }
  const answer = (dialog: HTMLElement, name: string) =>
    userEvent.click(within(dialog).getByRole("radio", { name }));
  const thousands = "596.000 é R$ 596.000,00";
  const decimals = "596.000 é R$ 596,00";
  const field = async (dialog: HTMLElement, plan: RegExp, label: string) =>
    within(await group(dialog, plan)).getByLabelText(label);

  it("are asked once, with nothing chosen, and the answer is kept on the way back", async () => {
    const dialog = await toAmounts();
    for (const radio of within(dialog).getAllByRole("radio")) expect(radio).not.toBeChecked();
    await next(dialog);
    expect(await within(dialog).findByText("Escolha como ler os preços.")).toBeInTheDocument();
    await answer(dialog, decimals);
    await next(dialog);
    expect(await within(dialog).findByLabelText("3 quartos")).toHaveAccessibleDescription(
      "Linha 3: R$ 800,00. Sugestão pelo nome igual. Confira.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    expect(await within(dialog).findByRole("radio", { name: decimals })).toBeChecked();
  });

  it("change with the answer also after the lowest was chosen, and go back to the floor plans with it", async () => {
    signedIn(page);
    const dialog = await openSheet();
    await choose(dialog, "Planta;Preço\n3 quartos;596.000\n3 quartos;800.000", "tabela.csv");
    await within(dialog).findByLabelText("Linha dos títulos");
    await select(dialog, "Linha dos títulos", /^Linha 1/);
    await select(dialog, "Planta", /^Coluna A/);
    await select(dialog, "Preço", /^Coluna B/);
    await next(dialog);
    await answer(dialog, thousands);
    await next(dialog);
    await within(dialog).findByLabelText("3 quartos");
    await next(dialog);
    await userEvent.click(await within(dialog).findByRole("radio", { name: /^O menor: R\$ 596\.000,00/ }));
    await next(dialog);
    const price = await field(dialog, /^3 quartos/, "Preço");
    await waitFor(() => expect(price).toHaveValue("596.000,00"));
    await answer(dialog, decimals);
    await waitFor(() => expect(price).toHaveValue("596,00"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    expect(await within(dialog).findByLabelText("3 quartos")).toHaveAccessibleDescription(/R\$ 596,00 a R\$ 800,00/);
  });

  it("change with the answer, but not the ones that the person already changed", async () => {
    const dialog = await toAmounts();
    await answer(dialog, thousands);
    await next(dialog);
    await within(dialog).findByLabelText("3 quartos");
    await next(dialog);
    const price = await field(dialog, /^2 quartos/, "Preço");
    await waitFor(() => expect(price).toHaveValue("596.000,00"));
    const other = await field(dialog, /^3 quartos/, "Preço");
    await userEvent.clear(other);
    await userEvent.type(other, "810000");
    await userEvent.tab();
    const typed = (other as HTMLInputElement).value;

    await answer(dialog, decimals);
    await waitFor(() => expect(price).toHaveValue("596,00"));
    expect(await field(dialog, /^2 quartos/, "Entrada (opcional)")).toHaveValue("60,00");
    expect(other).toHaveValue(typed);
    await answer(dialog, thousands);
    await waitFor(() => expect(price).toHaveValue("596.000,00"));
    expect(other).toHaveValue(typed);
  });
});

it("asks for the sheet when there is more than one, and says that something is hidden", async () => {
  signedIn(page);
  const dialog = await openSheet();
  await choose(dialog, xlsxOf({ name: "Capa", rows: [["Oi"]] }, { ...units, name: "Preços", state: "hidden" }));
  await within(dialog).findByRole("heading", { name: "Qual aba tem os preços?" });
  await next(dialog);
  expect(await within(dialog).findByText("Escolha a aba.")).toBeInTheDocument();
  await select(dialog, "Aba", "Preços (oculta no Excel)");
  await next(dialog);
  expect(await within(dialog).findByText(/^A planilha tem partes ocultas/)).toBeInTheDocument();
  expect(within(dialog).getByRole("cell", { name: "101" })).toBeInTheDocument();
});

describe("the columns", () => {
  it("are not the same twice, and the price one has to have values", async () => {
    signedIn(page);
    const dialog = await openSheet();
    await choose(dialog, xlsxOf(units));
    await within(dialog).findByLabelText("Linha dos títulos");
    await next(dialog);
    expect(await within(dialog).findByText("Escolha a linha dos títulos.")).toBeInTheDocument();
    await select(dialog, "Linha dos títulos", /^Linha 6/);
    await select(dialog, "Planta", /^Coluna C/);
    await select(dialog, "Preço", /^Coluna C/);
    await next(dialog);
    expect(await within(dialog).findByText("Esta coluna já foi escolhida.")).toBeInTheDocument();
    await select(dialog, "Planta", /^Coluna B/);
    await next(dialog);
    expect(await within(dialog).findByText("Esta coluna não tem valores depois dos títulos.")).toBeInTheDocument();
  });

  it("refuses the number of the unit in place of the floor plan", async () => {
    signedIn(page);
    const dialog = await openSheet();
    await choose(dialog, Array.from({ length: 201 }, (_, index) => `${index + 1};500000`).join("\n"), "tabela.csv");
    await within(dialog).findByLabelText("Linha dos títulos");
    await select(dialog, "Linha dos títulos", "Sem títulos");
    await select(dialog, "Planta", "Coluna A");
    await select(dialog, "Preço", "Coluna B");
    await next(dialog);
    expect(await within(dialog).findByText(/^Esta coluna tem 201 textos diferentes\./)).toBeInTheDocument();
  });
});

it("says why a file is refused, and takes another one", async () => {
  signedIn(page);
  const dialog = await openSheet();
  await choose(dialog, "Planta;Preço", "tabela.xlsx");
  const alert = await within(dialog).findByRole("alert");
  expect(alert).toHaveTextContent("Escolha uma planilha XLSX ou CSV.");
  await waitFor(() => expect(alert.parentElement).toHaveFocus());
  await choose(dialog, xlsxOf(units));
  expect(await within(dialog).findByLabelText("Linha dos títulos")).toBeInTheDocument();
  expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
});

const leaveAndReturn = async (rerender: (page: React.ReactNode) => void) => {
  rerender(<Activity mode="hidden">{page}</Activity>);
  await new Promise((resolve) => setTimeout(resolve, 20));
  rerender(<Activity mode="visible">{page}</Activity>);
};

describe("until the form is there to ask", () => {
  const file = "Planta;Preço\n3 quartos;800.000,00";
  async function toLast(dialog: HTMLElement) {
    await choose(dialog, file, "tabela.csv");
    await within(dialog).findByLabelText("Linha dos títulos");
    await select(dialog, "Linha dos títulos", /^Linha 1/);
    await select(dialog, "Planta", /^Coluna A/);
    await select(dialog, "Preço", /^Coluna B/);
    await next(dialog);
    await within(dialog).findByLabelText("3 quartos");
    await next(dialog);
  }

  it.each([
    ["while the last list is read", () => new Promise<never>(() => {}), "Carregando…"],
    ["when it fails", () => refuse(400), "Não foi possível carregar a tabela."],
  ])("closing asks %s", async (_, answer, text) => {
    server.use(http.get(`${at}/price-lists/:id`, answer));
    signedIn(page);
    const dialog = await openSheet();
    await toLast(dialog);
    await within(dialog).findByText(text);
    await userEvent.keyboard("{Escape}");
    expect(await screen.findByText("Descartar o que você digitou?")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Continuar editando" }));
    expect(dialog).toBeInTheDocument();
  });

  it("the prices go back to the last step, and ask first only when something was changed there", async () => {
    signedIn(page);
    const dialog = await openSheet();
    await toLast(dialog);
    const price = async () => within(await group(dialog, /^3 quartos/)).getByLabelText("Preço");
    await waitFor(async () => expect(await price()).toHaveValue("800.000,00"));
    const back = () => userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await back();
    const plan = await within(dialog).findByLabelText("3 quartos");
    expect(plan).toHaveValue(three.id);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await next(dialog);
    await userEvent.type(await within(dialog).findByLabelText("Vale a partir de"), "2027-02-01");
    await back();
    const question = await screen.findByRole("alertdialog", { name: "Descartar o que você mudou aqui?" });
    await userEvent.click(within(question).getByRole("button", { name: "Continuar editando" }));
    expect(within(dialog).getByLabelText("Vale a partir de")).toHaveValue("2027-02-01");
    await back();
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    expect(await within(dialog).findByLabelText("3 quartos")).toHaveValue(three.id);
  });
});

it("keeps the prices of who left the page, and says that the spreadsheet is gone before going back", async () => {
  const { rerender } = signedIn(<Activity mode="visible">{page}</Activity>);
  const dialog = await openSheet();
  await choose(dialog, "Planta;Preço\n3 quartos da planilha;800.000,00", "tabela.csv");
  await within(dialog).findByLabelText("Linha dos títulos");
  await select(dialog, "Linha dos títulos", /^Linha 1/);
  await select(dialog, "Planta", /^Coluna A/);
  await select(dialog, "Preço", /^Coluna B/);
  await next(dialog);
  await within(dialog).findByLabelText("3 quartos da planilha");
  await select(dialog, "3 quartos da planilha", /^3 quartos/);
  await next(dialog);
  await waitFor(async () =>
    expect(within(await group(dialog, /^3 quartos/)).getByLabelText("Preço")).toHaveValue("800.000,00"),
  );
  await leaveAndReturn(rerender);

  const sheet = await screen.findByRole("dialog", { name: "Importar planilha" });
  expect(within(await group(sheet, /^3 quartos/)).getByLabelText("Preço")).toHaveValue("800.000,00");
  // Nothing was changed, and it asks all the same.
  await userEvent.click(within(sheet).getByRole("button", { name: "Voltar" }));
  const question = await screen.findByRole("alertdialog", { name: "Descartar estes preços?" });
  expect(question).toHaveTextContent("Para voltar, será preciso escolher o arquivo de novo.");
  await userEvent.click(within(question).getByRole("button", { name: "Descartar" }));
  expect(await within(sheet).findByRole("heading", { name: "Escolha o arquivo" })).toBeInTheDocument();
  expect(within(sheet).queryByLabelText("Preço")).not.toBeInTheDocument();
  expect(document.body).not.toHaveTextContent("3 quartos da planilha");
});

it("goes back with what was chosen, and reads the file again for the columns", async () => {
  signedIn(page);
  const dialog = await openSheet();
  await choose(dialog, xlsxOf(units));
  await connect(dialog);
  await select(dialog, "Cobertura", "Não usar");
  await select(dialog, "3 dorms", "3 quartos");
  await next(dialog);
  await within(dialog).findByRole("heading", { name: "Qual preço vale para a planta?" });
  const back = () => userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
  await back();
  expect(await within(dialog).findByLabelText("3 dorms")).toHaveValue(three.id);
  await back();
  expect(await within(dialog).findByRole("cell", { name: "101" })).toBeInTheDocument();
  const chosen = ["Linha dos títulos", "Planta", "Preço", "Entrada (opcional)", "Parcela por mês (opcional)"].map(
    (label) => (within(dialog).getByLabelText(label) as HTMLSelectElement).value,
  );
  expect(chosen).toEqual(["2", "1", "2", "3", ""]);
  await back();
  const title = await within(dialog).findByRole("heading", { name: "Escolha o arquivo" });
  await waitFor(() => expect(title).toHaveFocus());
  await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
  await waitFor(() => expect(dialog).not.toBeInTheDocument());
});

describe("the spreadsheet does not outlive the sheet", () => {
  it("is not in the still copy of the page", async () => {
    signedIn(page);
    const dialog = await openSheet();
    await choose(dialog, xlsxOf(units));
    expect((await within(dialog).findAllByRole("cell", { name: buyer }))).toHaveLength(2);
    const { copies } = freezePage();
    expect(copies.map((copy) => copy.textContent).join()).toContain("Residencial Inventado");
    expect(copies.map((copy) => copy.outerHTML).join()).not.toContain(buyer);
  });

  it("is dropped when the page is left, and says it on the way back", async () => {
    const inMode = (mode: "visible" | "hidden") => <Activity mode={mode}>{page}</Activity>;
    const { rerender } = signedIn(inMode("visible"));
    await choose(await openSheet(), xlsxOf(units));
    await screen.findAllByRole("cell", { name: buyer });
    rerender(inMode("hidden"));
    await new Promise((resolve) => setTimeout(resolve, 20));
    rerender(inMode("visible"));
    expect(
      await screen.findByText("A planilha foi fechada quando você saiu da página. Escolha o arquivo de novo."),
    ).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(buyer);
  });

  it("asks before closing, and starts over", async () => {
    signedIn(page);
    const dialog = await openSheet();
    await choose(dialog, xlsxOf(units));
    await within(dialog).findByLabelText("Linha dos títulos");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Importar planilha" })).toHaveFocus());
    expect(within(await openSheet()).getByRole("button", { name: "Escolher arquivo" })).toBeInTheDocument();
    expect(sent).toEqual([]);
  });
});

it("keeps the values of the spreadsheet after a conflict, also the ones equal to the last list", async () => {
  server.use(http.post(`${at}/price-lists`, () => refuse(409, "Conflito", null, "conflict"), { once: true }));
  signedIn(page);
  const dialog = await openSheet();
  await choose(dialog, "Planta;Preço\n2 quartos com suíte;596.000,00\n3 quartos;800.000,00", "tabela.csv");
  await within(dialog).findByLabelText("Linha dos títulos");
  await select(dialog, "Linha dos títulos", /^Linha 1/);
  await select(dialog, "Planta", /^Coluna A/);
  await select(dialog, "Preço", /^Coluna B/);
  await next(dialog);
  await within(dialog).findByLabelText("3 quartos");
  await next(dialog);
  await userEvent.type(await within(dialog).findByLabelText("Vale a partir de"), "2027-02-01");
  await press(dialog, "Salvar tabela");
  const reload = await within(dialog).findByRole("button", { name: "Recarregar" });
  saved = { ...saved, catalog_version: 8 };
  current = { ...january, catalog_version: 8, prices: [{ ...january.prices[0], price_cents: 70_000_000 }] };
  await userEvent.click(reload);
  await waitFor(() => expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument());
  const price = within(await group(dialog, /^2 quartos/)).getByLabelText("Preço");
  expect(price).toHaveValue("596.000,00");
  expect(price).toHaveAccessibleDescription("Antes: R$ 700.000,00");
});

it.each<[string, Partial<Development>, string[]]>([
  ["who only reads", {}, ["property:read"]],
  ["without a floor plan", { floor_plans: [] }, broker],
])("is not offered: %s", async (_, development, permissions) => {
  saved = { ...saved, ...development };
  signedIn(page, permissions);
  await screen.findByRole("button", { name: "Todas as tabelas (1)" });
  expect(screen.queryByRole("button", { name: "Importar planilha" })).not.toBeInTheDocument();
});

it("shows every step to who presses twice, with the rows left out", async () => {
  signedIn(page);
  const dialog = await openSheet();
  await choose(dialog, "Planta;Preço\n2 quartos com suíte;596.000,00\n3 quartos;800.000,00\n3 quartos;", "tabela.csv");
  await within(dialog).findByLabelText("Linha dos títulos");
  await select(dialog, "Linha dos títulos", /^Linha 1/);
  await select(dialog, "Planta", /^Coluna A/);
  await select(dialog, "Preço", /^Coluna B/);
  const pressAgain = () => userEvent.click(dialog.querySelector("[data-slot=form-sheet-footer] button[type=submit]")!);
  await next(dialog);
  await waitFor(() => expect(within(dialog).getByRole("heading", { name: "Qual é a planta de cada linha?" })).toHaveFocus());
  await pressAgain();
  expect(within(dialog).getByText("Sem nenhum valor, de fora: linha 4.")).toBeVisible();
  await next(dialog);
  await waitFor(() => expect(within(dialog).getByRole("heading", { name: "Confira antes de salvar" })).toHaveFocus());
  await pressAgain();
  expect(within(dialog).queryByText("Informe a partir de quando a tabela vale.")).not.toBeInTheDocument();
  await press(dialog, "Salvar tabela");
  expect(await within(dialog).findByText("Informe a partir de quando a tabela vale.")).toBeVisible();
  expect(sent).toEqual([]);
});
