import { File as NodeFile } from "node:buffer";
import { QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, onTestFinished, test, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { ImportPage } from "./import-page";

type Schemas = components["schemas"];
type Line = Schemas["StatementLineDto"];

const push = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", async (original) => ({
  ...(await original<object>()),
  usePathname: () => "/financeiro/importar",
  useRouter: () => ({ push }),
}));

const idOf = (number: number) => `0193e0a0-0000-7000-8000-${String(number).padStart(12, "0")}`;
const [bank, otherBank, sales, contributions, marketing] = [1, 2, 3, 4, 5].map(idOf);
const importId = idOf(90);

const line = (number: number, more: Partial<Line> = {}): Line => ({
  number,
  date: "2026-12-10",
  description: `Linha ${number}`,
  amount: 1_000 * number,
  direction: number % 2 ? "in" : "out",
  situation: "new",
  ...more,
});
const similar = { id: "e", date: "2026-12-09", description: "Aluguel", amount: 3_000, kind: "other" as const, status: "settled" as const, can_settle: false };
const someLines = [
  line(1),
  line(2),
  line(3, { situation: "similar", similar }),
  // Before the others: a new line among the days that went in starts unticked.
  line(4, { situation: "already_imported", date: "2026-12-01" }),
  line(5, { situation: "error", amount: null, direction: null, reason: "Valor com duas leituras: 1.234" }),
];

const scene = {
  accounts: [] as Schemas["AccountDto"][],
  categories: [] as Schemas["CategoryDto"][],
  lines: [] as Line[],
  awaited: [] as { id: string; description: string; date: string; amount: number }[],
  lists: [] as string[],
  hasRentalMonths: false,
  hasFeeReviews: false,
  gone: false,
  reading: undefined as Promise<void> | undefined,
  uploads: [] as URLSearchParams[],
  confirmations: [] as Schemas["ConfirmStatementImportBody"][],
  upload: undefined as (() => Response | Promise<Response>) | undefined,
  confirm: undefined as (() => Response | Promise<Response>) | undefined,
};

beforeEach(() => {
  push.mockReset();
  Object.assign(scene, {
    accounts: [
      { id: bank, name: "Banco Exemplo", version: 1 },
      { id: otherBank, name: "Outro Banco", version: 1 },
    ],
    categories: [
      { id: sales, name: "Vendas", group: "income", version: 1 },
      { id: contributions, name: "Aportes", group: "contribution", version: 1 },
      { id: marketing, name: "Marketing", group: "expense", version: 1 },
    ],
    lines: someLines,
    awaited: [],
    lists: [],
    hasRentalMonths: false,
    hasFeeReviews: false,
    gone: false,
    reading: undefined,
    uploads: [],
    confirmations: [],
    upload: undefined,
    confirm: undefined,
  });
});

const preview = (format: "ofx" | "csv" = "ofx"): Schemas["StatementImportDto"] => ({
  id: importId,
  format,
  account: { id: bank, name: "Banco Exemplo" },
  expires_at: "2026-12-24T12:00:00Z",
  lines: scene.lines,
});
const problem = (status: number, code: string, message = "Recusado", field?: string) =>
  HttpResponse.json({ error: { code, message, field } }, { status });
const uploaded = (format: "ofx" | "csv" = "ofx") => HttpResponse.json({ data: { import: preview(format) } }, { status: 201 });
const confirmed = ({ lines }: Schemas["ConfirmStatementImportBody"]) => {
  const settled_entries = lines.filter((sent) => sent.settles_entry_id ?? sent.settles_with_other_amount).length;
  const other_amounts = lines.flatMap(({ number, settles_with_other_amount: seen }) => {
    const { amount } = scene.lines.find((one) => one.number === number)!;
    if (!seen || seen.expected_amount === amount) return [];
    return [{ ...seen, description: scene.awaited.find(({ id }) => id === seen.entry_id)!.description, amount: amount! }];
  });
  return HttpResponse.json({
    data: { entries: lines.length - settled_entries, settled_entries, newest_on: "2026-11-30", other_amounts },
  });
};
const columns = () =>
  HttpResponse.json({
    data: {
      columns: {
        rows: [
          [{ text: "Data" }, { text: "Histórico" }, { text: "Valor" }],
          [{ text: "22/12/2026", date: "2026-12-22" }, { text: "Pix <b>recebido</b>" }, { text: "1.500,00", amount: 150_000 }],
        ],
        suggestion: { has_header: true, date_column: 0, description_column: 1, amount_column: 2 },
      },
    },
  });

function open(search = "?livro=empresa") {
  const base = "*/api/finance";
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({
        data: {
          id: "ana",
          rental_months_enabled: scene.hasRentalMonths,
          rental_fees_enabled: scene.hasFeeReviews,
          workspace: { id: "w", role: "owner", permissions: ["finance:access"] },
        },
      }),
    ),
    http.get(`${base}/books`, () =>
      HttpResponse.json({
        data: [
          { id: "empresa", name: "Imobiliária Exemplo", kind: "business", version: 1, member_ids: null },
          { id: "pessoal", name: "Pessoal Exemplo", kind: "personal", version: 1, member_ids: null },
        ],
      }),
    ),
    http.get(`${base}/books/:book/catalog`, async () => {
      await scene.reading;
      return HttpResponse.json({
        data: { accounts: scene.accounts, cards: [], categories: scene.categories, subcategories: [], ids_with_entries: [] },
      });
    }),
    http.get(`${base}/books/:book/entries`, ({ request }) => {
      const { search, searchParams } = new URL(request.url);
      scene.lists.push(search);
      const [text, page] = [searchParams.get("text") ?? "", Number(searchParams.get("page"))];
      const found = scene.awaited.filter(({ description }) => description.includes(text));
      const data = found.slice((page - 1) * 20, page * 20);
      return HttpResponse.json({ data, meta: { page, per_page: 20, total: found.length }, totals: {} });
    }),
    http.post(`${base}/books/:book/statement-imports`, ({ request }) => {
      const { searchParams } = new URL(request.url);
      scene.uploads.push(searchParams);
      return scene.upload?.() ?? uploaded();
    }),
    http.get(`${base}/books/:book/statement-imports/:id`, async ({ params }) => {
      await scene.reading;
      return scene.gone ? problem(404, "not_found") : HttpResponse.json({ data: { ...preview(), id: String(params.id) } });
    }),
    http.post(`${base}/books/:book/statement-imports/:id/confirmation`, async ({ request }) => {
      const body = (await request.json()) as Schemas["ConfirmStatementImportBody"];
      scene.confirmations.push(body);
      return scene.confirm?.() ?? confirmed(body);
    }),
  );
  const { container } = render(
    <QueryClientProvider client={createQueryClient()}>
      <NuqsTestingAdapter searchParams={search} hasMemory>
        <ImportPage />
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
  return container;
}
const openPreview = (search = "") => open(`?livro=empresa&importacao=${importId}${search}`);

const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const choose = async (label: string | RegExp, option: string) =>
  userEvent.selectOptions(await screen.findByLabelText(label), option);
const heading = (name: string) => screen.findByRole("heading", { level: 2, name });
const attach = async (container: HTMLElement, name = "extrato.ofx") => {
  await screen.findByRole("button", { name: /^(Escolher|Trocar) arquivo$/ });
  const file = new NodeFile(["x"], name) as unknown as File;
  await userEvent.upload(container.querySelector("input[type=file]") as HTMLInputElement, file);
};
const row = (number: number) => screen.findByRole("checkbox", { name: new RegExp(`^Linha ${number},`) });
const awaits = (number: number, id = `parcela-${number}`, date = "2026-11-10") =>
  line(number, {
    situation: "similar",
    similar: { id, date, description: `Comissão ${id}`, amount: 1_000 * number, kind: "awaited_commission", status: "pending", can_settle: true },
  });
