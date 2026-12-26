import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { centerOf, putAtHeight } from "./double-press";
import { expect, successStatus, test } from "./test";

type Schemas = components["schemas"];

const path = "/financeiro/cartoes";
const view = "?livro=empresa&cartao=azul&fatura=2026-01-05";
const longName = "Cartão com um nome bastante comprido para caber numa tela";

const late: Schemas["InvoiceSummaryDto"] = {
  closing_on: "2026-01-05",
  due_on: "2026-01-12",
  status: "late",
  total: 134_000,
  pending: 134_000,
  pending_count: 2,
  settled: 0,
};

const open: Schemas["InvoiceSummaryDto"] = {
  ...late,
  closing_on: "2199-02-05",
  due_on: "2199-02-12",
  status: "open",
};

const cards: Schemas["CardUsageDto"][] = [
  { id: "azul", name: "Cartão Azul", limit: 800_000, closing_day: 5, due_day: 12, used: 320_000, available: 480_000, invoice: late },
  { id: "longo", name: longName, limit: 99_999_999_999, closing_day: 31, due_day: 30, used: 99_999_999_999, available: -35_000, invoice: open },
];

const entry = (id: string, more: Partial<Schemas["EntryDto"]> = {}): Schemas["EntryDto"] => ({
  id,
  version: 1,
  date: "2025-12-20",
  description: `Compra ${id}`,
  group: "expense",
  category: { id: "marketing", name: "Marketing" },
  payment_method: "credit_card",
  amount: 50_000,
  status: "pending",
  frequency: "once",
  origin: "manual",
  is_linked: false,
  has_hidden_side: false,
  ...more,
});

const entries = [
  entry("um", {
    description: "Anúncio com uma descrição bastante comprida para a linha da fatura (2/12)",
    installment: { number: 2, count: 12 },
    amount: 99_999_999_999,
  }),
  entry("dois"),
  entry("cancelada", { status: "cancelled" }),
];

async function visit(page: Page, search: string, width: number, colorScheme: "light" | "dark" = "light", isPaid = false) {
  const paid: Schemas["InvoiceSummaryDto"] = { ...late, status: "paid", pending: 0, pending_count: 0, settled: late.total };
  const account = { id: "conta", name: "Conta Exemplo" };
  const paidOn = (date: string, total = late.total) => ({ id: "pago", closing_on: late.closing_on, date, account, total, entry_count: 2 });
  let summary = isPaid ? paid : late;
  let payments: Schemas["InvoicePaymentDto"][] = isPaid ? [paidOn("2026-01-11")] : [];
  await page.route("**/api/finance/books/empresa/**", async (route) => {
    const request = route.request();
    const [, resource] = new URL(request.url()).pathname.split("/books/empresa/");
    const answer = (data: unknown) => route.fulfill({ status: successStatus(request), json: { data } });
    if (resource === "cards") return answer(cards);
    if (resource === "catalog") {
      const accounts = [{ id: "conta", name: "Conta Exemplo", version: 1 }];
      return answer({ accounts, cards: [], categories: [], subcategories: [], ids_with_entries: [] });
    }
    if (resource.startsWith("entries/")) {
      return answer({
        current: late,
        previous: { closing_on: "2025-12-05", due_on: "2025-12-12" },
        next: { closing_on: "2026-02-05", due_on: "2026-02-12" },
      });
    }
    if (request.method() === "POST") {
      const { date, total } = request.postDataJSON();
      const payment = paidOn(date, total);
      summary = paid;
      payments = [payment];
      return answer(payment);
    }
    if (request.method() === "DELETE") {
      summary = late;
      payments = [];
      return answer({});
    }
    const closing_on = resource.split("/").at(-1) ?? "";
    return answer({
      card: { id: "azul", name: "Cartão Azul" },
      summary: { ...summary, closing_on, due_on: closing_on.replace("05", "12") },
      previous: { closing_on: "2025-12-05", due_on: "2025-12-12" },
      next: { closing_on: "2026-02-05", due_on: "2026-02-12" },
      entries,
      payments,
    });
  });
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(`${path}${search}`);
}

const heading = (page: Page, month: string) =>
  page.getByRole("heading", { name: `Cartão Azul · Fatura de ${month} de 2026` });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;
    const check = (page: Page) => expectAccessible(page, width);

    test(`cards, invoice and entry have no axe violations at ${at}`, async ({ page }) => {
      await visit(page, "", width, colorScheme);
      await expect(page.getByText("Limite ultrapassado")).toBeVisible();
      await expect(page).toHaveTitle(`Cartões · Financeiro · ${brandName}`);
      await check(page);

      await page.getByRole("link", { name: "Ver faturas de Cartão Azul" }).click();
      await expect(heading(page, "janeiro")).toBeFocused();
      await check(page);

      await page.getByRole("button", { name: "Compra dois" }).click();
      await expect(page.getByRole("button", { name: "Mover para a próxima fatura" })).toBeVisible();
      await check(page);
    });

    test(`payment and undoing have no axe violations at ${at}`, async ({ page }) => {
      await visit(page, view, width, colorScheme);
      await page.getByRole("button", { name: "Registrar pagamento" }).click();
      const sheet = page.getByRole("dialog");
      await sheet.getByLabel("Data do pagamento").fill("");
      await sheet.getByRole("button", { name: "Registrar pagamento" }).click();
      await expect(sheet.getByText("Preencha este campo.")).toBeVisible();
      await check(page);
      await sheet.getByLabel("Data do pagamento").fill("2026-01-11");
      await sheet.getByRole("button", { name: "Registrar pagamento" }).click();
      await expect(page.getByText("Paga em 11/01/2026 pela conta Conta Exemplo.")).toBeVisible();
      await expect(heading(page, "janeiro")).toBeFocused();
      await check(page);

      await page.getByRole("button", { name: "Desfazer pagamento" }).click();
      await expect(page.getByRole("alertdialog", { name: "Desfazer o pagamento?" })).toBeVisible();
      await check(page);
    });
  }
}

