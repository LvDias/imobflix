import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import { expectAccessible } from "./axe";
import { expect, financeBooks, owner, test } from "./test";

const gallery = "/financeiro/componentes";

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the finance base has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await open(page, gallery, width, colorScheme);
      await expect(page.getByText("Resultado de Empresa Exemplo")).toBeVisible();
      await expect(page.getByRole("img", { name: /^Receitas e gastos por mês em 2026/ })).toBeVisible();
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Ver em tabela" }).first().click();
      await page.getByRole("button", { name: "Ver em tabela" }).click();
      await expect(page.getByRole("table")).toHaveCount(2);
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Simular falha" }).click();
      await expect(page.getByText("Não foi possível carregar o resumo.")).toBeVisible();
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Mais em Financeiro" }).click();
      await expect(page.getByRole("dialog", { name: "Mais em Financeiro" })).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`the states without a book have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await page.route("**/api/finance/books", (route) => route.fulfill({ json: { data: [] } }));
      await open(page, gallery, width, colorScheme);
      await expect(page.getByRole("link", { name: "Criar livro" })).toBeVisible();
      await expectAccessible(page, width);

      await page.unroute("**/api/finance/books");
      await open(page, `${gallery}?livro=outro`, width, colorScheme);
      await expect(page.getByText("Livro não encontrado")).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("Financeiro is hidden and refused without finance:access", async ({ page }) => {
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: { data: { ...owner, workspace: { id: "conta", role: "assistant", permissions: ["customer:read"] } } },
    }),
  );
  await open(page, "/financeiro", 1280);
  await expect(page.getByText("Você não tem permissão para ver esta página.")).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: "Financeiro" })).toHaveCount(0);
});

test("period and book live in the address, with the keyboard, and the back button undoes them", async ({ page }) => {
  await open(page, `${gallery}?ano=2025&mes=1&categoria=c1`, 1280);
  await expect(page).toHaveTitle(`Componentes · Financeiro · ${brandName}`);
  await expect(page).toHaveURL(/livro=empresa/);

  const previous = page.getByRole("button", { name: "Mês anterior" });
  await previous.focus();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/ano=2024&mes=12/);
  await expect(previous).toBeFocused();
  await expect(page.getByRole("status").filter({ hasText: "Mostrando" })).toHaveText(
    "Mostrando dezembro de 2024, livro Empresa Exemplo.",
  );
  await page.goBack();
  await expect(page).toHaveURL(/ano=2025&mes=1/);
  await expect(page.getByRole("combobox", { name: "Mês" })).toHaveValue("1");

  await page.getByRole("combobox", { name: "Livro" }).selectOption({ label: "Pessoal · Pessoal (PF)" });
  await expect(page).toHaveURL(/livro=pessoal/);
  await expect(page).not.toHaveURL(/categoria/);

  await page.getByRole("link", { name: "Ir para hoje" }).click();
  await expect(page).toHaveURL(new RegExp(`${gallery}\\?livro=pessoal$`));
  await expect(page.getByRole("link", { name: "Ir para hoje" })).toHaveCount(0);
  await expect(page.getByRole("combobox", { name: "Mês" })).toBeFocused();
});

test("opening today in another tab leaves this one, and its focus, as they were", async ({ page }) => {
  await open(page, `${gallery}?livro=empresa&ano=2025&mes=1`, 1280);
  const opened = page.context().waitForEvent("page");
  await page.getByRole("link", { name: "Ir para hoje" }).click({ modifiers: ["ControlOrMeta"] });
  await opened;
  await expect(page.getByRole("combobox", { name: "Mês" })).not.toBeFocused();
  await expect(page).toHaveURL(/livro=empresa&ano=2025&mes=1$/);
});

test("going to today right after another book is chosen keeps that book", async ({ page }) => {
  await open(page, `${gallery}?livro=empresa&ano=2025&mes=1&categoria=c1`, 1280);
  const book = page.getByRole("combobox", { name: "Livro" });
  const today = page.getByRole("link", { name: "Ir para hoje" });
  await expect(book).toHaveValue("empresa");
  const link = await today.elementHandle();
  await book.evaluate(async (select: HTMLSelectElement, link) => {
    select.value = "pessoal";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    while (!location.search.includes("livro=pessoal")) await new Promise((resolve) => setTimeout(resolve));
    (link as HTMLElement).click();
  }, link);
  await expect(page).toHaveURL(new RegExp(`${gallery}\\?livro=pessoal$`));
  await expect(book).toHaveValue("pessoal");
  await page.goBack();
  await expect(page).toHaveURL(/livro=pessoal&ano=2025&mes=1$/);
});

test("navigation shows the counts and gives back the focus of Mais", async ({ page }) => {
  const [company, personal] = financeBooks.map(({ id, name }) => ({ id, name }));
  await page.route("**/api/finance/charge-notices?*", (route) =>
    route.fulfill({
      json: {
        data: [],
        meta: { page: 1, per_page: 5, total: 4 },
        books: [
          { book: company, count: 3 },
          { book: personal, count: 1 },
        ],
      },
    }),
  );
  await page.route("**/api/finance/commissions?*", (route) =>
    route.fulfill({
      json: { data: [], meta: { page: 1, per_page: 1, total: 0 }, counts: { to_review: 0, issues: 1 } },
    }),
  );
  await open(page, gallery, 360);
  const nav = page.getByRole("navigation", { name: "Financeiro" });
  await expect(nav.getByRole("link")).toHaveText(["Resumo", "Lançamentos", /^Cobranças \(3\)/]);
  await expect(nav.getByRole("link", { name: /^Cobranças ?, 3 para ver$/ })).toHaveAttribute("href", /livro=empresa/);
  for (const item of await nav.getByRole("link").all()) expect((await item.boundingBox())?.height).toBe(44);

  const more = nav.getByRole("button", { name: "Mais em Financeiro" });
  await more.focus();
  await page.keyboard.press("Enter");
  const sheet = page.getByRole("dialog", { name: "Mais em Financeiro" });
  await expect(sheet.getByRole("link")).toHaveCount(9);
  await expect(sheet.getByRole("link", { name: /^Comissões ?, 1 para ver$/ })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(more).toBeFocused();

  await page.setViewportSize({ width: 320, height: 800 });
  await expect.poll(() => nav.evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(true);

  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(nav.getByRole("link")).toHaveCount(6);
  await expect(
    page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: /^Financeiro ?, 4 para ver$/ }),
  ).toBeVisible();
});

test("the chart gives its numbers to the keyboard and to the pointer", async ({ page }) => {
  await open(page, gallery, 1280);
  const chart = page.getByRole("img", { name: /^Receitas e gastos/ });
  await chart.focus();
  await expect(chart).toHaveCSS("outline-style", "solid");
  await page.keyboard.press("ArrowRight");
  await expect(page.getByText("Fevereiro de 2026")).toBeVisible();
  await expect(page.getByText("Total: R$ 8.950,00")).toBeVisible();

  const line = page.getByRole("img", { name: /^Saldo acumulado/ });
  await line.hover();
  await expect(page.getByText(/^Efetivado: /).first()).toBeVisible();
});
