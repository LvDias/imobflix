import { QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import { HomePage } from "@/features/home/components/home-page";
import type { components } from "@/lib/api/schema";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { successOf } from "@/test/contract";
import { heldRequest } from "@/test/late-failure";
import { server } from "@/test/server";
import { ChargesPage } from "./charges-page";
import { FirstStepsBook } from "../../shared/components/first-steps-book";
import { saveUnanswered } from "../../shared/messages";
import { ChargesBlock } from "./home-block";

type Schemas = components["schemas"];
type Charge = Schemas["ChargeDto"];

vi.mock("next/navigation", () => ({
  usePathname: () => "/financeiro/avisos",
  useSearchParams: () => new URLSearchParams(),
}));

const inBook = "*/api/finance/books/empresa";
const book = { id: "empresa", name: "Empresa Exemplo" };

const charge = (id: string, changes: Partial<Charge> = {}): Charge => ({
  id,
  book_id: "empresa",
  version: 3,
  name: id,
  payment_method: "pix",
  amount: 15_000,
  frequency: "monthly",
  due_day: 10,
  notice_day: 5,
  category: { id: "escritorio", name: "Escritório" },
  responsible: { id: "ana", name: "Ana Exemplo" },
  is_active: true,
  notify: true,
  status: "up_to_date",
  late_count: 0,
  late_total: 0,
  paid_until: "2026-12-10",
  next_due_date: "2027-01-10",
  next_notice_date: "2027-01-05",
  ...changes,
});
const late = { status: "late", late_count: 3, late_total: 45_000, paid_until: "2026-09-10", next_due_date: "2026-10-10" } as const;

let charges: Charge[];
let payments: Schemas["ChargePaymentDto"][];
let responsibles: Schemas["ChargeResponsibleDto"][];
let catalog: Schemas["CatalogDto"];
let notices: Schemas["ChargeNoticeListResponse"];
let hasAutoCharges: boolean;
let sent: { method: string; path: string; body: unknown }[];

const showAt = (screenSize: "phone" | "desktop") =>
  vi
    .spyOn(window, "matchMedia")
    .mockImplementation(
      () => Object.assign(new EventTarget(), { matches: screenSize === "desktop" }) as unknown as MediaQueryList,
    );

const refuse = (status: number, code: string, message = "Recusado", field: string | null = null) =>
  HttpResponse.json({ error: { code, message, field } }, { status });

const accept =
  (changes: Partial<Charge> = {}) =>
  async ({ request }: { request: Request }) => {
    const text = await request.text();
    sent.push({
      method: request.method,
      path: new URL(request.url).pathname.split("/charges")[1],
      body: text ? JSON.parse(text) : null,
    });
    return HttpResponse.json({ data: charge("Aluguel", changes) }, { status: successOf(request) });
  };

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  showAt("phone");
  hasAutoCharges = false;
  sent = [];
  charges = [charge("Aluguel", late)];
  payments = [
    { id: "p2", due_date: "2026-09-10", date: "2026-09-09", amount: 15_000, entry_id: "e2", entry_status: "settled" },
    { id: "p1", due_date: "2026-08-10", date: "2026-08-10", amount: 14_000, entry_id: "e1", entry_status: "settled" },
  ];
  responsibles = [
    { id: "bia", name: "Bia Exemplo", is_current_user: false },
    { id: "ana", name: "Ana Exemplo", is_current_user: true },
  ];
  catalog = {
    accounts: [],
    cards: [{ id: "azul", name: "Cartão Azul", limit: 500_000, closing_day: 5, due_day: 12, version: 1 }],
    categories: [
      { id: "vendas", name: "Vendas diretas", group: "income", version: 1 },
      { id: "escritorio", name: "Escritório", group: "expense", version: 1 },
      { id: "marketing", name: "Marketing", group: "expense", version: 1 },
    ],
    subcategories: [
      { id: "sala", name: "Sala comercial", category: "escritorio", version: 1 },
      { id: "geral", name: "Geral", category: null, version: 1 },
    ],
    ids_with_entries: [],
  };
  notices = {
    data: [{ book, charge: charge("Aluguel", late) }],
    meta: { page: 1, per_page: 5, total: 1 },
    books: [{ book, count: 1 }],
  };
  return () => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  };
});

function open(page: React.ReactNode, search = "?livro=empresa") {
  const sum = (active: boolean) => {
    const counted = charges.filter((one) => one.status !== "ended" && one.is_active === active && one.late_count > 0);
    return { charges: counted.length, amount: counted.reduce((total, one) => total + one.late_total, 0) };
  };
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({
        data: {
          id: "ana",
          workspace: { id: "w", role: "owner", permissions: ["finance:access", "finance:manage"] },
          ...(hasAutoCharges && { auto_charges_enabled: true }),
        },
      }),
    ),
    http.get("*/api/finance/books", () =>
      HttpResponse.json({ data: [{ ...book, kind: "business", version: 1, member_ids: [] }] }),
    ),
    http.get(`${inBook}/catalog`, () => HttpResponse.json({ data: catalog })),
    http.get(`${inBook}/charges`, () =>
      HttpResponse.json({ data: charges, totals: { late: sum(true), late_deactivated: sum(false) }, responsibles }),
    ),
    http.get(`${inBook}/charges/:id`, () => HttpResponse.json({ data: charges[0], payments })),
    http.get("*/api/finance/charge-notices", () => HttpResponse.json(notices)),
  );
  render(
    <QueryClientProvider client={createQueryClient()}>
      <NuqsTestingAdapter searchParams={search} hasMemory>
        {page}
      </NuqsTestingAdapter>
      <Toaster />
    </QueryClientProvider>,
  );
}

const openPage = () => open(<ChargesPage />);
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
// The main button of a step waits for a moment, against a double press.
const pressReady = async (name: string) => {
  await waitFor(() => expect(screen.getByRole("button", { name })).toBeEnabled());
  await press(name);
};
const fillBill = async () => {
  await type("Cobrança", "Internet");
  await type("Valor de referência em reais", "100");
  await userEvent.selectOptions(screen.getByLabelText("Categoria"), "Escritório");
  await press("Continuar");
};
const confirm = async (name: string) =>
  userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name }));
const type = async (label: string | RegExp, value: string) => {
  const field = await screen.findByLabelText(label);
  await userEvent.clear(field);
  if (value) await userEvent.type(field, value);
};
const openData = () => press(/^Dados da cobrança/);
const openDetails = () => press(/^Mais detalhes/);
const region = (name: string) => screen.findByRole("region", { name });