const ask = (number: number) => screen.findByRole("radiogroup", { name: new RegExp(`^O que fazer com Linha ${number},`) });
const answer = async (number: number, name: string) =>
  userEvent.click(within(await ask(number)).getByRole("radio", { name }));
const categorize = async () => {
  await choose(/^Categoria de Linha 1,/, "Vendas");
  await choose(/^Categoria de Linha 2,/, "Marketing");
};

test("an OFX file goes straight to the preview, and the book can no longer change", async () => {
  const container = open();
  expect(await screen.findByLabelText("Livro")).toBeInTheDocument();
  await choose("Conta bancária", "Banco Exemplo");
  await attach(container);
  await press("Continuar");
  await waitFor(async () => expect(await heading("Confira o que vai entrar")).toHaveFocus());
  expect(screen.getByText("Passo 2 de 3: Conferência")).toBeInTheDocument();
  expect(screen.queryByLabelText("Livro")).not.toBeInTheDocument();
  expect(scene.uploads.map((query) => Object.fromEntries(query))).toEqual([{ account: bank }]);
});

test("the first step points out what is missing and what the API refuses", async () => {
  const container = open();
  await press("Continuar");
  expect(await screen.findByText("Preencha este campo.")).toBeInTheDocument();
  expect(screen.getByText("Escolha um arquivo.")).toBeInTheDocument();
  expect(scene.uploads).toEqual([]);
  scene.upload = () => problem(422, "validation", "Este arquivo não é um extrato OFX ou CSV. PDF e print não servem: no site ou no aplicativo do banco, procure exportar o extrato em OFX.", "file");
  await choose("Conta bancária", "Banco Exemplo");
  await attach(container);
  await press("Continuar");
  expect(await screen.findByText("Este arquivo não é um extrato OFX ou CSV. PDF e print não servem: no site ou no aplicativo do banco, procure exportar o extrato em OFX.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Trocar arquivo" })).toHaveFocus();
});

