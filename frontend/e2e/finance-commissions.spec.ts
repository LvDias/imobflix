import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];
type Commission = Schemas["CommissionDto"];

const path = "/financeiro/comissoes";
const most = 99_999_999_999;
const longBook = "Imobiliária com um nome bastante comprido para caber";
const id = (number: number) => `0193e0a0-0000-7000-8000-${String(number).padStart(12, "0")}`;

const commission = (number: number, more: Partial<Commission> = {}): Commission => ({
  id: id(number),
  version: 1,
  status: "to_review",
  deal: {
    can_open: true,
    id: id(number + 100),
    property_title: `Apartamento ${number} com vista para o parque e três vagas`,
    buyer_name: "Cliente Exemplo de Nome Bastante Comprido",
  },
  closed_on: "2026-12-20",
  sale_value: most,
  fee: most,
  fee_percentage: "2.5714",
  entries: { settled_count: 1, pending_count: 2, received: most, pending: most },
  has_other_issue: false,
  ...more,
});
const inBook = { amount: most, book: { id: "empresa", name: longBook } };

const partner: Schemas["CommissionPartnerDto"] = {
  name: "Corretora Parceira Exemplo de Nome Bastante Comprido",
  creci: "12.345-F",
  creci_state: "GO",
  percentage: "50.0000",
  share: 50_000_000_000,
  own: 49_999_999_999,
  status: "pending",
  date: "2026-12-30",
  category: id(91),
};
const passedOn: typeof partner = { ...partner, status: "settled" };

const inTwoParts = { settled_count: 0, pending_count: 2, received: 0, pending: most };
const lists: Record<string, Commission[]> = {
  to_review: [commission(1, { has_other_issue: true }), commission(2, { deal: { id: id(102), can_open: true } })],
  issues: [
    commission(3, { ...inBook, status: "issue", issue_reason: "received" }),
    commission(4, { ...inBook, status: "issue", issue_reason: "transfer" }),
    commission(9, { ...inBook, status: "issue", issue_reason: "passed_on", partner: passedOn }),
  ],
  confirmed: [
    commission(5, { ...inBook, status: "confirmed" }),
    commission(6, { ...inBook, status: "resolved", resolved_on: "2026-12-21" }),
    commission(10, { ...inBook, status: "confirmed", partner }),
    commission(11, { ...inBook, status: "confirmed", partner: passedOn }),
  ],
  closed: [
    commission(7, { status: "discarded", reviewed_on: "2026-12-21" }),
    commission(8, { ...inBook, status: "reopened", reopened_on: "2026-12-21" }),
    commission(12, { ...inBook, status: "reopened", reopened_on: "2026-12-21", partner: { ...partner, status: "cancelled" } }),
  ],
};

async function visit(
  page: Page,
  { search = "", width = 1280, height = 800, colorScheme = "light" as "light" | "dark", empty = false } = {},
) {
  await page.route("**/api/finance/books/*/catalog", (route) =>
    route.fulfill({
      json: {
        data: {
          accounts: [{ id: id(80), name: "Conta Exemplo", version: 1 }],
          cards: [],
          categories: [
            { id: id(90), name: "Vendas diretas", group: "income", version: 1 },
            { id: id(91), name: "Pessoas", group: "expense", version: 1 },
          ],
          subcategories: [],
          ids_with_entries: [],
        } satisfies Schemas["CatalogDto"],
      },
    }),
  );
  await page.route("**/api/finance/commissions?*", (route) => {
    const data = empty ? [] : lists[new URL(route.request().url()).searchParams.get("view") ?? ""];
    return route.fulfill({
      json: {
        data,
        meta: { page: 1, per_page: 20, total: data.length },
        counts: empty ? { to_review: 0, issues: 0 } : { to_review: 2, issues: 3 },
      } satisfies Schemas["CommissionListResponse"],
    });
  });
  await page.setViewportSize({ width, height });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(`${path}${search}`);
  await expect(page.locator("h1", { hasText: "Comissões" })).toBeVisible();
  await expect(page).toHaveTitle(`Comissões · Financeiro · ${brandName}`);
}

