import type { Locator, Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expect, financeBooks, owner, test } from "./test";
import { openRecordRows } from "./record-rows";

test.beforeEach(({ context }) => openRecordRows(context));

test.describe.configure({ mode: "parallel" });

// "Salvar" clicked before a list arrives waits for it. Next keeps the page left behind, hidden, and shows the same one on
// the way back: nothing may be sent then without a new click.

type Schemas = components["schemas"];

const uuid = (tail: string) => `0193e0a0-0000-7000-8000-0000000000${tail}`;
const page1 = (total: number) => ({ page: 1, per_page: 20, total });
const contact: Schemas["ContactDto"] = {
  id: uuid("b1"),
  version: 3,
  contact_type: "person",
  name: "Bia Teste",
  whatsapp: "+5562999990000",
  profiles: ["buyer"],
  labels: [],
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
};
const category = (tail: string, name: string, group: Schemas["CategoryDto"]["group"]) => ({ id: uuid(tail), name, group, version: 1 });
const catalog = (...categories: ReturnType<typeof category>[]) => ({
  accounts: [],
  cards: [],
  categories,
  subcategories: [],
  ids_with_entries: [],
});
const withdrawals = category("c2", "Retiradas dos sócios", "withdrawal");
const catalogs = {
  empresa: catalog(
    category("c1", "Marketing", "expense"),
    withdrawals,
    category("c3", "Aportes dos sócios", "contribution"),
    category("c4", "Vendas diretas", "income"),
  ),
  pessoal: catalog(category("c5", "Outras receitas", "income"), category("c6", "Empresa", "expense")),
};
const withdrawal = {
  id: uuid("e1"),
  version: 1,
  date: "2026-12-18",
  description: "Retirada",
  group: "withdrawal",
  category: { id: withdrawals.id, name: withdrawals.name },
  payment_method: "pix",
  amount: 600_000,
  status: "settled",
  frequency: "once",
  origin: "statement",
  is_linked: false,
  has_hidden_side: false,
};
const commission = {
  id: uuid("e2"),
  version: 1,
  status: "to_review",
  deal: { id: uuid("d1"), property_title: "Apartamento 1", buyer_name: "Cliente Exemplo" },
  closed_on: "2026-12-20",
  sale_value: 1_000_000,
  fee: 50_000,
  fee_percentage: "5",
  entries: { settled_count: 0, pending_count: 0, received: 0, pending: 0 },
  has_other_issue: false,
};
const sum = { total: 600_000, paired: 0, unpaired: 600_000 };
const none = { income: 0, expense: 0, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 };

function answerOf(path: string, query: URLSearchParams) {
  const book = /^finance\/books\/(empresa|pessoal)\/catalog$/.exec(path)?.[1];
  if (book) return { data: catalogs[book as keyof typeof catalogs] };
  if (path === "me") return { data: owner };
  if (path === "finance/books") return { data: financeBooks };
  if (path === `contacts/${contact.id}`) return { data: contact };
  if (path === `contacts/${contact.id}/arrival`) return { data: null };
  if (path === "members") {
    return { data: [{ id: owner.id, name: owner.name, role: "owner", is_current_user: true }], meta: page1(1) };
  }
  if (path === "contact-documents" || path === "labels") return { data: [] };
  if (path === "finance/commissions") return { data: [commission], meta: page1(1), counts: { to_review: 1, issues: 0 } };
  if (path === "finance/reconciliation") {
    return {
      data: query.get("paired") === "true" ? [] : [{ entry: withdrawal, suggestions: [] }],
      meta: page1(1),
      totals: { withdrawal: sum, contribution: sum, paired_count: 0, unpaired_count: 1 },
    };
  }
  return { data: [], meta: page1(0), totals: none, books: [] };
}

const press = (page: Page, name: string | RegExp) =>
  page.getByRole("button", { name }).filter({ visible: true }).first().click();
const book = "?livro=empresa&ano=2026&mes=12";
const unsaved = "Nada foi salvo: você saiu antes de a página terminar de carregar.";
const personalCatalog = (path: string) => path === "finance/books/pessoal/catalog";

type Form = {
  name: string;
  url: string;
  // The request that the form waits for.
  list: (path: string, query: URLSearchParams) => boolean;
  open: (page: Page) => Promise<void>;
  fill?: (sheet: Locator) => Promise<void>;
  edit: (sheet: Locator) => Promise<void>;
};