test("changing the file drops the answer of the one before", async () => {
  let answer = () => {};
  scene.upload = () => new Promise((resolve) => (answer = () => resolve(uploaded())));
  const container = open();
  await choose("Conta bancária", "Banco Exemplo");
  await attach(container);
  await press("Continuar");
  await waitFor(() => expect(scene.uploads).toHaveLength(1));
  await attach(container, "outro.csv");
  await act(async () => answer());
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(await heading("Escolha o extrato")).toBeInTheDocument();
  expect(screen.getByText(/outro\.csv/)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Continuar" })).toBeInTheDocument();
});

test("a CSV file asks for its columns, shows the example as text and keeps them on the way back", async () => {
  scene.upload = columns;
  const container = open();
  await choose("Conta bancária", "Banco Exemplo");
  await attach(container, "extrato.csv");
  await press("Continuar");
  await heading("Diga o que há em cada coluna");
  expect(screen.getByLabelText("Data")).toHaveValue("0");
  expect(screen.getByText(/22\/12\/2026 · Pix <b>recebido<\/b> ·/)).toBeInTheDocument();
  await choose("Data", "Coluna 2: Histórico");
  expect(await screen.findByText("Não reconhecemos a data nesta coluna. Escolha outra.")).toBeInTheDocument();
  await press("Continuar");
  expect(await screen.findByText("Esta coluna já foi usada em Data.")).toBeInTheDocument();
  await choose("Data", "Coluna 1: Data");

  scene.upload = () => uploaded("csv");
  await press("Continuar");
  await heading("Confira o que vai entrar");
  expect(screen.getByText("Passo 3 de 4: Conferência")).toBeInTheDocument();
  expect(Object.fromEntries(scene.uploads[1])).toEqual({
    account: bank,
    date_column: "0",
    description_column: "1",
    amount_column: "2",
    has_header: "true",
  });

  await userEvent.click(await row(1));
  await press("Voltar");
  await heading("Diga o que há em cada coluna");
  await press("Voltar");
  expect(await screen.findByLabelText("Conta bancária")).toHaveValue(bank);
  await press("Continuar");
  await heading("Diga o que há em cada coluna");
  await press("Continuar");
  expect(await row(1)).not.toBeChecked();
  expect(scene.uploads).toHaveLength(2);
});

test("only new lines start ticked, and the missing categories are pointed out", async () => {
  openPreview();
  expect(await row(1)).toBeChecked();
  expect(await row(3)).not.toBeChecked();
  expect(await row(4)).toBeDisabled();
  expect(await row(5)).toBeDisabled();
  expect(screen.getByText("Parecida com Aluguel, 09/12/2026, R$ 30,00.")).toBeInTheDocument();
  expect(screen.getByText("Valor com duas leituras: 1.234")).toBeInTheDocument();
  const options = within(screen.getByLabelText(/^Categoria de Linha 1,/)).getAllByRole("option");
  expect(options.map(({ textContent }) => textContent)).toEqual(["Escolha a categoria", "Vendas", "Aportes"]);

  await choose(/^Categoria de Linha 1,/, "Vendas");
  await press("Importar 2 lançamentos");
  expect(await screen.findByText(/Falta a categoria de 1 linha\./)).toBeInTheDocument();
  await press("Mostrar essas linhas");
  expect(screen.queryByRole("checkbox", { name: /^Linha 1,/ })).not.toBeInTheDocument();
  await choose(/^Categoria de Linha 2,/, "Marketing");
  expect(await row(2)).toBeInTheDocument();
  expect(scene.confirmations).toEqual([]);

  await press("Importar 2 lançamentos");
  expect(await heading("Importação concluída")).toBeInTheDocument();
  expect(scene.confirmations).toEqual([
    {
      lines: [
        { number: 1, situation: "new", category: sales },
        { number: 2, situation: "new", category: marketing },
      ],
    },
  ]);
  expect(screen.getByText("2 lançamentos importados em Banco Exemplo.")).toBeInTheDocument();
  expect(screen.getByText("3 linhas ficaram de fora: 1 já importada, 1 não selecionada, 1 com erro.")).toBeInTheDocument();
  const address = screen.getByRole("link", { name: "Ver lançamentos" }).getAttribute("href");
  expect(address).toBe("/financeiro/lancamentos?livro=empresa&ano=2026&mes=11");
  expect(screen.queryByRole("link", { name: "Ver lançamentos aguardando" })).not.toBeInTheDocument();
  expect(screen.queryByRole("link", { name: "Conciliar com o livro pessoal" })).not.toBeInTheDocument();
});

const lost = /^Se você já tinha começado a conferir, as escolhas não ficaram guardadas\. Confira de novo antes de importar\.$/;

describe("a file that went in before, in part", () => {
  const before = (number: number, date: string) => line(number, { situation: "already_imported", date });
  const secondFile = [before(11, "2026-12-05"), line(1, { date: "2026-12-05" }), line(2), before(12, "2026-12-15"), line(3, { date: "2026-12-16" })];

  test("starts unticked what is among its days, says how many, and the filter still ticks them", async () => {
    scene.lines = secondFile;
    openPreview();
    expect(await row(1)).not.toBeChecked();
    expect(await row(2)).not.toBeChecked();
    expect(await row(3)).toBeChecked();
    const note = screen.getByRole("note");
    expect(
      within(note).getByText(
        "Parte deste arquivo já está no livro. As 2 Novas de 05/12/2026 a 15/12/2026 começam desmarcadas: marque só o que falta.",
      ),
    ).toBeVisible();
    expect(within(note).getByText(/^As outras Novas começam marcadas\. Entre elas pode haver/)).toBeVisible();
    await userEvent.click(screen.getByRole("radio", { name: "Novas 3" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Selecionar as 3 linhas deste filtro" }));
    expect(screen.getByRole("button", { name: "Importar 3 lançamentos" })).toBeInTheDocument();
  });

  test("leaves the awaited commission as it was, and speaks of a single line", async () => {
    scene.lines = [before(11, "2026-12-10"), line(1), awaits(3)];
    openPreview();
    expect(within(await ask(3)).getByRole("radio", { name: "Deixar de fora" })).toBeChecked();
    const note = screen.getByRole("note");
    expect(note).toHaveTextContent(
      "Parte deste arquivo já está no livro. A Nova do dia 10/12/2026 começa desmarcada: marque só se ela falta no livro.Entre as Novas pode haver",
    );
  });

  test("does not untick what the person sent when other lines went in meanwhile", async () => {
    scene.lines = [line(1, { date: "2026-12-05" }), line(2), line(3, { date: "2026-12-15" })];
    openPreview();
    await categorize();
    await choose(/^Categoria de Linha 3,/, "Vendas");
    scene.lines = [before(1, "2026-12-05"), line(2), before(3, "2026-12-15")];
    scene.confirm = () => problem(409, "refused");
    await press("Importar 3 lançamentos");
    expect(await screen.findByText("2 linhas mudaram de situação. Confira e importe de novo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Importar 1 lançamento" })).toBeInTheDocument();
  });
});

test("only a preview opened by its address says that earlier choices are not there", async () => {
  openPreview();
  await row(1);
  expect(within(screen.getByRole("note")).getByText(lost)).toBeVisible();
  cleanup();
  const container = open();
  await choose("Conta bancária", "Banco Exemplo");
  await attach(container);
  await press("Continuar");
  await row(1);
  expect(screen.queryByText(lost)).not.toBeInTheDocument();
});

test("the line says that the entry that looks the same still waits, to the screen reader too", async () => {
  scene.lines = [line(1), line(3, { situation: "similar", similar: { ...similar, status: "pending" } })];
  openPreview();
  const waits = await row(3);
  expect(waits).not.toBeChecked();
  expect(waits).toHaveAccessibleDescription(/^Parecida com Aluguel, .*, que ainda está em Aguardando\. Se for o mesmo dinheiro, não importe esta linha: em Lançamentos/);
});

test("says what to leave out", async () => {
  openPreview();
  await row(1);
  const note = screen.getByRole("note");
  expect(note.textContent?.match(/duas vezes/g)).toHaveLength(1);
  expect(within(note).getByText(/^As Novas começam marcadas\./)).toBeVisible();
  expect(
    within(note).getByText(
      "Comissão que caiu com outro valor também vem como Nova: na própria linha, toque em “É uma comissão, com outro valor”.",
    ),
  ).toBeVisible();
  expect(within(note).getByText("É um movimento entre contas do mesmo livro? Deixe de fora.")).not.toBeVisible();
  await userEvent.click(within(note).getByText("O que deixar de fora"));
  expect(within(note).getByText("É um movimento entre contas do mesmo livro? Deixe de fora.")).toBeVisible();
  const items = within(note).getAllByRole("listitem");
  expect(items.map(({ textContent }) => textContent)).toEqual([
    "Já está em Lançamentos como Aguardando, com o mesmo valor? Deixe de fora e, lá, toque em Marcar como efetivado. Se a linha está marcada com Confira, responda nela.",
    "Já está como Aguardando, com outro valor, e não é comissão? Deixe de fora. Em Lançamentos, abra o lançamento, corrija o valor e a data e mude para Efetivado.",
    "Duas parcelas caíram juntas? Deixe a linha de fora e, em Lançamentos, marque cada uma. Se a soma não bate, corrija os valores antes.",
    "É o pagamento da fatura? Se as compras do cartão já estão no livro, deixe de fora e registre em Cartões. Se não estão, importe a linha como Gasto.",
    "É um movimento entre contas do mesmo livro? Deixe de fora.",
  ]);
  expect(within(note).getByText(/^Deixe de fora também os resgates/)).toBeInTheDocument();
  expect(within(note).queryByText(/aluguéis/)).not.toBeInTheDocument();
  expect(within(note).queryByText(/taxa/)).not.toBeInTheDocument();
  expect(within(note).getByText(/^Uma linha parece repetida e começa desmarcada\. A marca pode errar\. Se o lançamento do livro ainda está Aguardando, veja abaixo\.$/)).toBeVisible();
});

test("the lines to answer have a filter of their own, which the notice opens", async () => {
  const commission = { ...similar, kind: "awaited_commission" as const, status: "pending" as const, can_settle: true };
  scene.lines = [...someLines.filter(({ number }) => number !== 6), line(6, { situation: "similar", similar: commission }), line(7, { situation: "similar", similar: { ...commission, id: "f" } })];
  openPreview();
  await ask(6);
  const count = (name: string) => screen.getByRole("radio", { name });
  expect(count("Parecem repetidas 1")).toBeInTheDocument();
  expect(count("Confira 2")).not.toBeChecked();
  await userEvent.click(screen.getByRole("button", { name: "Mostrar só Confira" }));
  expect(count("Confira 2")).toBeChecked();
  expect(screen.getAllByRole("radiogroup", { name: /^O que fazer com/ })).toHaveLength(2);
  expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { name: "Linhas do arquivo" })).toHaveFocus());
  await userEvent.click(count("Parecem repetidas 1"));
  expect(screen.queryByRole("radiogroup", { name: /^O que fazer com/ })).not.toBeInTheDocument();
});

test("offers only the situations of this file, and shows every line to an address that asks for another", async () => {
  scene.lines = [line(1), line(4, { situation: "already_imported", date: "2026-12-01" })];
  openPreview("&situacao=confira");
  await row(1);
  expect(screen.getAllByRole("radio")).toHaveLength(3);
  for (const name of ["Todas 2", "Novas 1", "Já importadas 1"]) expect(screen.getByRole("radio", { name })).toBeInTheDocument();
  expect(screen.queryByRole("radio", { name: /^Confira/ })).not.toBeInTheDocument();
  expect(screen.getByRole("radio", { name: "Todas 2" })).toBeChecked();
});

test("says that the rents of others are not of the person, only with the control of the months", async () => {
  scene.hasRentalMonths = true;
  openPreview();
  expect(
    await screen.findByText(
      "Desmarque os aluguéis de imóveis de outras pessoas e os repasses aos proprietários: esse dinheiro não é seu.",
    ),
  ).toBeVisible();
  const folded = screen.getByText(
    "Desses aluguéis, entram no livro só a sua taxa e a comissão da locação. Se a taxa foi descontada do aluguel, ela não tem linha própria no extrato: lance à mão.",
  );
  expect(folded).not.toBeVisible();
  await userEvent.click(screen.getByText("O que deixar de fora"));
  expect(folded).toBeVisible();
});

test("sends the fee to its reviews when they are on", async () => {
  scene.hasRentalMonths = true;
  scene.hasFeeReviews = true;
  openPreview();
  await userEvent.click(await screen.findByText("O que deixar de fora"));
  expect(
    screen.getByText("Desses aluguéis, entram no livro só a sua taxa e a comissão da locação. Confirme a taxa em Taxas de aluguel."),
  ).toBeVisible();
});