describe("Cobranças", () => {
  it("groups the charges, keeps the totals apart and hides the ended ones", async () => {
    charges = [
      charge("Aluguel", late),
      charge("Internet", { status: "due", next_due_date: "2026-12-22", notify: false }),
      charge("Anuidade", { frequency: "yearly", month: 1, responsible: null }),
      charge("Sala antiga", { ...late, is_active: false }),
      charge("Site", { status: "ended", ended_on: "2026-12-20", next_due_date: null, late_count: 1, late_total: 15_000 }),
    ];
    openPage();
    const overdue = await region("Atrasado (1)");
    expect(overdue).toHaveTextContent("3 em atraso · R$ 450,00");
    expect(overdue).toHaveTextContent("Venceu em 10/10/2026 · Mensal");
    const due = await region("Avisar (1)");
    expect(due).toHaveTextContent("Vence hoje");
    expect(within(due).getByText("Sem aviso")).toBeInTheDocument();
    const upToDate = await region("Em dia (1)");
    expect(within(upToDate).getByText("Sem responsável")).toBeInTheDocument();
    expect(within(upToDate).getByText("Os avisos vão para o titular.")).toBeInTheDocument();
    expect(within(upToDate).getByRole("button", { name: "Registrar pagamento de Anuidade" })).toBeInTheDocument();
    const deactivated = await region("Desativadas (1)");
    expect(within(deactivated).getByText("Desativada")).toBeInTheDocument();
    expect(within(deactivated).queryByRole("button", { name: /^Registrar/ })).not.toBeInTheDocument();
    const summary = await region("Resumo");
    expect(summary).toHaveTextContent("Em atrasoR$ 450,001 cobrança");
    expect(summary).toHaveTextContent("Em atraso em cobranças desativadasR$ 450,001 cobrança. Fora do total acima.");
    expect(screen.queryByText("Site")).not.toBeInTheDocument();
    await press("Encerradas (1)");
    expect(await region("Encerradas (1)")).toHaveTextContent("Encerrada em 20/12/2026 · R$ 150,00 em atraso");
  });

  it("uses a table from 1280 px on", async () => {
    showAt("desktop");
    openPage();
    const table = await screen.findByRole("table", { name: "Cobranças: Atrasado" });
    expect(within(table).getAllByRole("columnheader").map(({ textContent }) => textContent)).toEqual([
      "Cobrança",
      "Situação",
      "Próximo vencimento",
      "Em atraso",
      "Valor",
      "Ações",
    ]);
    expect(within(table).getByRole("button", { name: "Registrar pagamento de Aluguel" })).toBeInTheDocument();
  });

  it.each([false, true])("leads to the expenses that wait in Lançamentos, with charges or without any: %s", async (isEmpty) => {
    if (isEmpty) charges = [];
    openPage();
    expect(await screen.findByRole("link", { name: "Ver gastos aguardando de dezembro" })).toHaveAttribute(
      "href",
      expect.stringMatching(/^\/financeiro\/lancamentos\?(livro=empresa&)?ano=2026&mes=12&grupo=gasto&situacao=aguardando$/),
    );
  });

  it("offers to register the first charge", async () => {
    charges = [];
    openPage();
    expect(await screen.findByText("Nenhuma cobrança cadastrada")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Nova cobrança" })).toHaveLength(2);
  });

  it("says that nothing is late", async () => {
    charges = [charge("Aluguel")];
    openPage();
    const summary = await region("Resumo");
    expect(summary).toHaveTextContent("Nada em atraso.");
    expect(summary).not.toHaveTextContent(/desativadas|R\$|valor de referência/);
  });

  it("says when the charges cannot be loaded", async () => {
    openPage();
    server.use(http.get(`${inBook}/charges`, () => refuse(403, "forbidden")));
    expect(await screen.findByText("Não foi possível carregar as cobranças.")).toBeInTheDocument();
  });
});

describe("the charge form", () => {
  it("registers a yearly charge on a card and says when it is due", async () => {
    server.use(http.post(`${inBook}/charges`, accept()));
    openPage();
    await screen.findByText("Aluguel");
    await press("Nova cobrança");
    await type("Cobrança", "Anuidade do CRECI");
    expect(screen.getByLabelText("Responsável")).toHaveValue("ana");
    await type("Valor de referência em reais", "1234,5");
    const category = screen.getByLabelText("Categoria");
    expect(within(category).queryByRole("option", { name: "Vendas diretas" })).not.toBeInTheDocument();
    await userEvent.selectOptions(category, "Escritório");
    await userEvent.selectOptions(screen.getByLabelText("Subcategoria (opcional)"), "Sala comercial");
    await userEvent.selectOptions(category, "Marketing");
    expect(screen.getByLabelText("Subcategoria (opcional)")).toHaveValue("");
    await press("Continuar");
    await waitFor(() => expect(screen.getByRole("heading", { level: 3, name: "Vencimento e aviso" })).toHaveFocus());
    await userEvent.click(screen.getByRole("radio", { name: "Anual" }));
    await userEvent.selectOptions(screen.getByLabelText("Mês"), "Janeiro");
    await type("Dia do vencimento", "31");
    expect(screen.getByText("Nos meses mais curtos, vale o último dia.")).toBeInTheDocument();
    await type("Dia do aviso", "20");
    expect(screen.getByText("Próximo vencimento: 31/01/2027. Aviso a partir de 20/01/2027.")).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Forma"), "Cartão de crédito");
    await pressReady("Salvar");
    expect(await screen.findByText("Preencha este campo.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.selectOptions(screen.getByLabelText("Cartão"), "Cartão Azul");
    await press("Salvar");
    expect(await screen.findByText("Cobrança salva.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        method: "POST",
        path: "",
        body: {
          action_id: expect.any(String),
          name: "Anuidade do CRECI",
          amount: 123_450,
          frequency: "yearly",
          month: 1,
          due_day: 31,
          notice_day: 20,
          category: "marketing",
          subcategory: null,
          payment_method: "credit_card",
          card: "azul",
          responsible: "ana",
          paid_until: null,
          notify: true,
        },
      },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("shows every missing field of a step at once, the month and the card included", async () => {
    openPage();
    await screen.findByText("Aluguel");
    await press("Nova cobrança");
    await press("Continuar");
    expect(await screen.findAllByText("Preencha este campo.")).toHaveLength(3);
    await waitFor(() => expect(screen.getByLabelText("Cobrança")).toHaveFocus());
    await fillBill();
    await userEvent.click(await screen.findByRole("radio", { name: "Anual" }));
    await openDetails();
    await userEvent.selectOptions(screen.getByLabelText("Forma"), "Cartão de crédito");
    await pressReady("Salvar");
    expect(await screen.findAllByText("Preencha este campo.")).toHaveLength(4);
    expect(screen.getByLabelText("Mês")).toBeInvalid();
    expect(screen.getByLabelText("Cartão")).toBeInvalid();
  });

  it("warns that a charge starts late and that the notice falls in the month before", async () => {
    openPage();
    await screen.findByText("Aluguel");
    await press("Nova cobrança");
    await fillBill();
    const notice = screen.getByLabelText("Dia do aviso");
    expect(notice).toHaveAccessibleDescription("A partir deste dia, ela aparece no Início.");
    await type("Dia do vencimento", "3");
    await type("Dia do aviso", "28");
    expect(notice).toHaveAccessibleDescription(
      "A partir deste dia, ela aparece no Início. O aviso começa no mês anterior ao vencimento.",
    );
    expect(screen.getByText(/^Próximo vencimento: 03\/01\/2027\./)).toBeVisible();
    expect(screen.getByLabelText("Pago até (opcional)")).not.toBeVisible();
    await press("Já pagou este vencimento? Informe em “Pago até”.");
    expect(screen.getByLabelText("Pago até (opcional)")).toBeVisible();
    expect(screen.getByLabelText("Pago até (opcional)")).toHaveFocus();
    await userEvent.type(screen.getByLabelText("Pago até (opcional)"), "2026-10-03");
    expect(screen.queryByRole("button", { name: /^Já pagou/ })).not.toBeInTheDocument();
    expect(await screen.findByText("Com esta data, a cobrança já começa com 2 em atraso.")).toBeInTheDocument();
    expect(screen.getByText("Próximo vencimento: 03/11/2026. Aviso a partir de 28/10/2026.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: "Avisar" }));
    expect(screen.getByText("Próximo vencimento: 03/11/2026.")).toBeInTheDocument();
    await openDetails();
    expect(screen.getByRole("button", { name: /^Mais detalhes/ })).toHaveTextContent(/ · Sem aviso · Pago até 03\/10\/2026$/);
    expect(screen.getByText("Com esta data, a cobrança já começa com 2 em atraso.")).toBeVisible();
  });

  it("changes a charge with its version and holds the other actions while it is not saved", async () => {
    server.use(http.put(`${inBook}/charges/Aluguel`, accept()));
    openPage();
    await press("Aluguel");
    expect(await screen.findByRole("button", { name: "Encerrar" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Desfazer último pagamento" })).toBeInTheDocument();
    await openData();
    await type("Cobrança", "Aluguel da sala");
    const held = [/^Registrar pagamento$/, "Desfazer último pagamento", "Desativar", "Encerrar"];
    for (const name of held) expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    expect(screen.getByText(/^Salve ou cancele as mudanças para registrar/)).toBeVisible();
    // Closed, the line says that something is not saved, and nothing comes back.
    await press("Dados da cobrança");
    expect(screen.getByRole("button", { name: "Dados da cobrança Mudanças não salvas" })).toBeInTheDocument();
    for (const name of held) expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    await press("Salvar");
    await screen.findByText("Cobrança salva.");
    expect(sent[0]).toMatchObject({
      method: "PUT",
      path: "/Aluguel",
      body: { version: 3, name: "Aluguel da sala", month: null, card: null, subcategory: null, paid_until: "2026-09-10" },
    });
  });

  it("says that emptying the paid date starts again from today", async () => {
    openPage();
    await press("Aluguel");
    await openData();
    const paidUntil = await screen.findByLabelText("Pago até (opcional)");
    expect(paidUntil).toHaveAccessibleDescription(/Se ficar vazio, a conta recomeça de hoje\.$/);
    await userEvent.clear(paidUntil);
    expect(screen.getByText("Ao salvar, próximo vencimento: 10/01/2027. Aviso a partir de 05/01/2027.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar pagamento" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Desfazer/ })).not.toBeInTheDocument();
  });

  it.each([
    ["monthly", {}, /^Dezembro já foi pago com o dia 10\. Para não pagar duas vezes, mude “Pago até” para 20\/12\/2026\.$/],
    ["yearly", { frequency: "yearly", month: 12, next_due_date: "2027-12-10" }, /^Dezembro já foi pago com o dia 10\./],
  ] as const)("says that a later day brings back the month already paid of a %s charge", async (_, changes, text) => {
    charges = [charge("Aluguel", changes)];
    openPage();
    await press("Aluguel");
    await openData();
    const again = /já foi pago com o dia/;
    await screen.findByLabelText("Pago até (opcional)");
    expect(screen.queryByText(again)).not.toBeInTheDocument();
    await type("Dia do vencimento", "20");
    expect(screen.getByText(/^Ao salvar, próximo vencimento: 20\/12\/2026\./)).toBeInTheDocument();
    expect(screen.getByText(text)).toBeInTheDocument();
    await type("Pago até (opcional)", "2026-12-20");
    expect(screen.queryByText(again)).not.toBeInTheDocument();
  });

  it.each([
    ["an earlier day", {}, "5", "2026-12-10"],
    ["a month that was not paid with the day of before", {}, "20", "2026-12-05"],
    ["no paid date", {}, "20", ""],
    ["a yearly charge that was not paid this year", { frequency: "yearly", month: 12, next_due_date: "2026-12-10" }, "20", "2025-12-31"],
  ] as const)("does not say that the month was already paid with %s", async (_, changes, day, paidUntil) => {
    charges = [charge("Aluguel", changes)];
    openPage();
    await press("Aluguel");
    await openData();
    await type("Pago até (opcional)", paidUntil);
    await type("Dia do vencimento", day);
    expect(screen.getByText(/^Ao salvar, próximo vencimento/)).toBeInTheDocument();
    expect(screen.queryByText(/já foi pago com o dia/)).not.toBeInTheDocument();
  });

  it("does not say that the month was already paid when a monthly charge becomes yearly", async () => {
    charges = [charge("Aluguel")];
    openPage();
    await press("Aluguel");
    await openData();
    await type("Dia do vencimento", "20");
    expect(screen.getByText(/^Dezembro já foi pago/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Anual" }));
    await userEvent.selectOptions(screen.getByLabelText("Mês"), "12");
    expect(screen.getByText(/^Ao salvar, próximo vencimento: 20\/12\/2026\./)).toBeInTheDocument();
    expect(screen.queryByText(/já foi pago com o dia/)).not.toBeInTheDocument();
  });

  it("says that a charge without a paid date counts from its registration", async () => {
    charges = [charge("Aluguel", { ...late, paid_until: null })];
    openPage();
    await press("Aluguel");
    expect(await screen.findByText("Pago até: não informado")).toBeVisible();
    await openData();
    expect(await screen.findByLabelText("Pago até (opcional)")).toHaveAccessibleDescription(
      /Se ficar vazio, a conta começa no dia do cadastro\.$/,
    );
    expect(screen.getByText("Próximo vencimento: 10/10/2026. Aviso a partir de 05/10/2026.")).toBeInTheDocument();
    await type("Dia do vencimento", "12");
    expect(screen.getByText("O próximo vencimento será contado a partir do dia do cadastro.")).toBeInTheDocument();
  });

  it("does not say so when an expense that entered by itself still waits", async () => {
    charges = [charge("Aluguel", { ...late, paid_until: null, waiting: ["2026-10-10"] })];
    openPage();
    await press("Aluguel");
    await openData();
    await type("Dia do vencimento", "5");
    expect(screen.queryByText("O próximo vencimento será contado a partir do dia do cadastro.")).not.toBeInTheDocument();
  });

  it("asks for another choice when the category or the person is gone", async () => {
    charges = [charge("Aluguel", { category: { id: "velha", name: "Categoria velha" }, responsible: null })];
    openPage();
    await press("Aluguel");
    const line = await screen.findByRole("button", { name: /^Dados da cobrança/ });
    expect(line).toHaveTextContent("“Categoria velha” não está mais nos ajustes. Escolha outra opção.");
    expect(line).toHaveTextContent("Quem era responsável não abre mais este livro. Escolha outra pessoa.");
    await openData();
    expect(line).toHaveTextContent(/^Dados da cobrança$/);
    expect(await screen.findByLabelText("Categoria")).toHaveValue("");
    expect(screen.getByText("“Categoria velha” não está mais nos ajustes. Escolha outra opção.")).toBeInTheDocument();
    expect(screen.getByLabelText("Responsável")).toHaveValue("");
    await press("Salvar");
    expect(await screen.findAllByText("Preencha este campo.")).toHaveLength(2);
  });

  it("shows on the field what the API refuses", async () => {
    server.use(
      http.put(`${inBook}/charges/Aluguel`, () => refuse(422, "validation", "Desfaça o pagamento primeiro.", "paid_until")),
    );
    openPage();
    await press("Aluguel");
    await openData();
    await type("Cobrança", "Outro nome");
    await press(/^Dados da cobrança/);
    await press("Salvar");
    const paidUntil = await screen.findByLabelText("Pago até (opcional)");
    await waitFor(() => expect(paidUntil).toHaveAccessibleDescription(/^Desfaça o pagamento primeiro\./));
    expect(paidUntil).toBeVisible();
    await waitFor(() => expect(paidUntil).toHaveFocus());
  });
});

describe("a payment", () => {
  const openAgain = async () => {
    await press("Registrar pagamento de Aluguel");
    return screen.findByRole("dialog", { name: "Registrar pagamento de Aluguel" });
  };
  const openPayment = () => {
    openPage();
    return openAgain();
  };

  it("names the oldest due date and says what is still late", async () => {
    server.use(http.post(`${inBook}/charges/Aluguel/payments`, accept({ ...late, late_count: 2 })));
    const sheet = await openPayment();
    expect(sheet).toHaveTextContent("Vencimento de 10/10/2026É o mais antigo em aberto.");
    expect(sheet).toHaveTextContent("Cria um gasto de R$ 150,00 em Escritório e passa ao próximo vencimento.");
    expect(sheet).toHaveTextContent(
      "Se este pagamento já entrou pela importação do extrato, não registre de novo: edite a cobrança e mude “Pago até” para 10/10/2026.",
    );
    const date = within(sheet).getByLabelText("Data do pagamento");
    expect(date).toHaveValue("2026-12-22");
    expect(date).toHaveAccessibleDescription("O dia em que o dinheiro saiu da conta.");
    await type("Valor pago em reais", "160");
    await press("Registrar pagamento");
    expect(await screen.findByText("Pagamento registrado. Ainda há 2 em atraso.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        method: "POST",
        path: "/Aluguel/payments",
        body: { due_date: "2026-10-10", date: "2026-12-22", amount: 16_000, version: 3, action_id: expect.any(String) },
      },
    ]);
  });

  it("leads to “Pago até” when the statement already has it, and changes nothing by itself", async () => {
    server.use(http.put(`${inBook}/charges/Aluguel`, accept()));
    await openPayment();
    await press("Mudar “Pago até”");
    const paidUntil = await screen.findByLabelText("Pago até (opcional)");
    await waitFor(() => expect(paidUntil).toHaveFocus());
    expect(paidUntil).toBeVisible();
    expect(paidUntil).toHaveValue("2026-09-10");
    expect(screen.getByRole("dialog", { name: "Aluguel" })).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.clear(paidUntil);
    await userEvent.type(paidUntil, "2026-10-10");
    expect(screen.getByText(/^Ao salvar, próximo vencimento: 10\/11\/2026\./)).toBeInTheDocument();
    await press("Salvar");
    await screen.findByText("Cobrança salva.");
    expect(sent).toEqual([{ method: "PUT", path: "/Aluguel", body: expect.objectContaining({ paid_until: "2026-10-10" }) }]);
  });

  it("says the next due date and that a card expense waits", async () => {
    charges = [charge("Aluguel", { ...late, late_count: 1, card: { id: "azul", name: "Cartão Azul" } })];
    server.use(http.post(`${inBook}/charges/Aluguel/payments`, accept()));
    const sheet = await openPayment();
    expect(sheet).not.toHaveTextContent("É o mais antigo em aberto.");
    expect(sheet).toHaveTextContent("Cria um gasto aguardando no Cartão Azul e passa ao próximo vencimento.");
    expect(sheet).not.toHaveTextContent("O dia em que o dinheiro saiu da conta.");
    expect(sheet).not.toHaveTextContent("extrato");
    expect(screen.queryByRole("button", { name: "Mudar “Pago até”" })).not.toBeInTheDocument();
    await press("Registrar pagamento");
    expect(await screen.findByText("Pagamento registrado. Próximo vencimento: 10/01/2027.")).toBeInTheDocument();
  });

  it("never pays the next due date when someone else paid this one", async () => {
    const dueDates: unknown[] = [];
    server.use(
      http.post(`${inBook}/charges/Aluguel/payments`, async ({ request }) => {
        dueDates.push(((await request.json()) as { due_date: string }).due_date);
        charges = [charge("Aluguel", { ...late, version: 4, next_due_date: "2026-11-10" })];
        return refuse(409, "refused", "Este vencimento já foi pago. Confira os últimos pagamentos.");
      }),
    );
    const sheet = await openPayment();
    await press("Registrar pagamento");
    expect(await within(sheet).findByText(/Este vencimento já foi pago/)).toBeInTheDocument();
    expect(await within(sheet).findByText("Vencimento de 10/09/2026")).toBeInTheDocument();
    await press("Registrar pagamento");
    await waitFor(() => expect(dueDates).toEqual(["2026-10-10", "2026-10-10"]));
  });

  it("asks to reload when “Pago até” is changed after someone else paid, and then opens the charge of now", async () => {
    const versions: unknown[] = [];
    server.use(
      http.post(`${inBook}/charges/Aluguel/payments`, () => {
        charges = [charge("Aluguel", { ...late, version: 4, paid_until: "2026-10-10", next_due_date: "2026-11-10" })];
        return refuse(409, "refused", "Este vencimento já foi pago. Confira os últimos pagamentos.");
      }),
      http.put(`${inBook}/charges/Aluguel`, async ({ request }) => {
        const { version } = (await request.json()) as { version: number };
        versions.push(version);
        return version === charges[0]!.version ? HttpResponse.json({ data: charges[0] }) : refuse(409, "conflict");
      }),
    );
    const sheet = await openPayment();
    await press("Registrar pagamento");
    await within(sheet).findByText(/Este vencimento já foi pago/);
    await press("Mudar “Pago até”");
    const paidUntil = await screen.findByLabelText("Pago até (opcional)");
    await userEvent.clear(paidUntil);
    await userEvent.type(paidUntil, "2026-10-10");
    await press("Salvar");
    expect(await screen.findByText(/^Estes dados foram alterados em outro lugar\. Recarregue/)).toBeVisible();
    expect(screen.queryByText("Cobrança salva.")).not.toBeInTheDocument();
    expect(versions).toEqual([3]);
    await press("Recarregar");
    await confirm("Descartar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Aluguel");
    expect(await screen.findByText("Próximo vencimento: 10/11/2026")).toBeVisible();
    expect(screen.getByText("Pago até 10/10/2026")).toBeVisible();
  });

  it("keeps the due date after a lost answer that was saved, while the list shows the next one", async () => {
    const dueDates: unknown[] = [];
    server.use(
      http.post(`${inBook}/charges/Aluguel/payments`, async ({ request }) => {
        dueDates.push(((await request.json()) as { due_date: string }).due_date);
        charges = [charge("Aluguel atualizado", { ...late, id: "Aluguel", version: 4, next_due_date: "2026-11-10" })];
        return HttpResponse.error();
      }),
    );
    const sheet = await openPayment();
    await type("Valor pago em reais", "160");
    await press("Registrar pagamento");
    expect(await within(sheet).findByText(saveUnanswered)).toBeInTheDocument();
    await waitFor(() => expect(screen.getAllByText("Aluguel atualizado")).not.toHaveLength(0));
    expect(sheet).toHaveTextContent("Vencimento de 10/10/2026");
    expect(within(sheet).getByLabelText("Valor pago em reais")).toHaveValue("160,00");
    await press("Registrar pagamento");
    await waitFor(() => expect(dueDates).toEqual(["2026-10-10", "2026-10-10"]));
  });

  it("repeats the same payment after a lost answer, and another amount is another one", async () => {
    const bodies: Schemas["PayChargeBody"][] = [];
    server.use(
      http.post(`${inBook}/charges/Aluguel/payments`, async ({ request }) => {
        bodies.push((await request.json()) as Schemas["PayChargeBody"]);
        return HttpResponse.error();
      }),
    );
    const sheet = await openPayment();
    const pay = async (times: number) => {
      await press("Registrar pagamento");
      await waitFor(() => expect(bodies).toHaveLength(times));
      await within(sheet).findByText(saveUnanswered);
    };
    await pay(1);
    await pay(2);
    expect(bodies[1]).toEqual(bodies[0]);
    await type("Valor pago em reais", "160");
    await pay(3);
    expect(bodies[2].action_id).not.toBe(bodies[0].action_id);
  });

  it.each([0, 2])("names no next due date when the charge was ended before the next try, with %i late", async (late_count) => {
    const ended = { status: "ended", ended_on: "2026-12-22", next_due_date: null, next_notice_date: null, late_count } as const;
    server.use(http.post(`${inBook}/charges/Aluguel/payments`, accept(ended)));
    await openPayment();
    await press("Registrar pagamento");
    expect(await screen.findByText("Pagamento registrado.")).toBeInTheDocument();
  });

  it("sends the version of the charge on the sheet, and asks to reload when it changed on another device", async () => {
    const versions: unknown[] = [];
    server.use(
      http.post(`${inBook}/charges/Aluguel/payments`, async ({ request }) => {
        versions.push(((await request.json()) as Schemas["PayChargeBody"]).version);
        return refuse(409, "conflict");
      }),
    );
    const sheet = await openPayment();
    charges = [charge("Aluguel", { ...late, version: 4, amount: 20_000, category: { id: "marketing", name: "Marketing" } })];
    await press("Registrar pagamento");
    expect(await within(sheet).findByText(/^Estes dados foram alterados em outro lugar\./)).toBeInTheDocument();
    expect(await within(sheet).findByText("Vencimento de 10/09/2026")).toBeInTheDocument();
    expect(sheet).toHaveTextContent("Cria um gasto de R$ 150,00 em Escritório");
    await press("Registrar pagamento");
    await waitFor(() => expect(versions).toEqual([3, 3]));
    await within(sheet).findByText(/^Estes dados foram alterados em outro lugar\./);
    await press("Recarregar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const next = await openAgain();
    expect(next).toHaveTextContent("Cria um gasto de R$ 200,00 em Marketing");
  });

  describe("when it changed on another device and the reading is slow", () => {
    const stale = /^Estes dados foram alterados em outro lugar\./;
    const holdReading = (answer: () => Response) => {
      const { held, release } = heldRequest();
      server.use(
        http.get(`${inBook}/charges`, async () => {
          await held;
          return answer();
        }),
      );
      return release;
    };
    const newList = () => HttpResponse.json({ data: charges, totals: { late: { charges: 0, amount: 0 }, late_deactivated: { charges: 0, amount: 0 } }, responsibles });
    const openStale = async (typed?: string) => {
      server.use(http.post(`${inBook}/charges/Aluguel/payments`, () => refuse(409, "conflict")));
      const sheet = await openPayment();
      charges = [charge("Aluguel", { ...late, version: 4, amount: 20_000 })];
      if (typed) await type("Valor pago em reais", typed);
      await press("Registrar pagamento");
      await within(sheet).findByText(stale);
      return sheet;
    };

    it("closes the sheet only with the current version read, and sends nothing meanwhile", async () => {
      const sheet = await openStale();
      const release = holdReading(newList);
      let sends = 0;
      server.use(
        http.post(`${inBook}/charges/Aluguel/payments`, () => {
          sends += 1;
          return refuse(409, "conflict");
        }),
      );
      await press("Recarregar");
      expect(await within(sheet).findByRole("button", { name: "Recarregando…" })).toHaveAttribute("aria-disabled", "true");
      const pay = within(sheet).getByRole("button", { name: "Registrar pagamento" });
      expect(pay).toHaveAttribute("aria-disabled", "true");
      await userEvent.click(pay);
      release();
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(await openAgain()).toHaveTextContent("Cria um gasto de R$ 200,00 em Escritório");
      expect(sends).toBe(0);
    });

    it("keeps what was typed and says so when the reading fails, and reads again", async () => {
      const sheet = await openStale("160");
      const release = holdReading(() => refuse(422, "invalid"));
      await press("Recarregar");
      await confirm("Descartar");
      const button = await within(sheet).findByRole("button", { name: "Recarregando…" });
      await waitFor(() => expect(button).toHaveFocus());
      release();
      expect(await within(sheet).findByText("Não foi possível recarregar. Tente de novo.")).toBeVisible();
      expect(within(sheet).getByLabelText("Valor pago em reais")).toHaveValue("160,00");
      holdReading(newList)();
      await press("Recarregar");
      await confirm("Descartar");
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    });

    it("keeps the sheet when the person types during the reading", async () => {
      const sheet = await openStale();
      const release = holdReading(newList);
      await press("Recarregar");
      await within(sheet).findByRole("button", { name: "Recarregando…" });
      await type("Valor pago em reais", "160");
      release();
      await within(sheet).findByRole("button", { name: "Recarregar" });
      expect(within(sheet).getByLabelText("Valor pago em reais")).toHaveValue("160");
    });
  });

  it("does not give its place to the charge while it is being sent, and gives it after a failure", async () => {
    const { promise: held, resolve: release } = Promise.withResolvers<void>();
    server.use(
      http.post(`${inBook}/charges/Aluguel/payments`, async () => {
        await held;
        return refuse(500, "internal");
      }),
    );
    const sheet = await openPayment();
    const change = within(sheet).getByRole("button", { name: "Mudar “Pago até”" });
    await press("Registrar pagamento");
    await waitFor(() => expect(change).toHaveAttribute("aria-disabled", "true"));
    await userEvent.click(change);
    expect(screen.getByRole("dialog", { name: "Registrar pagamento de Aluguel" })).toBeInTheDocument();
    release();
    await waitFor(() => expect(change).toHaveAttribute("aria-disabled", "false"));
    expect(await within(sheet).findByRole("alert")).toBeInTheDocument();
    await userEvent.click(change);
    expect(await screen.findByRole("dialog", { name: "Aluguel" })).toBeInTheDocument();
  });

  it("asks before “Pago até” takes the place of an amount that was typed", async () => {
    const sheet = await openPayment();
    await type("Valor pago em reais", "160");
    await press("Mudar “Pago até”");
    expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeInTheDocument();
    await press("Continuar editando");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(within(sheet).getByLabelText("Valor pago em reais")).toHaveValue("160,00");
    await press("Mudar “Pago até”");
    await press("Descartar");
    await waitFor(() => expect(screen.getByLabelText("Pago até (opcional)")).toHaveFocus());
  });

  it("is sent once while the answer does not come", async () => {
    server.use(
      http.post(`${inBook}/charges/Aluguel/payments`, async (info) => {
        await delay(50);
        return accept()(info);
      }),
    );
    const sheet = await openPayment();
    await userEvent.dblClick(within(sheet).getByRole("button", { name: "Registrar pagamento" }));
    await screen.findByText(/^Pagamento registrado/);
    expect(sent).toHaveLength(1);
  });

  it("opens from the sheet of a charge that is up to date", async () => {
    charges = [charge("Aluguel")];
    openPage();
    await press("Aluguel");
    await press("Registrar pagamento");
    const sheet = await screen.findByRole("dialog", { name: "Registrar pagamento de Aluguel" });
    expect(sheet).toHaveTextContent("Vencimento de 10/01/2027");
    expect(sheet).toContainElement(document.activeElement as HTMLElement);
  });
});

describe("a charge that enters by itself", () => {
  const choice = "Lançar sozinha no dia do vencimento";
  const waits = "O gasto deste vencimento já está em Lançamentos, como Aguardando.";
  const willEnter = "No dia do vencimento, o gasto entra sozinho em Lançamentos.";

  it.each([true, false])("offers the choice only once on, and sends nothing of it when off: %s", async (isOn) => {
    hasAutoCharges = isOn;
    charges = [charge("Aluguel", { enters_on_due: true })];
    server.use(http.put(`${inBook}/charges/Aluguel`, accept()));
    openPage();
    await press("Aluguel");
    expect(await screen.findByText("Pago até 10/12/2026")).toBeVisible();
    await openData();
    await type("Cobrança", "Aluguel da sala");
    if (isOn) {
      expect(screen.getByText(willEnter)).toBeInTheDocument();
      const box = screen.getByRole("checkbox", { name: choice });
      expect(box).toBeChecked();
      expect(box).toHaveAccessibleDescription(/Quando pagar, registre o pagamento aqui\. Marque só se o valor for sempre o mesmo\./);
      await userEvent.selectOptions(screen.getByLabelText("Forma"), "Cartão de crédito");
      expect(box).toHaveAccessibleDescription(/na fatura do cartão/);
      await userEvent.selectOptions(screen.getByLabelText("Forma"), "Pix");
      await userEvent.click(box);
    } else {
      expect(screen.queryByText(willEnter)).not.toBeInTheDocument();
      expect(screen.queryByRole("checkbox", { name: choice })).not.toBeInTheDocument();
    }
    await press("Salvar");
    await screen.findByText("Cobrança salva.");
    const body = sent[0].body as Record<string, unknown>;
    expect(body.enters_on_due).toBe(isOn ? false : undefined);
  });

  it("starts unmarked in a new charge", async () => {
    hasAutoCharges = true;
    openPage();
    await screen.findByText("Aluguel");
    await press("Nova cobrança");
    await fillBill();
    await openDetails();
    const box = screen.getByRole("checkbox", { name: choice });
    expect(box).not.toBeChecked();
    await userEvent.click(box);
    await openDetails();
    expect(screen.getByRole("button", { name: /^Mais detalhes.* · Entra sozinha$/ })).toBeInTheDocument();
  });

  it("says in the sheet and in the payment that the expense is already there, also when off", async () => {
    charges = [charge("Aluguel", { ...late, enters_on_due: true, waiting: ["2026-10-10", "2026-11-10"] })];
    openPage();
    await press("Aluguel");
    expect(await screen.findByText(waits)).toBeVisible();
    await press("Encerrar");
    expect(screen.getByRole("alertdialog")).toHaveTextContent(
      "2 gastos desta cobrança que estão em Aguardando saem do livro.",
    );
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Cancelar" }));
    await press("Registrar pagamento");
    const sheet = await screen.findByRole("dialog", { name: "Registrar pagamento de Aluguel" });
    expect(sheet).toHaveTextContent(
      "O gasto que já está em Aguardando passa a Efetivado, com este valor e esta data, e a cobrança passa ao próximo vencimento.",
    );
    expect(sheet).toHaveTextContent("O gasto em Aguardando sai do livro.");
    expect(sheet).not.toHaveTextContent("Cria um gasto");
  });

  it("creates the expense in the payment when only a later month is there", async () => {
    charges = [charge("Aluguel", { ...late, enters_on_due: true, waiting: ["2026-12-10"] })];
    openPage();
    await press("Registrar pagamento de Aluguel");
    const sheet = await screen.findByRole("dialog", { name: "Registrar pagamento de Aluguel" });
    expect(sheet).toHaveTextContent("Cria um gasto de R$ 150,00 em Escritório");
    expect(sheet).not.toHaveTextContent("em Aguardando");
  });
});

describe("a saved charge", () => {
  it("says the due date, what is late and until when it is paid before the button", async () => {
    openPage();
    await press("Aluguel");
    const pay = await screen.findByRole("button", { name: "Registrar pagamento" });
    const last = within(await region("Últimos pagamentos"));
    const facts = [
      screen.getByText("Próximo vencimento: 10/10/2026"),
      within(screen.getByRole("dialog")).getByText("3 em atraso · R$ 450,00"),
      screen.getByText("Pago até 10/09/2026"),
      await last.findByText("Vencimento de 10/09/2026"),
      await last.findByRole("button", { name: "Desfazer último pagamento" }),
    ];
    for (const fact of facts) {
      expect(fact).toBeVisible();
      expect(fact.compareDocumentPosition(pay)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    }
    expect(screen.getByRole("button", { name: "Dados da cobrança Pago até 10/09/2026 · Mensal" })).toBeInTheDocument();
    expect(screen.getByLabelText("Cobrança")).not.toBeVisible();
  });

  it("says that the payments could not be read, and never that there is none", async () => {
    // A refusal, which is not tried again.
    openPage();
    server.use(http.get(`${inBook}/charges/Aluguel`, () => refuse(400, "error")));
    await press("Aluguel");
    expect(await screen.findByText("Não foi possível carregar os pagamentos.")).toBeVisible();
    expect(screen.queryByText("Nenhum pagamento registrado.")).not.toBeInTheDocument();
  });

  it("leads from a payment to its entry, whatever the charge is called now", async () => {
    charges = [charge("Aluguel", { name: "Sala comercial" })];
    openPage();
    await press("Sala comercial");
    const list = await region("Últimos pagamentos");
    expect(await within(list).findByRole("link", { name: /do vencimento de 10\/09\/2026$/ })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?livro=empresa&ano=2026&mes=9&lancamento=e2",
    );
  });

  it("lists the last payments and undoes only the first", async () => {
    server.use(http.delete(`${inBook}/charges/Aluguel/payments/:id`, accept()));
    openPage();
    await press("Aluguel");
    const list = await region("Últimos pagamentos");
    await waitFor(() => expect(within(list).getAllByRole("listitem")).toHaveLength(1));
    await press("Pagamentos anteriores 1");
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);
    expect(within(list).getAllByRole("link")[0]).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?livro=empresa&ano=2026&mes=9&lancamento=e2",
    );
    await press("Desfazer último pagamento");
    expect(
      screen.getByText("O gasto de R$ 150,00 será excluído e a cobrança volta ao vencimento de 10/09/2026."),
    ).toBeInTheDocument();
    await confirm("Desfazer pagamento");
    await screen.findByText("Pagamento desfeito.");
    expect(sent).toEqual([{ method: "DELETE", path: "/Aluguel/payments/p2", body: null }]);
  });

  it("leads to the invoices when a paid one holds the expense", async () => {
    const message = "Este gasto está em uma fatura paga. Desfaça o pagamento da fatura primeiro.";
    charges = [charge("Aluguel", { payment_method: "credit_card", card: { id: "azul", name: "Cartão Azul" } })];
    server.use(http.delete(`${inBook}/charges/Aluguel/payments/:id`, () => refuse(409, "refused", message)));
    openPage();
    await press("Aluguel");
    await press("Desfazer último pagamento");
    await confirm("Desfazer pagamento");
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver as faturas" })).toHaveAttribute(
      "href",
      "/financeiro/cartoes?livro=empresa&cartao=azul",
    );
  });

  it("deactivates after a confirmation and activates again without one", async () => {
    server.use(http.put(`${inBook}/charges/Aluguel/activation`, accept()));
    openPage();
    await press("Aluguel");
    await press("Desativar");
    charges = [charge("Aluguel", { is_active: false, version: 4 })];
    await confirm("Desativar cobrança");
    await screen.findByText("Cobrança desativada.");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Aluguel");
    await press("Reativar");
    await screen.findByText("Cobrança reativada.");
    expect(sent.map(({ body }) => body)).toEqual([
      { version: 3, is_active: false },
      { version: 4, is_active: true },
    ]);
  });

  it("ends with the late amount in the confirmation, and asks to reload a stale one", async () => {
    server.use(http.post(`${inBook}/charges/Aluguel/end`, () => refuse(409, "conflict")));
    openPage();
    await press("Aluguel");
    await press("Encerrar");
    expect(screen.getByRole("alertdialog")).toHaveTextContent("Há R$ 450,00 em atraso, que ficam só no histórico.");
    await confirm("Encerrar cobrança");
    await screen.findByRole("button", { name: "Recarregar" });
    const { held, release } = heldRequest();
    server.use(
      http.get(`${inBook}/charges`, async () => {
        await held;
      }),
    );
    await press("Recarregar");
    await screen.findByRole("button", { name: "Recarregando…" });
    expect(screen.getByRole("button", { name: "Encerrar" })).toHaveAttribute("aria-disabled", "true");
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  const outdated = /^A cobrança mudou, e o que você digitou não pode mais ser salvo aqui\./;

  it("does not offer to reload over what was typed after a stale action", async () => {
    server.use(http.put(`${inBook}/charges/Aluguel/activation`, () => refuse(409, "conflict")));
    openPage();
    await press("Aluguel");
    await press("Desativar");
    await confirm("Desativar cobrança");
    expect(await screen.findByRole("button", { name: "Recarregar" })).toBeInTheDocument();
    await openData();
    const name = await screen.findByLabelText("Cobrança");
    await userEvent.type(name, "!");
    expect(screen.queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument();
    expect(screen.getByText(outdated)).toBeVisible();
    // Back to what it was: the failure does not come back to take the focus.
    await userEvent.type(name, "{Backspace}");
    expect(name).toHaveFocus();
    expect(screen.getByText(outdated)).toBeVisible();
  });

  const check = "confira em Cobranças antes de repetir.";

  it.each([
    { answer: "a success", respond: accept({ is_active: false }), said: "Cobrança desativada.", isOutdated: true },
    { answer: "a refusal", respond: () => refuse(409, "refused", "Recusado agora."), said: "Recusado agora.", isOutdated: false },
    { answer: "none", respond: () => HttpResponse.error(), said: `Não deu para confirmar se “Desativar” foi feito. Verifique sua conexão e ${check}`, isOutdated: false },
    { answer: "a stale one", respond: () => refuse(409, "conflict"), said: "Estes dados foram alterados em outro lugar.", isOutdated: true },
    { answer: "a charge that is gone", respond: () => refuse(404, "not_found"), said: "Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista.", isOutdated: true },
  ])("keeps what was typed while the action was on its way: $answer", async ({ respond, said, isOutdated }) => {
    const { promise: held, resolve: release } = Promise.withResolvers<void>();
    server.use(
      http.put(`${inBook}/charges/Aluguel/activation`, async (info) => {
        await held;
        return respond(info);
      }),
    );
    openPage();
    await press("Aluguel");
    await press("Desativar");
    await confirm("Desativar cobrança");
    await openData();
    await type("Cobrança", "Aluguel da sala");
    release();
    expect(await screen.findByText(said)).toBeInTheDocument();
    if (isOutdated) {
      expect(await screen.findByText(outdated)).toBeVisible();
      const save = screen.getByRole("button", { name: "Salvar" });
      expect(save).toHaveAttribute("aria-disabled", "true");
      expect(save).toHaveAccessibleDescription(outdated);
      let saves = 0;
      server.use(
        http.put(`${inBook}/charges/Aluguel`, () => {
          saves += 1;
          return refuse(404, "not_found");
        }),
      );
      await userEvent.click(save);
      await userEvent.type(screen.getByLabelText("Cobrança"), "{Enter}");
      await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
      expect(saves).toBe(0);
      await press("Cancelar");
      expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeInTheDocument();
      await press("Continuar editando");
    }
    else expect(screen.getByText(/^(“Desativar” falhou\. )?O que você digitou continua na tela\.$/)).toBeInTheDocument();
    if (said.startsWith("Não deu")) expect(screen.queryByText(/falhou/)).not.toBeInTheDocument();
    expect(screen.getByLabelText("Cobrança")).toHaveValue("Aluguel da sala");
    expect(screen.queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument();
  });

  it("does not say that an action failed when its answer was lost", async () => {
    server.use(http.post(`${inBook}/charges/Aluguel/end`, () => refuse(500, "internal")));
    openPage();
    await press("Aluguel");
    await press("Encerrar");
    await confirm("Encerrar cobrança");
    expect(await screen.findByText(`Não deu para confirmar se “Encerrar” foi feito. C${check.slice(1)}`)).toBeInTheDocument();
  });

  it("does not lead to the invoices from a charge without a card", async () => {
    server.use(http.delete(`${inBook}/charges/Aluguel/payments/:id`, () => refuse(409, "refused", "Não é o último.")));
    openPage();
    await press("Aluguel");
    await press("Desfazer último pagamento");
    await confirm("Desfazer pagamento");
    expect(await screen.findByText("Não é o último.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver as faturas" })).not.toBeInTheDocument();
  });

  it("closes and says so when the charge is gone", async () => {
    server.use(http.post(`${inBook}/charges/Aluguel/end`, () => refuse(404, "not_found")));
    openPage();
    await press("Aluguel");
    await press("Encerrar");
    await confirm("Encerrar cobrança");
    expect(await screen.findByText("Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("tells a refusal that arrives after the sheet was closed", async () => {
    let answer = () => {};
    const answered = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.post(`${inBook}/charges/Aluguel/end`, async () => {
        await answered;
        return refuse(409, "refused", "Esta cobrança já foi encerrada.");
      }),
    );
    openPage();
    await press("Aluguel");
    await press("Encerrar");
    await confirm("Encerrar cobrança");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    answer();
    expect(await screen.findByText("Esta cobrança já foi encerrada.")).toBeInTheDocument();
  });

  it("reloads the charges after a refusal", async () => {
    server.use(
      http.post(`${inBook}/charges/Aluguel/end`, () => {
        charges = [charge("Aluguel", { ...late, version: 4, late_count: 4, late_total: 60_000 })];
        return refuse(409, "refused", "Recusado agora.");
      }),
    );
    openPage();
    await press("Aluguel");
    await press("Encerrar");
    await confirm("Encerrar cobrança");
    expect(await screen.findByText("Recusado agora.")).toBeInTheDocument();
    expect(await screen.findByText("4 em atraso · R$ 600,00")).toBeInTheDocument();
  });

  it("sends an action once while the answer does not come", async () => {
    charges = [charge("Aluguel", { is_active: false })];
    let requests = 0;
    server.use(
      http.put(`${inBook}/charges/Aluguel/activation`, async () => {
        requests += 1;
        await delay(50);
        return HttpResponse.json({ data: charge("Aluguel") });
      }),
    );
    openPage();
    await press("Aluguel");
    await userEvent.dblClick(await screen.findByRole("button", { name: "Reativar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(requests).toBe(1);
  });

  it("ends for good, without a late amount in the confirmation", async () => {
    charges = [charge("Aluguel")];
    server.use(http.post(`${inBook}/charges/Aluguel/end`, accept({ status: "ended" })));
    openPage();
    await press("Aluguel");
    await press("Encerrar");
    expect(screen.getByRole("alertdialog")).not.toHaveTextContent("em atraso");
    await confirm("Encerrar cobrança");
    await screen.findByText("Cobrança encerrada.");
    expect(sent).toEqual([{ method: "POST", path: "/Aluguel/end", body: { version: 3 } }]);
  });

  it("only shows an ended charge, whose last payment can still be undone", async () => {
    charges = [charge("Aluguel", { status: "ended", ended_on: "2026-12-20", next_due_date: null })];
    openPage();
    await press("Encerradas (1)");
    await press("Aluguel");
    const sheet = await screen.findByRole("dialog", { name: "Aluguel" });
    expect(await within(sheet).findByRole("button", { name: "Desfazer último pagamento" })).toBeInTheDocument();
    expect(within(sheet).queryByRole("button", { name: /Registrar|Salvar|Desativar|Encerrar/ })).not.toBeInTheDocument();
  });
});

describe("Cobranças a vencer", () => {
  const openHome = () =>
    open(
      <HomePage start={null} entries={[{ id: "charges", permission: "finance:access", block: <ChargesBlock /> }]} />,
      "",
    );

  it("shows the oldest of every book and pays from there", async () => {
    notices.books.push({ book: { id: "pessoal", name: "Pessoal" }, count: 0 });
    notices.meta.total = 7;
    server.use(http.post(`${inBook}/charges/Aluguel/payments`, accept()));
    openHome();
    const block = await region("Cobranças a vencer (7)");
    expect(within(block).getByRole("listitem")).toHaveTextContent("Venceu em 10/10/2026");
    expect(within(block).getByText("Empresa Exemplo")).toBeInTheDocument();
    expect(within(block).getByRole("link", { name: /^Ver cobranças: Empresa Exemplo \(\d+\)$/ })).toHaveAttribute(
      "href",
      "/financeiro/avisos?livro=empresa",
    );
    await press("Registrar pagamento de Aluguel");
    expect(await screen.findByText("Livro: Empresa Exemplo")).toBeInTheDocument();
    notices = { ...notices, data: [], meta: { ...notices.meta, total: 0 } };
    await press("Registrar pagamento");
    await waitFor(() => expect(screen.queryByRole("region", { name: /^Cobranças/ })).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { name: "Início" })).toHaveFocus());
    expect(await screen.findByText("As cobranças a vencer dos livros que você acessa aparecem aqui.")).toBeInTheDocument();
  });

  it("fails on its own and loads again", async () => {
    let fails = true;
    openHome();
    server.use(
      http.get("*/api/finance/charge-notices", () => (fails ? refuse(403, "forbidden") : HttpResponse.json(notices))),
    );
    const block = await region("Cobranças a vencer");
    expect(await within(block).findByRole("alert")).toHaveTextContent("Não foi possível carregar.");
    fails = false;
    await press("Tentar novamente");
    expect(await region("Cobranças a vencer (1)")).toHaveTextContent("Aluguel");
  });

  it("counts them all in the link of the only book", async () => {
    notices.meta.total = 7;
    openHome();
    expect(await screen.findByRole("link", { name: "Ver todas (7)" })).toBeInTheDocument();
  });

  it("invites who can create books, and has none, to the first one", async () => {
    notices = { data: [], meta: { page: 1, per_page: 5, total: 0 }, books: [] };
    open(<FirstStepsBook />, "");
    expect(await screen.findByRole("link", { name: "Criar livro" })).toHaveAttribute(
      "href",
      "/financeiro/ajustes?secao=livros&novo=1",
    );
  });

  it.each([
    ["leads to the first entry while the only book is empty", 1, 0, 1, 1],
    ["ends with the first entry", 1, 1, 1, 0],
    ["does not ask about the entries of two books", 2, 0, 0, 0],
  ])("%s", async (_, books, total, readings, links) => {
    notices.books = [{ book, count: 0 }, { book: { id: "pessoal", name: "Pessoal" }, count: 0 }].slice(0, books);
    const asked = vi.fn();
    open(<FirstStepsBook />, "");
    server.use(
      http.get("*/api/finance/books/:id/entries", ({ request }) => {
        asked(new URL(request.url).search);
        return HttpResponse.json({ data: [], meta: { page: 1, per_page: 1, total } });
      }),
    );
    if (links) await screen.findByRole("link", { name: "Novo lançamento" });
    else if (readings) await waitFor(() => expect(asked).toHaveBeenCalledTimes(readings));
    // What the answer draws, or a request that should not leave.
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(asked.mock.calls).toEqual(Array.from({ length: readings }, () => ["?per_page=1"]));
    const link = screen.queryAllByRole("link");
    expect(link).toHaveLength(links);
    if (links) expect(link[0]).toHaveAttribute("href", "/financeiro/lancamentos?livro=empresa&novo=1");
  });

  it("is not there for who has no book", async () => {
    notices = { data: [], meta: { page: 1, per_page: 5, total: 0 }, books: [] };
    openHome();
    await screen.findByRole("heading", { name: "Início" });
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.queryByRole("region", { name: /^Cobranças/ })).not.toBeInTheDocument();
  });
});

describe("the page left behind", () => {
  const leaveTyping = async () => {
    open(<PageLeftBehind><ChargesPage /></PageLeftBehind>);
    await press("Nova cobrança");
    await type("Cobrança", "Texto digitado");
    await hidePage(true);
  };

  it("comes back with the sheet and what was typed", async () => {
    await leaveTyping();
    await hidePage(false);
    expect(await screen.findByLabelText("Cobrança")).toHaveValue("Texto digitado");
    await new Promise((resolve) => setTimeout(resolve, 150));
    expect(screen.queryByText("O que você digitou não foi salvo.")).not.toBeInTheDocument();
  });

  it("says elsewhere which action failed, and keeps saying it", async () => {
    const { promise: held, resolve: release } = Promise.withResolvers<void>();
    server.use(
      http.put(`${inBook}/charges/Aluguel/activation`, async () => {
        await held;
        return refuse(409, "refused", "Recusado agora.");
      }),
    );
    open(<PageLeftBehind><ChargesPage /></PageLeftBehind>);
    await press("Aluguel");
    await press("Desativar");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desativar cobrança" }));
    await openData();
    await type("Cobrança", "Texto digitado");
    await hidePage(true);
    release();
    expect(await screen.findByText("Recusado agora.")).toBeInTheDocument();
    expect(screen.getByText("“Desativar” falhou. O que você digitou continua na tela.")).toBeInTheDocument();
    // Only a notice that stays has it.
    expect(screen.getByRole("button", { name: "Fechar" })).toBeInTheDocument();
    await hidePage(false);
    expect(await screen.findByLabelText("Cobrança")).toHaveValue("Texto digitado");
  });

  it("says that the text is gone when the person lost the book meanwhile", async () => {
    await leaveTyping();
    server.use(
      http.get("*/api/finance/books", () =>
        HttpResponse.json({ data: [{ id: "outro", name: "Outro", kind: "business", version: 1, member_ids: [] }] }),
      ),
    );
    await hidePage(false);
    expect(await screen.findByText("Livro não encontrado")).toBeInTheDocument();
    expect(await screen.findByText("O que você digitou não foi salvo.")).toBeInTheDocument();
    expect(screen.queryByLabelText("Cobrança")).not.toBeInTheDocument();
  });

  it("does not leave the name of the charge in the notice when the book is gone after a lost answer", async () => {
    server.use(http.put(`${inBook}/charges/Aluguel`, () => refuse(500, "internal")));
    open(<PageLeftBehind><ChargesPage /></PageLeftBehind>);
    await press("Aluguel");
    await openData();
    await type("Cobrança", "Aluguel de Fulano");
    await press("Salvar");
    await screen.findByRole("alert");
    await hidePage(true);
    server.use(
      http.get("*/api/finance/books", () =>
        HttpResponse.json({ data: [{ id: "outro", name: "Outro", kind: "business", version: 1, member_ids: [] }] }),
      ),
    );
    await hidePage(false);
    expect(
      await screen.findByText("O envio de “Cobrança” pode ter sido salvo. Confira antes de repetir."),
    ).toBeInTheDocument();
  });
});