const forms: Form[] = [
  {
    name: "follow-up",
    url: `/clientes/${contact.id}`,
    list: (path, query) => path === "deals" && query.has("contact_id"),
    open: (page) => press(page, /follow-up/i),
    fill: async (sheet) => {
      await sheet.getByLabel("O que fazer?").fill("Ligar");
      await sheet.getByRole("button", { name: "Amanhã" }).click();
    },
    edit: (sheet) => sheet.getByLabel("O que fazer?").fill("Ligar de novo"),
  },
  {
    name: "transfer",
    url: `/financeiro/lancamentos${book}`,
    list: personalCatalog,
    open: async (page) => {
      await press(page, "Mais ações");
      await press(page, "Transferência entre livros");
    },
    fill: async (sheet) => {
      await sheet.getByLabel("Valor em reais").fill("500,00");
      await sheet.getByLabel("Data", { exact: true }).fill("2026-12-05");
      await sheet.getByRole("button", { name: "Continuar" }).click();
      await expect(sheet.getByRole("button", { name: "Salvar" })).toBeEnabled();
    },
    edit: (sheet) => sheet.getByLabel("Descrição").fill("Outra"),
  },
  {
    name: "expense paid with personal money",
    url: `/financeiro/lancamentos${book}`,
    list: personalCatalog,
    open: async (page) => {
      await press(page, "Mais ações");
      await press(page, "Gasto pago com dinheiro pessoal");
    },
    fill: async (sheet) => {
      await sheet.getByLabel("Categoria do gasto").selectOption({ label: "Marketing" });
      await sheet.getByLabel("Valor em reais").fill("50,00");
      await sheet.getByLabel("Descrição").fill("Placa");
      await sheet.getByLabel("Data", { exact: true }).fill("2026-12-05");
      await sheet.getByRole("button", { name: "Continuar" }).click();
      await sheet.getByLabel("Livro pessoal de onde saiu (opcional)").selectOption("pessoal");
    },
    edit: (sheet) => sheet.getByLabel("Observação (opcional)").fill("Outra"),
  },
  {
    name: "missing side",
    url: `/financeiro/conciliacao${book}`,
    list: personalCatalog,
    open: (page) => press(page, /^Criar o lado que falta de/),
    edit: (sheet) => sheet.getByLabel("Descrição").fill("Outra"),
  },
  {
    name: "commission",
    url: "/financeiro/comissoes",
    list: (path) => path === "finance/books/empresa/catalog",
    open: (page) => press(page, /^Revisar Apartamento/),
    edit: (sheet) => sheet.getByLabel(/^Valor/).first().fill("400,00"),
  },
];

async function openForm(page: Page, form: Form) {
  const list = Promise.withResolvers<void>();
  const reply = Promise.withResolvers<void>();
  const sent: (string | null)[] = [];
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname.replace("/api/", "");
    if (request.method() !== "GET") {
      sent.push(request.postData());
      await reply.promise;
      return route.fulfill({ status: 500, json: { error: { code: "internal", field: null, message: "x" } } });
    }
    if (path === "assistant") return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "x" } } });
    if (form.list(path, url.searchParams)) await list.promise;
    return route.fulfill({ json: answerOf(path, url.searchParams) });
  });
  await page.goto(form.url);
  await form.open(page);
  const sheet = page.getByRole("dialog").filter({ visible: true });
  await form.fill?.(sheet);
  const save = sheet.locator("button[type=submit]");
  await save.click();
  await expect(save).toHaveText("Salvando…");
  expect(sent).toEqual([]);

  const leaveAndReturn = async (whileAway = () => {}) => {
    // The open sheet covers the links of the page.
    await page.evaluate(() => {
      (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push("/configuracoes/perfil");
    });
    await expect(page).toHaveURL(/\/configuracoes\/perfil$/);
    await expect(page.getByRole("dialog").filter({ visible: true })).toHaveCount(0);
    whileAway();
    await page.waitForTimeout(300);
    await page.goBack();
    await expect(page).toHaveURL((url) => url.pathname === form.url.split("?")[0]);
    await expect(sheet).toHaveCount(1);
    await page.waitForTimeout(500);
  };
  // What was typed is still there, and only a new click sends it.
  const saveAgain = async () => {
    const before = sent.length;
    await expect(save).not.toHaveText("Salvando…");
    await save.click();
    await expect.poll(() => sent.length).toBe(before + 1);
  };
  return { sheet, sent, list, reply, leaveAndReturn, saveAgain };
}