test.each([
  ["cards", false],
  ["the table", true],
])("in %s, a commission that is still awaited starts out, with its three answers", async (_, matches) => {
  const media = Object.assign(new EventTarget(), { matches }) as unknown as MediaQueryList;
  vi.spyOn(window, "matchMedia").mockReturnValue(media);
  onTestFinished(() => void vi.mocked(window.matchMedia).mockRestore());
  const commission = { ...similar, date: "2026-11-10", description: "Comissão da Casa Inventada", kind: "awaited_commission" as const, status: "pending" as const, can_settle: true };
  scene.lines = [line(1, { situation: "similar", similar: commission })];
  openPreview();
  const question = await ask(1);
  expect(screen.queryAllByRole("table")).toHaveLength(Number(matches));
  expect(question).toHaveAccessibleName(/, Confira$/);
  expect(question).toHaveAccessibleDescription(
    "Pode ser a comissão que você espera: Comissão da Casa Inventada, prevista para 10/11/2026.",
  );
  expect(within(question).getAllByRole("radio").map((radio) => radio.getAttribute("aria-checked"))).toEqual(["true", "false", "false"]);
  expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  expect(screen.queryByLabelText(/^Categoria de/)).not.toBeInTheDocument();
  await answer(1, "É outro dinheiro");
  expect(screen.getByLabelText(/^Categoria de/)).toBeInTheDocument();
  await answer(1, "É esta comissão");
  expect(screen.queryByLabelText(/^Categoria de/)).not.toBeInTheDocument();
  expect(
    screen.getByText(
      "Comissão da Casa Inventada, prevista para 10/11/2026, passa a Efetivado em 10/12/2026, em Banco Exemplo. Nenhuma receita nova é criada.",
    ),
  ).toBeInTheDocument();
  expect(screen.queryByText(/^Parecida com/)).not.toBeInTheDocument();
  expect(screen.queryByText("Parece repetida")).not.toBeInTheDocument();
});

test("settles a commission beside the new lines, counts it apart and remembers when it was planned for", async () => {
  scene.lines = [line(1), awaits(3)];
  openPreview();
  await choose(/^Categoria de Linha 1,/, "Vendas");
  await answer(3, "É esta comissão");
  expect(screen.getByText(/^1 comissão a efetivar:/)).toHaveTextContent("1 comissão a efetivar: R$ 30,00");
  expect(screen.getByText("1 selecionada")).toBeInTheDocument();
  await press("Importar 1 lançamento e efetivar 1 comissão");
  await heading("Importação concluída");
  expect(scene.confirmations).toEqual([
    {
      lines: [
        { number: 1, situation: "new", category: sales },
        { number: 3, situation: "similar", settles_entry_id: "parcela-3" },
      ],
    },
  ]);
  expect(screen.getByText("1 lançamento importado e 1 comissão efetivada em Banco Exemplo.")).toBeInTheDocument();
  expect(screen.getByText("Comissão parcela-3: 10/11/2026")).toBeInTheDocument();
  expect(screen.queryByText(/de fora/)).not.toBeInTheDocument();
});

test("a link takes the keyboard past the lines to the button, and counts every ticked one", async () => {
  scene.lines = [line(1), line(2), awaits(3)];
  openPreview();
  await answer(3, "É esta comissão");
  await userEvent.click(screen.getByRole("link", { name: "Pular para Importar (3 linhas marcadas)" }));
  expect(screen.getByRole("button", { name: "Importar 2 lançamentos e efetivar 1 comissão" })).toHaveFocus();
});

test("with every category chosen, one Enter skips the lines without importing, and the next one imports", async () => {
  scene.lines = [line(1), line(2)];
  openPreview();
  await categorize();
  screen.getByRole("link", { name: "Pular para Importar (2 linhas marcadas)" }).focus();
  await userEvent.keyboard("{Enter}");
  expect(screen.getByRole("button", { name: "Importar 2 lançamentos" })).toHaveFocus();
  expect(scene.confirmations).toEqual([]);
  await userEvent.keyboard("{Enter}");
  await waitFor(() => expect(screen.getByRole("heading", { name: "Importação concluída" })).toHaveFocus());
  expect(scene.confirmations).toHaveLength(1);
});

test("a statement with only a commission settles it and speaks of no entry", async () => {
  scene.lines = [awaits(3)];
  openPreview();
  await press("Importar lançamentos");
  expect(await screen.findByText("Selecione ao menos uma linha.")).toBeInTheDocument();
  await answer(3, "É esta comissão");
  await press("Efetivar 1 comissão");
  expect(await screen.findByText("1 comissão efetivada em Banco Exemplo.")).toBeInTheDocument();
});

const awaitsPlain = (number: number, more: Partial<NonNullable<Line["similar"]>> = {}) =>
  line(number, {
    situation: "similar",
    similar: { ...similar, id: `lancamento-${number}`, description: `Conta ${number}`, amount: 1_000 * number, status: "pending", can_settle: true, ...more },
  });

test("settles entries still in Aguardando by their lines, of money in and out, without a category", async () => {
  scene.lines = [line(1), awaitsPlain(3), awaitsPlain(4), awaitsPlain(6)];
  openPreview();
  await choose(/^Categoria de Linha 1,/, "Vendas");
  const awaited = screen.getByText(/^3 linhas podem já estar no livro como Aguardando e começam de fora\.$/);
  expect(within(awaited).getByRole("button", { name: "Mostrar só Confira" })).toBeInTheDocument();
  const question = await ask(3);
  expect(question).toHaveAccessibleDescription("Pode ser um lançamento que ainda está em Aguardando: Conta 3, previsto para 09/12/2026.");
  expect(within(question).getByRole("radio", { name: "Deixar de fora" })).toBeChecked();
  await answer(3, "É outro dinheiro");
  await choose(/^Categoria de Linha 3,/, "Vendas");
  await answer(3, "É este lançamento");
  expect(screen.queryByLabelText(/^Categoria de Linha 3,/)).not.toBeInTheDocument();
  expect(
    screen.getByText(
      "Conta 3, previsto para 09/12/2026, passa a Efetivado em 10/12/2026, em Banco Exemplo. A categoria continua a mesma, e nenhum lançamento novo é criado.",
    ),
  ).toBeInTheDocument();
  await answer(4, "É este lançamento");
  // Money in and money out are not added together.
  expect(screen.getByText(/^2 lançamentos a efetivar:/)).toHaveTextContent("2 lançamentos a efetivar: entradas R$ 30,00, saídas R$ 40,00");
  await press("Importar 1 lançamento e efetivar 2 lançamentos");
  await heading("Importação concluída");
  expect(scene.confirmations).toEqual([
    {
      lines: [
        { number: 1, situation: "new", category: sales },
        { number: 3, situation: "similar", settles_entry_id: "lancamento-3" },
        { number: 4, situation: "similar", settles_entry_id: "lancamento-4" },
      ],
    },
  ]);
  expect(screen.getByText("1 lançamento importado e 2 lançamentos efetivados em Banco Exemplo.")).toBeInTheDocument();
  expect(screen.getByText("Conta 4: 09/12/2026")).toBeInTheDocument();
  expect(screen.getByText(/^Uma linha parecida com um lançamento em Aguardando ficou de fora\./)).toBeInTheDocument();
  const { searchParams } = new URL(screen.getByRole("link", { name: "Ver lançamentos aguardando" }).getAttribute("href")!, "http://localhost");
  expect(Object.fromEntries(searchParams)).toEqual({ livro: "empresa", ano: "2026", mes: "12", situacao: "aguardando" });
});

