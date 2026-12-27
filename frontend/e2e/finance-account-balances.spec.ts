import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, owner, test } from "./test";

type Schemas = components["schemas"];

const conta = { id: "conta", name: "Conta com um nome bastante comprido para caber numa tela" };
const poupanca = { id: "poupanca", name: "Poupança" };

const accounts: Schemas["AccountWithBalanceDto"][] = [
  {
    account: conta,
    current: 99_999_999_999,
    changed_before: 2,
    balances: [{ date: "2026-01-10", amount: -99_999_999_999, version: 1 }],
  },
  { account: poupanca, current: null, changed_before: 0, balances: [] },
];

const moves: Schemas["AccountMoveListResponse"] = {
  data: [{ id: "movida", date: "2026-01-12", amount: 30_000, sender: conta, receiver: poupanca }],
  meta: { page: 1, per_page: 20, total: 1 },
};

const check: Schemas["AccountBalanceCheckDto"] = {
  base: accounts[0].balances[0],
  date: "2026-01-31",
  stated: 95_000,
  expected: 100_000,
  difference: -5_000,
  entries_in: 10_000,
  entries_out: 2_000,
  invoices: 3_000,
  moves_in: 0,
  moves_out: 30_000,
  entries: [
    {
      reason: "without_account",
      matches_difference: true,
      is_removed: false,
      entry: {
        id: "aluguel",
        version: 1,
        date: "2026-01-12",
        description: "Aluguel da sala com uma descrição comprida",
        group: "expense",
        category: { id: "gastos", name: "Gastos" },
        payment_method: "pix",
        amount: 5_000,
        status: "settled",
        frequency: "once",
        origin: "manual",
        is_linked: false,
        has_hidden_side: false,
      },
    },
  ],
  entries_total: 1,
};

async function open(page: Page, width: number, colorScheme: "light" | "dark") {
  await page.route("**/api/me", (route) =>
    route.fulfill({ json: { data: { ...owner, account_balances_enabled: true } } }),
  );
  await page.route("**/api/finance/books/empresa/**", (route) => {
    const { pathname } = new URL(route.request().url());
    if (pathname.endsWith("/account-balances")) return route.fulfill({ json: { data: accounts } });
    if (pathname.endsWith("/account-moves")) return route.fulfill({ json: moves });
    if (pathname.endsWith("/balance-check")) return route.fulfill({ json: { data: check } });
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto("/financeiro/ajustes?secao=saldo-das-contas&livro=empresa");
  await expect(page.getByRole("heading", { name: "Saldo das contas" })).toBeVisible();
}

for (const width of [320, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the balances of the accounts have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await open(page, width, colorScheme);
      await expect(page.getByRole("heading", { name: "Entre as suas contas" })).toBeVisible();
      await page.getByRole("button", { name: /^Saldos informados/ }).click();
      await expect(page.getByRole("button", { name: /^Alterar saldo de/ })).toBeVisible();
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Informar saldo de Poupança" }).click();
      await expect(page.getByRole("dialog", { name: "Saldo de Poupança" })).toBeVisible();
      await page.getByRole("button", { name: "Salvar" }).click();
      await expect(page.getByText("Preencha este campo.")).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await expect(page.getByRole("dialog")).toHaveCount(0);

      await page.getByRole("button", { name: "Movimentar entre contas" }).click();
      await expect(page.getByRole("dialog", { name: "Movimentar entre contas" })).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await expect(page.getByRole("dialog")).toHaveCount(0);

      await page.getByRole("button", { name: /^Conferir saldo de/ }).click();
      await page.getByLabel("Saldo no banco no fim do dia, em reais").fill("950,00");
      await page.getByRole("button", { name: "Conferir", exact: true }).click();
      await expect(page.getByText("O banco tem R$ 50,00 a menos que o Imobflix.")).toBeFocused();
      await expect(page.getByRole("link", { name: /^Aluguel da sala/ })).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}