for (const form of forms) {
  test.describe(form.name, () => {
    for (const edits of [false, true]) {
      test(`sent once when the list arrives; it fails${edits ? ", a field changes" : ""}, and coming back twice sends nothing`, async ({ page }) => {
        const { sheet, sent, list, reply, leaveAndReturn, saveAgain } = await openForm(page, form);
        reply.resolve();
        list.resolve();
        await expect(sheet.getByRole("alert").first()).toBeVisible();
        if (edits) await form.edit(sheet);
        await leaveAndReturn();
        await leaveAndReturn();
        expect(sent).toHaveLength(1);
        await expect(page.getByText(unsaved)).toHaveCount(0);
        await saveAgain();
      });
    }

    for (const when of ["while away", "after coming back"]) {
      test(`the click still waits: the list arrives ${when}, nothing is sent and a notice says so`, async ({ page }) => {
        const { sent, list, reply, leaveAndReturn, saveAgain } = await openForm(page, form);
        reply.resolve();
        await leaveAndReturn(when === "while away" ? list.resolve : undefined);
        list.resolve();
        await page.waitForTimeout(500);
        expect(sent).toEqual([]);
        const notice = page.getByText(unsaved);
        await expect(notice).toBeVisible();
        await saveAgain();
        await expect(notice).toHaveCount(0);
      });
    }

    test("left again right after a new click: the notice of the second time stays, alone", async ({ page }) => {
      const { sheet, sent, leaveAndReturn } = await openForm(page, form);
      await leaveAndReturn();
      await expect(page.getByText(unsaved)).toBeVisible();
      await sheet.locator("button[type=submit]").evaluate(async (save: HTMLButtonElement) => {
        save.click();
        await new Promise((resolve) => setTimeout(resolve, 100));
        (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push("/configuracoes/perfil");
      });
      await expect(page).toHaveURL(/\/configuracoes\/perfil$/);
      await page.waitForTimeout(1000);
      await expect(page.getByText(unsaved)).toHaveCount(1);
      await expect(page.getByText(unsaved)).toBeVisible();
      expect(sent).toEqual([]);
    });

    test("closing the sheet with a click that waits says nothing", async ({ page }) => {
      const { sheet, sent } = await openForm(page, form);
      await page.keyboard.press("Escape");
      const discard = page.getByRole("button", { name: "Descartar", exact: true });
      await expect(discard.or(page.locator("body:not(:has([role=dialog]))"))).toBeVisible();
      if (await discard.isVisible()) await discard.click();
      await expect(sheet).toHaveCount(0);
      await page.waitForTimeout(500);
      await expect(page.getByText(unsaved)).toHaveCount(0);
      expect(sent).toEqual([]);
    });

    test("still sending when the page is left: coming back does not send again", async ({ page }) => {
      const { sent, list, reply, leaveAndReturn } = await openForm(page, form);
      list.resolve();
      await expect.poll(() => sent.length).toBe(1);
      await leaveAndReturn();
      expect(sent).toHaveLength(1);
      reply.resolve();
      await page.waitForTimeout(500);
      expect(sent).toHaveLength(1);
    });
  });
}

test.describe("the answer to a record of the finance area arrives with the page left behind", () => {
  const commissionForm = forms.find(({ name }) => name === "commission") as Form;
  for (const [status, code] of [[500, "internal"], [409, "conflict"], [200, ""]] as const) {
    test(`${status}: ${status === 200 ? "the sheet is closed" : "the failure has the focus"} on the way back`, async ({ page }) => {
      const { sheet, sent, list, reply } = await openForm(page, commissionForm);
      const answer = Promise.withResolvers<void>();
      const seen = { count: 0 };
      await page.route("**/api/**", async (route) => {
        if (route.request().method() === "GET") return route.fallback();
        seen.count += 1;
        await answer.promise;
        if (status === 200) return route.fulfill({ json: { data: commission } });
        return route.fulfill({ status, json: { error: { code, field: null, message: "x" } } });
      });
      reply.resolve();
      list.resolve();
      await expect.poll(() => seen.count).toBe(1);
      await page.evaluate(() => {
        (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push("/configuracoes/perfil");
      });
      await expect(page).toHaveURL(/\/configuracoes\/perfil$/);
      answer.resolve();
      await expect(page.locator("[data-sonner-toast]")).toHaveCount(1);
      await page.goBack();
      await expect(page).toHaveURL(/comissoes/);
      if (status === 200) await expect(sheet).toHaveCount(0);
      else await expect(sheet.locator("[data-slot=save-failure]")).toBeFocused();
      expect(seen.count).toBe(1);
      expect(sent).toEqual([]);
    });
  }
});