test("a commission and another entry together are counted as entries, and one entry in two lines is pointed out", async () => {
  scene.lines = [awaits(3), awaitsPlain(5, { id: "o-mesmo" }), awaitsPlain(7, { id: "o-mesmo" })];
  openPreview();
  await answer(3, "É esta comissão");
  await answer(5, "É este lançamento");
  await answer(7, "É este lançamento");
  await press("Efetivar 3 lançamentos");
  expect(await screen.findByText("O mesmo lançamento está em mais de uma linha. Deixe em uma só.")).toBeInTheDocument();
  await press("Mostrar essas linhas");
  expect(screen.getAllByRole("radiogroup", { name: /^O que fazer com/ })).toHaveLength(2);
  expect(scene.confirmations).toEqual([]);
});

test("an entry settled in another tab meanwhile is not imported as new, and its line is shown", async () => {
  scene.lines = [awaitsPlain(3)];
  openPreview();
  await answer(3, "É outro dinheiro");
  await choose(/^Categoria de Linha 3,/, "Vendas");
  await answer(3, "É este lançamento");
  scene.lines = [awaitsPlain(3, { status: "settled", can_settle: false })];
  scene.confirm = () => problem(409, "refused", "1 linha mudou de situação. Confira e importe de novo.");
  await press("Efetivar 1 lançamento");
  expect(await screen.findByText("1 linha mudou de situação. Confira e importe de novo.")).toBeInTheDocument();
  expect(screen.getByRole("radio", { name: "Mudaram 1" })).toBeChecked();
  expect(await row(3)).not.toBeChecked();
  expect(screen.getByRole("button", { name: "Importar lançamentos" })).toBeInTheDocument();
});

test("choosing many lines at once never answers for a commission", async () => {
  scene.lines = [line(1), line(2), awaits(3)];
  openPreview();
  await userEvent.click(await screen.findByRole("checkbox", { name: "Selecionar as 2 linhas deste filtro" }));
  await userEvent.click(screen.getByRole("checkbox", { name: "Selecionar as 2 linhas deste filtro" }));
  expect(within(await ask(3)).getByRole("radio", { name: "Deixar de fora" })).toBeChecked();
});

test("the same commission in two lines is pointed out, and nothing is sent", async () => {
  scene.lines = [awaits(3, "a"), awaits(5, "a"), awaits(7, "b")];
  openPreview();
  for (const number of [3, 5, 7]) await answer(number, "É esta comissão");
  await press("Efetivar 3 comissões");
  expect(await screen.findByText("A mesma comissão está em mais de uma linha. Deixe em uma só.")).toBeInTheDocument();
  await press("Mostrar essas linhas");
  expect(screen.getAllByRole("radiogroup", { name: /^O que fazer com/ })).toHaveLength(2);
  expect(scene.confirmations).toEqual([]);
  await answer(5, "Deixar de fora");
  await press("Efetivar 2 comissões");
  await heading("Importação concluída");
  // The line left out is of a commission that was settled: nothing to remind of.
  expect(screen.queryByText(/^Uma linha parecida com a sua comissão/)).not.toBeInTheDocument();
});

test("a commission that is no longer the one shown has to be answered again", async () => {
  scene.lines = [awaits(3, "a")];
  openPreview();
  await answer(3, "É esta comissão");
  scene.lines = [awaits(3, "b")];
  scene.confirm = () => problem(409, "refused", "1 linha mudou de situação. Confira e importe de novo.");
  await press("Efetivar 1 comissão");
  expect(await screen.findByText("1 linha mudou de situação. Confira e importe de novo.")).toBeInTheDocument();
  expect(within(await ask(3)).getByRole("radio", { name: "Deixar de fora" })).toBeChecked();
});

test("a commission settled in another tab meanwhile is not imported as new, and its line is shown", async () => {
  const answered = awaits(3);
  scene.lines = [answered];
  openPreview();
  await answer(3, "É outro dinheiro");
  await choose(/^Categoria de Linha 3,/, "Vendas");
  await answer(3, "É esta comissão");
  scene.lines = [{ ...answered, similar: { ...answered.similar!, kind: "other", status: "settled", can_settle: false } }];
  scene.confirm = () => problem(409, "refused", "1 linha mudou de situação. Confira e importe de novo.");
  await press("Efetivar 1 comissão");
  expect(await screen.findByText("1 linha mudou de situação. Confira e importe de novo.")).toBeInTheDocument();
  expect(screen.getByRole("radio", { name: "Mudaram 1" })).toBeChecked();
  expect(await row(3)).not.toBeChecked();
});

test("a long list of planned dates is folded, and what to do with them stays on sight", async () => {
  scene.lines = [3, 5, 7, 9, 11, 13].map((number) => awaits(number));
  openPreview();
  for (const { number } of scene.lines) await answer(number, "É esta comissão");
  await press("Efetivar 6 comissões");
  await heading("Importação concluída");
  expect(screen.getByText("Comissão parcela-3: 10/11/2026")).not.toBeVisible();
  expect(screen.getByText(/^Se efetivou por engano, abra a comissão/)).toBeVisible();
  await press("Datas previstas antes (6) Esta lista só aparece aqui.");
  expect(screen.getByText("Comissão parcela-3: 10/11/2026")).toBeVisible();
});

test("an answer that may be of an earlier request says no planned date", async () => {
  scene.lines = [awaits(3)];
  openPreview();
  await answer(3, "É esta comissão");
  scene.confirm = () => HttpResponse.error();
  await press("Efetivar 1 comissão");
  expect(await screen.findByText(/Verifique sua conexão e toque de novo em Efetivar, sem enviar o arquivo outra vez/)).toBeInTheDocument();
  scene.confirm = undefined;
  await press("Efetivar 1 comissão");
  expect(await screen.findByText("1 comissão efetivada em Banco Exemplo.")).toBeInTheDocument();
  expect(screen.queryByText("Data prevista antes:")).not.toBeInTheDocument();
});

const [first, second, far] = [
  { id: "p1", description: "Comissão do Ipê, 1 de 2", date: "2026-12-05", amount: 1_200 },
  { id: "p2", description: "Comissão do Ipê, 2 de 2", date: "2026-11-05", amount: 1_500 },
  { id: "p3", description: "Comissão do Jatobá", date: "2026-05-05", amount: 1_000 },
];
const other = "É uma comissão, com outro valor";
const starting = ({ description }: { description: string }) => new RegExp(`^${description}`);
const openList = async (number: number, name = other) => {
  await press(new RegExp(`^${name}: Linha ${number},`));
  return screen.findByRole("dialog", { name: "Escolher a comissão" });
};
const pick = async (number: number, { description }: { description: string }, name = other) => {
  const sheet = await openList(number, name);
  await userEvent.click(await within(sheet).findByRole("radio", { name: starting({ description }) }));
  await userEvent.click(within(sheet).getByRole("button", { name: "Usar esta comissão" }));
  await waitFor(() => expect(sheet).not.toBeInTheDocument());
};