test("the keyboard walks the invoices, opens the payment and gets its focus back", async ({ page }) => {
  await visit(page, view, 1280);
  await expect(heading(page, "janeiro")).toBeVisible();
  await expect(heading(page, "janeiro")).not.toBeFocused();
  await page.getByRole("button", { name: "Próxima fatura" }).focus();
  await page.keyboard.press("Enter");
  await expect(heading(page, "fevereiro")).toBeFocused();
  await expect(page).toHaveURL(/fatura=2026-02-05/);
  await page.goBack();
  await expect(heading(page, "janeiro")).toBeFocused();
  const pay = page.getByRole("button", { name: "Registrar pagamento" });
  await pay.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Registrar pagamento da fatura" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(pay).toBeFocused();
  await page.getByRole("link", { name: "Todos os cartões" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
});

test("the title of the cards takes the focus that Safari leaves on the page", async ({ page }) => {
  await visit(page, view, 1280);
  const back = page.getByRole("link", { name: "Todos os cartões" });
  await back.evaluate((link) => link.closest<HTMLElement>("[tabindex]")?.focus());
  await back.dispatchEvent("click");
  await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
});

test("undoing the payment by keyboard returns the button to pay", async ({ page }) => {
  await visit(page, view, 360);
  await page.getByRole("button", { name: "Registrar pagamento" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Registrar pagamento" }).click();
  await page.getByRole("button", { name: "Desfazer pagamento" }).press("Enter");
  await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer pagamento" }).press("Enter");
  await expect(page.getByText("Pagamento desfeito.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Registrar pagamento" })).toBeVisible();
  await expect(heading(page, "janeiro")).toBeFocused();
});

test("two touches where the question opens do not undo the payment at 360px", async ({ page }) => {
  await visit(page, view, 360, "light", true);
  const undone: string[] = [];
  page.on("request", (request) => {
    if (request.method() === "DELETE") undone.push(request.url());
  });
  const undo = page.getByRole("button", { name: "Desfazer pagamento" });
  const question = page.getByRole("alertdialog", { name: "Desfazer o pagamento?" });
  const confirm = question.getByRole("button", { name: "Desfazer pagamento" });
  const cancel = question.getByRole("button", { name: "Cancelar" });
  await undo.click();
  const { y } = await centerOf(confirm);
  await cancel.click();
  await expect(question).toHaveCount(0);
  await putAtHeight(undo, y);

  expect(Math.abs((await centerOf(undo)).y - y)).toBeLessThan(10);
  await undo.dblclick();
  await expect(question).toBeVisible();
  await page.waitForTimeout(300);
  expect(undone).toEqual([]);
  // Never out of the question, nor on the button that confirms. The question itself does nothing with Enter.
  const focused = await question.evaluate((question) => {
    const active = document.activeElement;
    if (active === question) return "the question";
    return `${question.contains(active) ? "" : "outside: "}${active?.tagName} ${active?.textContent?.slice(0, 80)}`;
  });
  expect(["the question", "BUTTON Cancelar"]).toContain(focused);
  await confirm.click();
  await expect(page.getByText("Pagamento desfeito.")).toBeVisible();
  expect(undone).toHaveLength(1);
});

for (const [width, height] of [[320, 44], [360, 44], [1280, 36]]) {
  test(`the action of a notice has ${height}px and fits with a long text at ${width}px`, async ({ page }) => {
    await visit(page, view, width);
    await page.getByRole("button", { name: "Registrar pagamento" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Registrar pagamento" }).click();
    const notice = page.locator("[data-sonner-toast]").filter({ hasText: "Fatura paga" });
    const action = notice.getByRole("button", { name: "Paguei menos" });
    // Not 1: WebKit rounds a whole button to 0.9998.
    await expect(action).toBeInViewport({ ratio: 0.999 });
    await notice.locator("[data-title]").evaluate((title) => {
      title.textContent = "Fatura paga. 128 lançamentos efetivados, e este texto é longo para ocupar mais de uma linha.";
    });
    const [outer, text, button] = await Promise.all(
      [notice, notice.locator("[data-title]"), action].map(async (part) => (await part.boundingBox())!),
    );
    expect(button.height).toBe(height);
    expect(outer.x).toBeGreaterThanOrEqual(0);
    expect(outer.x + outer.width).toBeLessThanOrEqual(width);
    expect(text.x + text.width).toBeLessThanOrEqual(button.x);
    expect(button.x + button.width).toBeLessThanOrEqual(outer.x + outer.width);
    expect(button.y + button.height).toBeLessThanOrEqual(outer.y + outer.height);
  });
}