const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name });
const sheetOf = (page: Page) => page.getByRole("dialog", { name: "Revisar comissão" });

async function openReview(page: Page, times: string) {
  await button(page, /^Revisar Apartamento 1/).click();
  await expect(sheetOf(page).getByLabel("Categoria")).toHaveValue(id(90));
  await sheetOf(page).getByLabel("Receber em").fill(times);
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the lists have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      for (const [slug, text] of [
        ["a-revisar", /^Este negócio foi reaberto, e a comissão de antes/],
        ["pendencias", "Negócio reaberto com parcela ligada a uma transferência"],
        ["confirmadas", "Negócio reaberto. Pendência resolvida em 21/12/2026."],
        ["encerradas", "Descartada em 21/12/2026."],
      ]) {
        await visit(page, { search: `?ver=${slug}`, width, colorScheme });
        await expect(page.getByText(text)).toBeVisible();
        await expectAccessible(page, width);
      }
      await visit(page, { width, colorScheme, empty: true });
      await expect(page.getByText("Nenhuma comissão para revisar")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`the review has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await visit(page, { width, colorScheme });
      await openReview(page, "3");
      await expect(sheetOf(page).getByRole("group", { name: "Parcela 3" })).toBeVisible();
      await expectAccessible(page, width);
      const second = sheetOf(page).getByRole("group", { name: "Parcela 2" });
      await second.getByLabel("Valor em reais").fill("");
      await button(page, "Confirmar comissão").click();
      await expect(second.getByText("Preencha este campo.")).toBeVisible();
      await expectAccessible(page, width);
      await second.getByLabel("Valor em reais").fill("1,00");
      await button(page, "Confirmar comissão").click();
      await expect(page.getByRole("alertdialog", { name: "Confirmar com diferença?" })).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

for (const width of [320, 360, 768, 1024, 1280]) {
  test(`the largest amounts fit with room at ${width}px`, async ({ page }) => {
    for (const slug of ["a-revisar", "pendencias", "confirmadas", "encerradas"]) {
      await visit(page, { search: `?ver=${slug}`, width });
      await expect(page.getByText(/999\.999\.999,99/).first()).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      const hidden = await page.evaluate(() =>
        [...document.querySelectorAll("main [data-slot=table-container], main li")].map((box) => box.scrollWidth - box.clientWidth),
      );
      expect(Math.max(...hidden)).toBeLessThanOrEqual(0);
    }

    await visit(page, { width });
    await openReview(page, "2");
    const amount = sheetOf(page).getByRole("group", { name: "Parcela 2" }).getByLabel("Valor em reais");
    await amount.fill("999.999.999,99");
    const room = await amount.evaluate((input: HTMLInputElement) => {
      const style = getComputedStyle(input);
      const context = document.createElement("canvas").getContext("2d") as CanvasRenderingContext2D;
      context.font = `${style.fontSize} ${style.fontFamily}`;
      const edges = [style.paddingLeft, style.paddingRight, style.borderLeftWidth, style.borderRightWidth];
      const inside = edges.reduce((width, edge) => width - parseFloat(edge), input.offsetWidth);
      return inside / context.measureText(input.value).width;
    });
    expect(room).toBeGreaterThan(1.1);
    const sideways = await sheetOf(page).evaluate((sheet) =>
      [sheet, ...sheet.querySelectorAll("*")]
        .filter((box) => ["auto", "scroll"].includes(getComputedStyle(box).overflowX))
        .map((box) => box.scrollWidth - box.clientWidth),
    );
    expect(Math.max(...sideways)).toBeLessThanOrEqual(0);
  });
}

test("confirms in parts with the keyboard and gives the focus back to the list", async ({ page }) => {
  await visit(page);
  const bodies: Schemas["ConfirmCommissionBody"][] = [];
  let confirmed = false;
  await page.route("**/api/finance/commissions?*", (route) => {
    const data = confirmed ? lists.to_review.slice(1) : lists.to_review;
    return route.fulfill({
      json: { data, meta: { page: 1, per_page: 20, total: data.length }, counts: { to_review: data.length, issues: 0 } },
    });
  });
  await page.route("**/api/finance/commissions/*/confirmation", (route) => {
    bodies.push(route.request().postDataJSON());
    confirmed = true;
    return route.fulfill({ json: { data: commission(1, { ...inBook, status: "confirmed", entries: inTwoParts }) } });
  });
  await openReview(page, "2");
  await sheetOf(page).getByLabel("Receber em").press("Enter");
  await expect(page.getByText("Comissão confirmada.")).toBeVisible();
  await expect(sheetOf(page)).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 2, name: "A revisar" })).toBeFocused();
  expect(bodies).toHaveLength(1);
  expect(bodies[0].parts?.map(({ amount }) => amount)).toEqual([50_000_000_000, 49_999_999_999]);
  await page.getByRole("button", { name: "Ver lançamentos" }).click();
  await expect(page).toHaveURL(new RegExp(`/financeiro/lancamentos\\?livro=empresa&comissao=${id(1)}`));
});

for (const width of [320, 360, 1280]) {
  test(`asks whether the money is already in the book, and keeps the form on the way back at ${width}px`, async ({ page }) => {
    await visit(page, { width });
    let income: Schemas["EntryDto"] = {
      id: id(70),
      version: 1,
      date: "2026-12-10",
      description: `Pix ${"inventado".repeat(8)}`,
      group: "income",
      category: { id: id(90), name: "Vendas diretas" },
      payment_method: "pix",
      amount: most,
      status: "settled",
      frequency: "once",
      origin: "manual",
      is_linked: false,
      has_hidden_side: false,
    };
    await page.route(/\/api\/finance\/books\/empresa\/entries(\/.*)?(\?.*)?$/, (route) => {
      if (route.request().method() === "PUT") {
        const { status } = route.request().postDataJSON() as Schemas["UpdateEntryBody"];
        income = { ...income, status, version: income.version + 1 };
        return route.fulfill({ json: { data: income } });
      }
      const totals = { income: 0, expense: 0, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 };
      return route.fulfill({ json: { data: [income], meta: { page: 1, per_page: 20, total: 1 }, totals } });
    });
    const bodies: Schemas["ConfirmCommissionBody"][] = [];
    await page.route("**/api/finance/commissions/*/confirmation", (route) => {
      bodies.push(route.request().postDataJSON());
      if (bodies.length > 1) return route.fulfill({ json: { data: commission(1, { ...inBook, status: "confirmed", entries: inTwoParts }) } });
      const { amount, date, description, status } = income;
      const similar_income = { id: income.id, amount, date, description, status, count: 2 };
      return route.fulfill({
        status: 409,
        json: { error: { code: "similar_income", message: "Já existe uma receita deste valor.", field: null, similar_income } },
      });
    });
    await openReview(page, "2");
    await button(page, "Confirmar comissão").click();
    const question = sheetOf(page).getByRole("group", { name: "Este dinheiro já está no livro?" });
    await expect(question).toBeFocused();
    await expect(question).toContainText("já tem 2 receitas parecidas");
    await expectAccessible(page, width);
    expect(await question.evaluate((box) => box.scrollWidth - box.clientWidth)).toBeLessThanOrEqual(0);

    await question.getByRole("button", { name: "É esta comissão" }).click();
    const steps = sheetOf(page).getByRole("group", { name: "Para não contar duas vezes" });
    await expect(steps).toBeFocused();
    await expectAccessible(page, width);
    await steps.getByRole("link", { name: "Ver receitas do mês" }).click();
    await expect(page).toHaveURL(/lancamentos\?livro=empresa&ano=2026&mes=12&grupo=receita/);
    await button(page, income.description).click();
    const form = page.getByRole("dialog", { name: "Editar lançamento" });
    await form.getByRole("radio", { name: "Cancelado" }).click();
    await form.getByRole("button", { name: "Salvar", exact: true }).click();
    await expect(form).toHaveCount(0);
    expect(income.status).toBe("cancelled");
    await page.goBack();
    await expect(steps).toBeFocused();
    await expect(sheetOf(page).getByLabel("Receber em")).toHaveValue("2");
    await sheetOf(page).getByLabel("Data da 1ª parcela").fill("2026-12-10");
    await button(page, "Confirmar comissão").click();
    await expect(page.getByText("Comissão confirmada.")).toBeVisible();
    expect(bodies).toHaveLength(2);
    expect(bodies[1].parts?.[0].date).toBe("2026-12-10");
    expect(bodies[1]).not.toHaveProperty("similar_income_id");
  });
}

for (const width of [360, 1280]) {
  test(`divides with a partner, passes it on and undoes it with the keyboard at ${width}px`, async ({ page }) => {
    await visit(page, { search: "?ver=confirmadas", width });
    let current = commission(5, { ...inBook, status: "confirmed" });
    const sent: unknown[] = [];
    await page.route("**/api/finance/commissions?*", (route) =>
      route.fulfill({
        json: { data: [current], meta: { page: 1, per_page: 20, total: 1 }, counts: { to_review: 0, issues: 0 } },
      }),
    );
    await page.route(/\/api\/finance\/commissions\/[^/]+\/partner(\/settlement)?(\?.*)?$/, (route) => {
      const request = route.request();
      const body = request.postDataJSON() as { date: string } | null;
      const settles = request.url().includes("settlement");
      sent.push([request.method(), body]);
      const status = settles && request.method() === "POST" ? "settled" : "pending";
      const share = { share: 400_000, own: most - 400_000, percentage: null };
      current = { ...current, version: current.version + 1, partner: { ...partner, ...share, status, date: body?.date ?? partner.date } };
      return route.fulfill({ json: { data: current } });
    });

    await button(page, /^Dividir com parceiro: Apartamento 5/).press("Enter");
    const sheet = page.getByRole("dialog", { name: "Dividir com parceiro" });
    await expect(sheet.getByLabel("Categoria do gasto")).toHaveValue(id(91));
    await expectAccessible(page, width);
    await sheet.getByLabel("Nome do parceiro").press("Enter");
    await expect(sheet.getByText("Preencha este campo.").first()).toBeVisible();
    await expectAccessible(page, width);
    await sheet.getByLabel("Nome do parceiro").focus();
    await page.keyboard.type("Corretora Exemplo");
    await page.keyboard.press("Tab");
    await page.keyboard.type("12345");
    await page.keyboard.press("Tab");
    await page.keyboard.type("GO");
    await expect(sheet.getByLabel("Estado do CRECI")).toHaveValue("GO");
    await page.keyboard.press("Tab");
    await expect(sheet.getByRole("button", { name: "Continuar" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(sheet.getByRole("heading", { level: 3, name: "A parte do parceiro" })).toBeFocused();
    await expect(sheet.getByRole("button", { name: "Salvar parceiro" })).toBeEnabled();
    await expectAccessible(page, width);
    await page.keyboard.press("Tab");
    await expect(sheet.getByRole("radio", { name: "Porcentagem" })).toBeFocused();
    await page.keyboard.press("ArrowRight");
    await expect(sheet.getByRole("radio", { name: "Valor em reais" })).toBeChecked();
    await page.keyboard.press("Tab");
    await expect(sheet.getByLabel("Parte do parceiro em reais")).toBeFocused();
    await page.keyboard.type("4.000,00");
    await expect(sheet.getByText("999.995.999,99")).toBeVisible();
    await page.keyboard.press("Enter");
    await expect(page.getByText("Parte do parceiro registrada.")).toBeVisible();
    expect(sent[0]).toMatchObject(["PUT", { version: 1, creci: "12345", creci_state: "GO", amount: 400_000, category: id(91) }]);
    await expect(button(page, /^Mudar parceiro/)).toBeFocused();
    await expectAccessible(page, width);

    await button(page, /^Marcar como repassado: /).press("Enter");
    const passing = page.getByRole("dialog", { name: "Marcar como repassado" });
    await passing.getByLabel("Conta (opcional)").selectOption(id(80));
    await expectAccessible(page, width);
    await passing.getByRole("button", { name: "Marcar como repassado" }).press("Enter");
    await expect(page.getByText(/^Repassado em /)).toBeVisible();
    expect(sent[1]).toMatchObject(["POST", { version: 2, account: id(80) }]);
    await expect(page.getByRole("heading", { level: 2, name: "Confirmadas" })).toBeFocused();

    await button(page, /^Desfazer repasse de /).press("Enter");
    const question = page.getByRole("alertdialog", { name: "Desfazer o repasse?" });
    await expect(question).toBeVisible();
    await expectAccessible(page, width);
    await question.getByRole("button", { name: "Desfazer repasse" }).press("Enter");
    await expect(page.getByText(/^A repassar, previsto para /)).toBeVisible();
    await expect(page.locator("main li, main tr").filter({ hasText: "A repassar" })).toBeFocused();
    expect(sent).toHaveLength(3);
  });
}

test("the back button of the browser returns to the last list", async ({ page }) => {
  await visit(page);
  await page.getByRole("navigation", { name: "Comissões" }).getByRole("link", { name: "Encerradas" }).click();
  await expect(page.getByText("Descartada em 21/12/2026.")).toBeVisible();
  await expect(page).toHaveURL(/ver=encerradas/);
  await page.goBack();
  await expect(page.getByText("Ficam fora de todos os totais até você confirmar.")).toBeVisible();
});

for (const width of [320, 1280]) {
  test(`the owner creates the book from the commissions and is back to review them at ${width} px`, async ({ page }) => {
    const books: Schemas["BookDto"][] = [];
    await page.route("**/api/finance/starting-categories?*", (route) =>
      route.fulfill({ json: { data: [{ name: "Vendas diretas", group: "income" }] } }),
    );
    await page.route("**/api/finance/books", (route) => {
      if (route.request().method() === "GET") return route.fulfill({ json: { data: books } });
      const { name, kind } = route.request().postDataJSON() as Schemas["RegisterBookBody"];
      books.push({ id: "novo", name, kind, version: 1, member_ids: [] });
      return route.fulfill({ status: 201, json: { data: books[0] } });
    });
    await visit(page, { width });
    await page.getByRole("link", { name: "Criar livro" }).click();
    const sheet = page.getByRole("dialog", { name: "Criar livro" });
    await expect(sheet.getByRole("radio", { name: "Empresa (PJ)" })).toBeChecked();
    await expect(sheet.getByLabel("Nome do livro")).toHaveValue("Empresa");
    await expectAccessible(page, width);
    await sheet.getByRole("button", { name: "Criar livro" }).click();
    await expect(page).toHaveURL(/\/financeiro\/comissoes\?livro=novo$/);
    await expect(button(page, /^Revisar/).first()).toBeVisible();
    await expect(page.getByText(/^As comissões entram num livro/).filter({ visible: true })).toHaveCount(0);
    await expectAccessible(page, width);
  });
}

test("without a company book the owner creates one, and the others ask for access", async ({ page }) => {
  await page.route("**/api/finance/books", (route) => route.fulfill({ json: { data: [] } }));
  await visit(page, { width: 360 });
  await expect(page.getByText(/^As comissões entram num livro do tipo Empresa \(PJ\)/)).toBeVisible();
  await expect(button(page, /^Revisar/)).toHaveCount(0);
  await expectAccessible(page, 360);

  await page.route("**/api/finance/books", (route) =>
    route.fulfill({ json: { data: [{ id: "pessoal", name: "Pessoal", kind: "personal", version: 1, member_ids: null }] } }),
  );
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: { data: { ...owner, workspace: { id: "conta", role: "financial", permissions: ["finance:access"] } } },
    }),
  );
  await visit(page, { width: 360 });
  await expect(page.getByText("Fale com o titular da conta.")).toBeVisible();
  await expectAccessible(page, 360);
});