test("a line settles a commission of another amount, which only the person chooses", async () => {
  scene.lines = [line(1), line(2)];
  scene.awaited = [first, second];
  openPreview();
  await choose(/^Categoria de Linha 2,/, "Marketing");
  expect(screen.queryByRole("button", { name: /outro valor: Linha 2,/ })).not.toBeInTheDocument();
  expect(scene.lists).toEqual([]);
  const sheet = await openList(1);
  expect(await within(sheet).findByText("Prevista para 05/12/2026, R$ 12,00")).toBeInTheDocument();
  expect(scene.lists).toEqual([`?awaited_in=${bank}&page=1&per_page=20`]);
  await userEvent.click(within(sheet).getByRole("button", { name: "Usar esta comissão" }));
  expect(within(sheet).getByText("Escolha uma comissão.")).toBeInTheDocument();
  expect(within(sheet).getByRole("radio", { name: starting(first) })).toHaveFocus();
  await userEvent.click(within(sheet).getByRole("radio", { name: starting(first) }));
  const difference = "Esperado R$ 12,00. Entrou R$ 10,00. Diferença de R$ 2,00 a menos.";
  expect(within(sheet).getByRole("button", { name: "Usar esta comissão" })).toHaveAccessibleDescription(
    `${first.description}, prevista para 05/12/2026. ${difference}`.replaceAll("R$ ", "R$\u00a0"),
  );
  await userEvent.click(within(sheet).getByRole("button", { name: "Usar esta comissão" }));
  await waitFor(() => expect(screen.getByRole("button", { name: /^Trocar a comissão: Linha 1,/ })).toHaveFocus());
  expect(
    screen.getByText(
      `${first.description}, prevista para 05/12/2026, passa a Efetivado em 10/12/2026, em Banco Exemplo. ${difference} Nenhuma receita nova é criada.`,
    ),
  ).toBeInTheDocument();
  expect(screen.queryByLabelText(/^Categoria de Linha 1,/)).not.toBeInTheDocument();
  await press("Importar 1 lançamento e efetivar 1 comissão");
  await heading("Importação concluída");
  expect(scene.confirmations.at(-1)?.lines).toEqual([
    { number: 1, situation: "new", settles_with_other_amount: { entry_id: "p1", expected_amount: 1_200 } },
    { number: 2, situation: "new", category: marketing },
  ]);
  expect(screen.getByText("Entrou com outro valor:")).toBeInTheDocument();
  expect(screen.getByText(`${first.description}: ${difference}`)).toBeInTheDocument();
  expect(screen.getByText(`${first.description}: 05/12/2026`)).toBeInTheDocument();
});

test("the same amount has no difference, and is not said to have come in another", async () => {
  scene.lines = [line(1)];
  scene.awaited = [far];
  openPreview();
  await pick(1, far);
  expect(screen.getByText(/Esperado R\$ 10,00\. Entrou R\$ 10,00\. Sem diferença\./)).toBeInTheDocument();
  await press("Efetivar 1 comissão");
  await heading("Importação concluída");
  expect(screen.queryByText("Entrou com outro valor:")).not.toBeInTheDocument();
});

test("a commission of one line is not free for another, however it was chosen", async () => {
  scene.lines = [line(1), awaits(3, "p2"), line(5)];
  scene.awaited = [first, second, far];
  openPreview();
  await answer(3, "É esta comissão");
  await pick(1, first);
  const sheet = await openList(5);
  expect(await within(sheet).findByRole("radio", { name: starting(far) })).toBeInTheDocument();
  expect(within(sheet).getAllByRole("radio")).toHaveLength(1);
  expect(within(sheet).getByText("Já em outra linha deste extrato: Comissão do Ipê, 1 de 2; Comissão do Ipê, 2 de 2.")).toBeInTheDocument();
});

test("the same commission chosen first by its amount and then beside its line stops both", async () => {
  scene.lines = [line(1), awaits(3, "p2")];
  scene.awaited = [second];
  openPreview();
  await pick(1, second);
  await answer(3, "É esta comissão");
  await press("Efetivar 2 comissões");
  expect(await screen.findByText("A mesma comissão está em mais de uma linha. Deixe em uma só.")).toBeInTheDocument();
  expect(scene.confirmations).toEqual([]);
});

test("undoing the choice gives the line back as it came, with the focus on the way to choose again", async () => {
  scene.lines = [line(1), awaits(3)];
  scene.awaited = [first, second];
  openPreview();
  await pick(1, first);
  await userEvent.click(screen.getByRole("checkbox", { name: /^Selecionar a linha|^Linha 1,/ }));
  expect(screen.queryByText(/^Comissão do Ipê/)).not.toBeInTheDocument();
  await pick(3, first);
  expect(screen.queryByRole("radiogroup", { name: /^O que fazer com Linha 3,/ })).not.toBeInTheDocument();
  await press(/^Desfazer a escolha: Linha 3,/);
  expect(screen.getByRole("button", { name: /^É uma comissão, com outro valor: Linha 3,/ })).toHaveFocus();
  expect(within(await ask(3)).getByRole("radio", { name: "Deixar de fora" })).toBeChecked();
});

test("choosing all the lines spares the ones of a commission", async () => {
  scene.lines = [line(1), line(3), line(5)];
  scene.awaited = [first];
  openPreview();
  await pick(1, first);
  await userEvent.click(screen.getByRole("checkbox", { name: "Selecionar as 2 linhas deste filtro" }));
  expect(screen.getByRole("button", { name: "Efetivar 1 comissão" })).toBeInTheDocument();
});

test("searches, and turns the pages", async () => {
  scene.lines = [line(1)];
  scene.awaited = [...Array.from({ length: 21 }, (_, index) => ({ ...first, id: `m${index}`, description: `Parcela ${index + 1}` })), far];
  openPreview();
  const sheet = await openList(1);
  await userEvent.click(await within(sheet).findByRole("button", { name: "Próxima" }));
  expect(await within(sheet).findByRole("radio", { name: /^Parcela 21/ })).toBeInTheDocument();
  await userEvent.type(within(sheet).getByRole("searchbox"), "Jatobá");
  await waitFor(() => expect(within(sheet).getAllByRole("radio")).toHaveLength(1));
  await userEvent.type(within(sheet).getByRole("searchbox"), " x");
  expect(await within(sheet).findByText("Nenhuma comissão aguardando com esta busca.")).toBeInTheDocument();
});

const commissionChanged = "Nada foi importado: uma comissão que você escolheu mudou no livro. Escolha a comissão de novo e importe.";

test.each([
  ["changed: every one chosen in the list goes, because the API does not say which", () => problem(409, "commission_changed", commissionChanged), commissionChanged, 2],
  [
    "cannot be of its line: only that one goes",
    () => problem(422, "invalid", "A mesma comissão está escolhida em duas linhas. Deixe em uma só.", "lines[1].settles_with_other_amount"),
    "A mesma comissão está escolhida em duas linhas. Deixe em uma só.",
    1,
  ],
])("a commission that %s", async (_, refusal, text, gone) => {
  scene.lines = [line(1), line(3), line(5), awaits(7, "p3")];
  scene.awaited = [first, second];
  openPreview();
  await choose(/^Categoria de Linha 1,/, "Vendas");
  await choose(/^Categoria de Linha 5,/, "Vendas");
  await answer(7, "É esta comissão");
  await pick(3, first);
  await pick(5, second);
  scene.confirm = refusal;
  const before = scene.lists.length;
  await press("Importar 1 lançamento e efetivar 3 comissões");
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(screen.getByRole("radio", { name: `Mudaram ${gone}` })).toBeChecked();
  // Out, though its category was chosen before: it must not go in as new money.
  expect(await row(3)).not.toBeChecked();
  expect(screen.queryByRole("checkbox", { name: /^Selecionar/ })).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("radio", { name: "Todas 4" }));
  expect(screen.getByRole("checkbox", { name: /^Selecionar/ })).toBeInTheDocument();
  expect(await row(1)).toBeChecked();
  expect(within(await ask(7)).getByRole("radio", { name: "É esta comissão" })).toBeChecked();
  expect(screen.queryAllByRole("button", { name: /^Trocar a comissão/ })).toHaveLength(2 - gone);
  await openList(3);
  await waitFor(() => expect(scene.lists.length).toBeGreaterThan(before));
});

test("a lost answer is asked again with the same body, and still tells the amounts", async () => {
  scene.lines = [line(1)];
  scene.awaited = [first];
  openPreview();
  await pick(1, first);
  scene.confirm = () => HttpResponse.error();
  await press("Efetivar 1 comissão");
  expect(await screen.findByText(/Verifique sua conexão/)).toBeInTheDocument();
  scene.confirm = undefined;
  await press("Efetivar 1 comissão");
  expect(await screen.findByText("Entrou com outro valor:")).toBeInTheDocument();
  expect(scene.confirmations[1]).toEqual(scene.confirmations[0]);
});

test("a personal book has no commission to choose", async () => {
  scene.lines = [line(1)];
  open(`?livro=pessoal&importacao=${importId}`);
  await row(1);
  expect(screen.queryByRole("button", { name: /outro valor/ })).not.toBeInTheDocument();
  expect(screen.getByRole("note")).toHaveTextContent("Já está como Aguardando e caiu com outro valor (imposto, divisão)? Deixe de fora.");
});

const twoLeftOut =
  "2 linhas parecidas com as suas comissões ficaram de fora. Se o dinheiro caiu, em Lançamentos, toque em Marcar como efetivado em cada uma.";

test.each([
  [
    "one commission",
    ["2026-11-10"],
    "Uma linha parecida com a sua comissão ficou de fora. Se o dinheiro caiu, em Lançamentos, toque em Marcar como efetivado na comissão.",
    [["Ver lançamentos aguardando", "2026", "11"]],
  ],
  [
    "commissions of two months",
    ["2026-11-10", "2026-12-05"],
    twoLeftOut,
    [["Ver lançamentos aguardando", "2026", "todos"]],
  ],
  [
    "commissions of two years",
    ["2027-01-10", "2026-12-20"],
    twoLeftOut,
    [
      ["Ver lançamentos aguardando de 2026", "2026", "12"],
      ["Ver lançamentos aguardando de 2027", "2027", "1"],
    ],
  ],
])("the result reminds of %s left out, and leads to where they wait", async (_, days, text, links) => {
  const invoice = line(11, { situation: "similar", similar: { ...similar, kind: "invoice" } });
  // The commission of 2025 was ticked: it went in. The invoice stayed out, and is no commission. Nothing to remind of either.
  scene.lines = [line(1), ...days.map((date, index) => awaits(3 + 2 * index, undefined, date)), awaits(9, undefined, "2025-01-05"), invoice];
  openPreview();
  await choose(/^Categoria de Linha 1,/, "Vendas");
  await answer(9, "É outro dinheiro");
  await choose(/^Categoria de Linha 9,/, "Vendas");
  await press("Importar 2 lançamentos");
  await heading("Importação concluída");
  expect(screen.getByText(text)).toBeInTheDocument();
  const shown = screen.getAllByRole("link", { name: /^Ver lançamentos aguardando/ }).map((link) => {
    const { searchParams } = new URL(link.getAttribute("href") ?? "", "http://localhost");
    expect(Object.fromEntries(searchParams)).toMatchObject({ livro: "empresa", grupo: "receita", situacao: "aguardando" });
    return [link.textContent, searchParams.get("ano"), searchParams.get("mes")];
  });
  expect(shown).toEqual(links);
});

test.each([
  [[line(1)], "Vale para a linha selecionada, em todas as páginas."],
  [
    [line(1), line(2)],
    "Vale para as 2 linhas selecionadas, em todas as páginas. Se uma delas é diferente, escolha a categoria na própria linha.",
  ],
])("the sheet of the category says what it is for", async (lines, text) => {
  scene.lines = lines;
  openPreview();
  await row(1);
  await press("Definir categoria");
  expect(screen.getByRole("dialog", { name: "Definir categoria" })).toHaveAccessibleDescription(text);
});

test("a category for many lines spares the ones that already have it", async () => {
  scene.lines = [line(1), line(3), line(5), line(2)];
  openPreview();
  await choose(/^Categoria de Linha 1,/, "Vendas");
  await press("Definir categoria");
  await choose("Entradas (2)", "Aportes");
  await press("Definir");
  expect(await screen.findByText("Categoria definida em 2 linhas.")).toBeInTheDocument();
  expect(screen.getByLabelText(/^Categoria de Linha 1,/)).toHaveValue(sales);
  expect(screen.getByLabelText(/^Categoria de Linha 5,/)).toHaveValue(contributions);
  await choose(/^Categoria de Linha 2,/, "Marketing");
  await press("Importar 4 lançamentos");
  expect(await screen.findByRole("link", { name: "Conciliar com o livro pessoal" })).toBeInTheDocument();
});

test("both links of the result open the date of the newest entry, not the one of the address", async () => {
  scene.lines = [line(1, { date: "2024-12-30" }), line(3, { date: "2025-01-02" })];
  scene.confirm = () => HttpResponse.json({ data: { entries: 2, settled_entries: 0, other_amounts: [], newest_on: "2025-01-02" } });
  open(`?livro=empresa&ano=2026&mes=12&importacao=${importId}`);
  await row(1);
  await press("Definir categoria");
  await choose("Entradas (2)", "Aportes");
  await press("Definir");
  await press("Importar 2 lançamentos");
  const address = async (name: string) => (await screen.findByRole("link", { name })).getAttribute("href");
  expect(await address("Ver lançamentos")).toBe("/financeiro/lancamentos?livro=empresa&ano=2025&mes=1");
  expect(await address("Conciliar com o livro pessoal")).toBe("/financeiro/conciliacao?livro=empresa&ano=2025&mes=1");
});

test("5.000 lines show 50 at a time, and the choices hold on every page", async () => {
  scene.lines = Array.from({ length: 5_000 }, (_, index) => line(index + 1));
  openPreview();
  await userEvent.click(await row(1));
  expect(screen.getAllByRole("checkbox", { name: /^Linha/ })).toHaveLength(50);
  await press("Próxima");
  expect(await row(51)).toBeInTheDocument();
  await press("Anterior");
  expect(await row(1)).not.toBeChecked();
  expect(screen.getByRole("button", { name: "Importar 4.999 lançamentos" })).toBeInTheDocument();
  await userEvent.click(screen.getByRole("checkbox", { name: "Selecionar as 5.000 linhas deste filtro" }));
  expect(screen.getByRole("button", { name: "Importar 5.000 lançamentos" })).toBeInTheDocument();
}, 20_000);

test("lines that changed meanwhile are shown and nothing is imported", async () => {
  openPreview();
  await categorize();
  scene.lines = [line(1, { situation: "similar", similar }), ...someLines.slice(1)];
  scene.confirm = () => problem(409, "refused", "1 linha mudou de situação. Confira e importe de novo.");
  await press("Importar 2 lançamentos");
  expect(await screen.findByText("1 linha mudou de situação. Confira e importe de novo.")).toBeInTheDocument();
  expect(await row(1)).not.toBeChecked();
  expect(screen.getByRole("radio", { name: "Mudaram 1" })).toBeChecked();
  expect(screen.getByRole("button", { name: "Importar 1 lançamento" })).toBeInTheDocument();
});

test("trying again after a lost answer shows the first one", async () => {
  openPreview();
  await categorize();
  scene.confirm = () => HttpResponse.error();
  await press("Importar 2 lançamentos");
  const doubt = "Não deu para confirmar se o extrato foi importado. Verifique sua conexão e toque de novo em Importar, sem enviar o arquivo outra vez: nada entra duas vezes.";
  expect(await screen.findByText(doubt)).toBeInTheDocument();
  await userEvent.click(await row(1));
  scene.confirm = () => HttpResponse.json({ data: { entries: 2, settled_entries: 0, other_amounts: [], newest_on: "2026-12-10" } });
  await press("Importar 1 lançamento");
  expect(await screen.findByText("2 lançamentos importados em Banco Exemplo.")).toBeInTheDocument();
});

test("a confirmation that ends late becomes a notice and does not hold the next file", async () => {
  const container = open();
  await choose("Conta bancária", "Banco Exemplo");
  await attach(container);
  await press("Continuar");
  await categorize();
  let answer = () => {};
  scene.confirm = () =>
    new Promise((resolve) => (answer = () => resolve(HttpResponse.json({ data: { entries: 2, settled_entries: 0, other_amounts: [], newest_on: "2026-12-10" } }))));
  const back = screen.getByRole("button", { name: "Voltar" });
  await press("Importar 2 lançamentos");
  await waitFor(() => expect(scene.confirmations).toHaveLength(1));
  back.closest("fieldset")?.removeAttribute("disabled");
  await userEvent.click(back);
  await heading("Escolha o extrato");

  const other = idOf(91);
  scene.upload = () => HttpResponse.json({ data: { import: { ...preview(), id: other } } }, { status: 201 });
  await attach(container, "outro.ofx");
  await press("Continuar");
  await categorize();
  const answerFirst = answer;
  scene.gone = true;
  await press("Importar 2 lançamentos");
  await waitFor(() => expect(scene.confirmations).toHaveLength(2));
  await act(async () => answerFirst());
  expect(await screen.findByText("2 lançamentos importados em Banco Exemplo.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Importando…" })).toBeInTheDocument();
  expect(screen.getByRole("heading", { level: 2, name: "Confira o que vai entrar" })).toBeInTheDocument();
  expect(screen.getByLabelText(/^Categoria de Linha 1,/)).toHaveValue(sales);

  await act(async () => answer());
  expect(await heading("Importação concluída")).toBeInTheDocument();
});

const held = () => {
  let release = () => {};
  const wait = new Promise<void>((resolve) => (release = resolve));
  return { wait, release };
};
const settled = () => act(() => new Promise((resolve) => setTimeout(resolve, 100)));

async function uploadAndChoose() {
  const container = open();
  await choose("Conta bancária", "Banco Exemplo");
  await attach(container);
  await press("Continuar");
  await categorize();
}

async function goBackWhileSending() {
  const back = screen.getByRole("button", { name: "Voltar" });
  back.closest("fieldset")?.removeAttribute("disabled");
  await userEvent.click(back);
  await heading("Escolha o extrato");
}

test("whoever left before a lost answer is told to check the entries", async () => {
  await uploadAndChoose();
  const answer = held();
  scene.confirm = () => answer.wait.then(() => HttpResponse.error());
  await press("Importar 2 lançamentos");
  await waitFor(() => expect(scene.confirmations).toHaveLength(1));
  await goBackWhileSending();
  answer.release();
  expect(
    await screen.findByText("Não sabemos se o extrato foi importado. Confira os lançamentos antes de enviar de novo."),
  ).toBeInTheDocument();
});

test.each([
  ["preview", 409, "refused", undefined, /mudou de situação/],
  ["catalog", 422, "validation", "lines[1].category", /não pode mais ser usada/],
])("the %s read again after the person left changes nothing", async (_, status, code, field, message) => {
  await uploadAndChoose();
  const reading = held();
  scene.confirm = () => {
    scene.reading = reading.wait;
    scene.lines = [line(1, { situation: "similar", similar }), ...someLines.slice(1)];
    return problem(status, code, "Recusado", field);
  };
  await press("Importar 2 lançamentos");
  await waitFor(() => expect(scene.confirmations).toHaveLength(1));
  await settled();
  await goBackWhileSending();
  reading.release();
  await settled();
  await press("Continuar");
  expect(await row(1)).toBeInTheDocument();
  expect(screen.queryByText(message)).not.toBeInTheDocument();
});

test("changing the book cancels the file being sent", async () => {
  const container = open();
  await choose("Conta bancária", "Banco Exemplo");
  await attach(container);
  const sent = held();
  scene.upload = () => sent.wait.then(() => uploaded());
  await press("Continuar");
  await waitFor(() => expect(scene.uploads).toHaveLength(1));
  await choose("Livro", "Pessoal Exemplo · Pessoal (PF)");
  await waitFor(() => expect(screen.getByRole("button", { name: "Escolher arquivo" })).toBeInTheDocument());
  sent.release();
  await settled();
  expect(screen.getByRole("heading", { level: 2, name: "Escolha o extrato" })).toBeInTheDocument();
});

test("an expired preview goes back to the first step", async () => {
  scene.gone = true;
  openPreview();
  expect(await screen.findByText("Esta prévia não está mais disponível. Envie o arquivo de novo.")).toBeInTheDocument();
  expect(await screen.findByLabelText("Conta bancária")).toBeInTheDocument();
});

test("an account removed after the preview asks for another one", async () => {
  openPreview();
  await categorize();
  scene.accounts = scene.accounts.slice(1);
  scene.confirm = () => problem(422, "validation", "Escolha uma opção deste livro.", "account");
  await press("Importar 2 lançamentos");
  expect(await screen.findByText(/A conta bancária desta prévia foi excluída/)).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByRole("option", { name: "Banco Exemplo" })).not.toBeInTheDocument());
});

test("a category removed meanwhile has to be chosen again", async () => {
  openPreview();
  await categorize();
  scene.categories = scene.categories.slice(0, 2);
  scene.confirm = () => problem(422, "validation", "Escolha uma opção deste livro.", "lines[1].category");
  await press("Importar 2 lançamentos");
  expect(await screen.findByText("A categoria Marketing não pode mais ser usada nestas linhas. Escolha outra.")).toBeInTheDocument();
  expect(screen.getByLabelText(/^Categoria de Linha 2,/)).toHaveValue("");
  expect(screen.getByLabelText(/^Categoria de Linha 1,/)).toHaveValue(sales);
});

test("a file already in the book has nothing to import", async () => {
  scene.lines = [line(1, { situation: "already_imported" })];
  openPreview();
  expect(await screen.findByText("Tudo deste arquivo já está no livro.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Importar/ })).not.toBeInTheDocument();
});

test("leaving asks only when there is something to lose", async () => {
  openPreview();
  await row(1);
  await userEvent.click(await row(1));
  await userEvent.click(screen.getByRole("link", { name: "Resumo" }));
  const dialog = await screen.findByRole("alertdialog", { name: "Sair sem importar?" });
  await userEvent.click(within(dialog).getByRole("button", { name: "Continuar aqui" }));
  expect(await row(1)).not.toBeChecked();
  expect(push).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole("link", { name: "Resumo" }));
  await press("Sair");
  expect(push).toHaveBeenCalledWith("/financeiro?livro=empresa");
});

test("without a bank account the form is not shown", async () => {
  scene.accounts = [];
  open();
  expect(await screen.findByRole("link", { name: "Cadastrar conta bancária" })).toHaveAttribute(
    "href",
    "/financeiro/ajustes?livro=empresa&secao=contas",
  );
  expect(screen.queryByRole("button", { name: "Continuar" })).not.toBeInTheDocument();
});
