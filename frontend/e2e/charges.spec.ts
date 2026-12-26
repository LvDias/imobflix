import type { Page } from "@playwright/test";
import { brandName } from "../lib/brand";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { clickLeavingTheField } from "./click-leaving-the-field";
import { centerOf, putAtHeight } from "./double-press";
import { expectInReach, expectNothingLost, largeText } from "./large-text";
import { expect, financeBooks, owner, test } from "./test";

type Schemas = components["schemas"];
type Charge = Schemas["ChargeDto"];

const path = "/financeiro/avisos";
const longName = "Mensalidade do sistema de gestão com um nome bastante comprido";

const charge = (id: string, name: string, changes: Partial<Charge> = {}): Charge => ({
  id,
  book_id: "empresa",
  version: 1,
  name,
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
  external_reference: null,
  ...changes,
});

const late = { status: "late", late_count: 3, late_total: 45_000, next_due_date: "2026-10-10" } as const;

const charges = [
  charge("aluguel", "Aluguel", late),
  charge("sistema", longName, { ...late, amount: 99_999_999_999, late_count: 1, late_total: 99_999_999_999, notify: false }),
  charge("internet", "Internet", { status: "due", next_due_date: "2026-12-22" }),
  charge("anuidade", "Anuidade do CRECI", { frequency: "yearly", month: 1, responsible: null }),
  charge("antiga", "Sala antiga", { ...late, is_active: false }),
  charge("site", "Site antigo", { ...late, status: "ended", ended_on: "2026-12-20", next_due_date: null }),
];

const payments: Schemas["ChargePaymentDto"][] = [
  { id: "p2", due_date: "2026-09-10", date: "2026-09-09", amount: 15_000, entry_id: "e2", entry_status: "settled" },
  { id: "p1", due_date: "2026-08-10", date: "2026-08-10", amount: 15_000, entry_id: "e1", entry_status: "settled" },
];

const catalog: Schemas["CatalogDto"] = {
  accounts: [],
  cards: [{ id: "azul", name: "Cartão Azul", limit: 500_000, closing_day: 5, due_day: 12, version: 1 }],
  categories: [{ id: "escritorio", name: "Escritório", group: "expense", version: 1 }],
  subcategories: [],
  ids_with_entries: [],
};

async function open(
  page: Page,
  address: string,
  width: number,
  colorScheme: "light" | "dark" = "light",
  listed: Charge[] = charges,
) {
  const [company, personal] = financeBooks.map(({ id, name }) => ({ id, name }));
  let shown = listed;
  await page.clock.setFixedTime(new Date("2026-12-22T15:00:00Z"));
  await page.route("**/api/finance/books/empresa/**", (route) => {
    const request = route.request();
    const [, resource] = new URL(request.url()).pathname.split("/books/empresa/");
    if (resource === "catalog") return route.fulfill({ json: { data: catalog } });
    if (resource === "charges") {
      return route.fulfill({
        json: {
          data: shown,
          totals: { late: { charges: 2, amount: 100_000_044_999 }, late_deactivated: { charges: 1, amount: 45_000 } },
          responsibles: [{ id: "ana", name: "Ana Exemplo", is_current_user: true }],
        } satisfies Schemas["ChargeListResponse"],
      });
    }
    if (request.method() === "POST") {
      shown = shown.map((one) => (one.id === "aluguel" ? charge("aluguel", "Aluguel") : one));
      return route.fulfill({ status: 201, json: { data: charge("aluguel", "Aluguel") } });
    }
    return route.fulfill({ json: { data: listed[0], payments } });
  });
  await page.route("**/api/finance/charge-notices?*", (route) =>
    route.fulfill({
      json: {
        data: shown
          .filter(({ status, is_active }) => is_active && (status === "late" || status === "due"))
          .map((one) => ({ book: company, charge: one })),
        meta: { page: 1, per_page: 5, total: 7 },
        books: [
          { book: company, count: 7 },
          { book: personal, count: 0 },
        ],
      } satisfies Schemas["ChargeNoticeListResponse"],
    }),
  );
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(address);
  await expect(page.locator("h1")).toBeVisible();
}

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}px ${colorScheme}`;

    test(`the charges have no axe violations at ${at}`, async ({ page }) => {
      await open(page, path, width, colorScheme);
      await expect(page).toHaveTitle(`Cobranças · Financeiro · ${brandName}`);
      await expect(page.getByRole("heading", { name: "Atrasado (2)" })).toBeVisible();
      await button(page, "Mostrar encerradas (1)").click();
      await expect(page.getByText("Encerrada em 20/12/2026 · R$ 450,00 em atraso")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`the sheets of a charge have no axe violations at ${at}`, async ({ page }) => {
      await open(page, path, width, colorScheme);
      await button(page, "Nova cobrança").click();
      const sheet = page.getByRole("dialog", { name: "Nova cobrança" });
      await sheet.getByRole("radio", { name: "Anual" }).check();
      await sheet.getByRole("button", { name: /^Mais detalhes/ }).click();
      await sheet.getByLabel("Forma").selectOption({ label: "Cartão de crédito" });
      await sheet.getByLabel("Dia do vencimento").fill("30");
      await sheet.getByLabel("Dia do aviso").fill("31");
      await sheet.getByLabel("Dia do aviso").press("Enter");
      await expect(sheet.getByText("Preencha este campo.").first()).toBeVisible();
      await expectAccessible(page, width);
      await page.keyboard.press("Escape");
      await button(page, "Descartar").click();

      await button(page, "Aluguel").click();
      const saved = page.getByRole("dialog", { name: "Aluguel" });
      await expect(saved.getByText("Vencimento de 10/09/2026", { exact: true })).toBeVisible();
      await expect(saved.getByText("Próximo vencimento: 10/10/2026", { exact: true })).toBeVisible();
      await expectAccessible(page, width);
      await saved.getByRole("button", { name: /^Pagamentos anteriores/ }).click();
      await saved.getByRole("button", { name: /^Dados da cobrança/ }).click();
      await expect(saved.getByLabel("Pago até (opcional)")).toBeVisible();
      await expectAccessible(page, width);
      await button(page, "Encerrar").click();
      await expect(page.getByRole("alertdialog", { name: "Encerrar a cobrança?" })).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("alertdialog").getByRole("button", { name: "Cancelar" }).click();
      await expect(button(page, "Encerrar")).toBeFocused();
      await page.keyboard.press("Escape");
      await expect(page.getByRole("dialog")).toHaveCount(0);

      await button(page, "Registrar pagamento de Aluguel").click();
      await expect(page.getByText("É o mais antigo em aberto.")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`the empty page and the block of Início have no axe violations at ${at}`, async ({ page }) => {
      await open(page, path, width, colorScheme, []);
      await expect(page.getByText("Nenhuma cobrança cadastrada")).toBeVisible();
      await expectAccessible(page, width);
      await page.unrouteAll();
      await open(page, "/", width, colorScheme);
      const block = page.getByRole("region", { name: "Cobranças a vencer (7)" });
      await expect(block.getByRole("listitem")).toHaveCount(3);
      await expectAccessible(page, width);
    });
  }
}

for (const width of [768, 1024, 1280]) {
  test(`every charge fits and can be paid without scrolling sideways at ${width}px`, async ({ page }) => {
    await open(page, path, width);
    const pay = button(page, `Registrar pagamento de ${longName}`);
    await pay.scrollIntoViewIfNeeded();
    await expect(pay).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole("table")).toHaveCount(width === 1280 ? 4 : 0);
    const cut = await page.locator("main :is(td, th, li, [data-slot=table-container])").evaluateAll((elements) =>
      elements.filter((element) => element.scrollWidth > element.clientWidth).map((element) => element.textContent),
    );
    expect(cut).toEqual([]);
  });
}

test("the lists keep every button in reach at 320 px with large text", async ({ page }) => {
  await largeText(page);
  await open(page, path, 320);
  await expectNothingLost(page);
  await expectInReach(page.getByRole("link", { name: /^Ver gastos aguardando de / }));
  await expectInReach(button(page, "Registrar pagamento de Anuidade do CRECI"));
  await expect(button(page, "Registrar pagamento de Sala antiga")).toHaveCount(0);
});

test("Início is not left with only its title for who has no book", async ({ page }) => {
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: { data: { ...owner, workspace: { ...owner.workspace, permissions: ["finance:access"] } } },
    }),
  );
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/");
  await expect(page.getByText("Nada para mostrar no Início agora.")).toBeVisible();
  await expectAccessible(page, 360);
});

test("a payment by keyboard keeps the focus in the page", async ({ page }) => {
  await open(page, path, 360);
  const pay = button(page, "Registrar pagamento de Aluguel");
  await pay.focus();
  await page.keyboard.press("Enter");
  const sheet = page.getByRole("dialog", { name: "Registrar pagamento de Aluguel" });
  await expect(sheet).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(pay).toBeFocused();
  await page.keyboard.press("Enter");
  await sheet.getByLabel("Valor pago em reais").press("Enter");
  await expect(page.getByText("Pagamento registrado. Próximo vencimento: 10/01/2027.")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Resumo" })).toBeFocused();
});

test("a double click does not pay with the sheet that comes in under it at 1280px", async ({ page }) => {
  await open(page, path, 1280);
  const paid: string[] = [];
  page.on("request", (request) => {
    if (request.method() === "POST") paid.push(request.url());
  });
  const pay = button(page, "Registrar pagamento de Anuidade do CRECI");
  const sheet = page.getByRole("dialog", { name: "Registrar pagamento de Anuidade do CRECI" });
  const save = sheet.getByRole("button", { name: "Registrar pagamento" });
  await pay.click();
  const { y } = await centerOf(save);
  await page.keyboard.press("Escape");
  await expect(sheet).toHaveCount(0);
  await putAtHeight(pay, y);
  await page.emulateMedia({ reducedMotion: "no-preference" });

  // The movement of the sheet, one moment at a time: the second press comes when Salvar is where the first one was.
  const second = await pay.evaluateHandle((pay) => ({
    wasUnder: new Promise<boolean>((done) => {
      const place = pay.getBoundingClientRect();
      const [x, y] = [place.left + place.width / 2, place.top + place.height / 2];
      const press = () => {
        const sheet = document.querySelector<HTMLElement>("[role=dialog]");
        const save = sheet?.querySelector<HTMLButtonElement>("[type=submit]");
        const movement = sheet?.getAnimations()[0];
        if (!save || !movement) return void requestAnimationFrame(press);
        movement.pause();
        for (let time = 100; time < 500; time += 10) {
          movement.currentTime = time;
          const { left, right, top, bottom } = save.getBoundingClientRect();
          if (x <= left || x >= right || y <= top || y >= bottom) continue;
          save.click();
          movement.play();
          return done(true);
        }
        movement.play();
        done(false);
      };
      pay.addEventListener("click", press, { once: true });
    }),
  }));
  await pay.click();
  expect(await second.evaluate(({ wasUnder }) => wasUnder)).toBe(true);
  await page.waitForTimeout(300);
  expect(paid).toEqual([]);
  await save.click();
  await expect(sheet).toHaveCount(0);
  expect(paid).toHaveLength(1);
});

test("by keyboard, the payment that the statement already has leads to “Pago até”", async ({ page }) => {
  await open(page, path, 360);
  const saved: unknown[] = [];
  const paid: string[] = [];
  await page.route("**/api/finance/books/empresa/charges/aluguel**", (route) => {
    const request = route.request();
    if (request.method() === "POST") paid.push(request.url());
    if (request.method() !== "PUT") return route.fallback();
    saved.push(request.postDataJSON());
    return route.fulfill({ json: { data: charge("aluguel", "Aluguel", { ...late, next_due_date: "2026-11-10" }) } });
  });
  const pay = button(page, "Registrar pagamento de Aluguel");
  await pay.press("Enter");
  await button(page, "Mudar “Pago até”").press("Enter");
  const sheet = page.getByRole("dialog", { name: "Aluguel" });
  const paidUntil = sheet.getByLabel("Pago até (opcional)");
  await expect(paidUntil).toBeFocused();
  await expect(paidUntil).toBeInViewport();
  await expect(paidUntil).toHaveValue("2026-12-10");
  await expectAccessible(page, 360);
  await paidUntil.fill("2026-10-10");
  await expect(sheet.getByRole("button", { name: /^(Registrar pagamento|Desfazer)/ })).toHaveCount(0);
  await paidUntil.press("Enter");
  await expect(page.getByText("Cobrança salva.")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(pay).toBeFocused();
  expect(saved).toEqual([expect.objectContaining({ paid_until: "2026-10-10" })]);
  expect(paid).toEqual([]);
});

test("the sheet of a saved charge, all open, loses nothing at 320 px with large text", async ({ page }) => {
  await largeText(page);
  await open(page, path, 320);
  await button(page, "Aluguel").click();
  const sheet = page.getByRole("dialog", { name: "Aluguel" });
  await expect(sheet.getByText("Vencimento de 10/09/2026", { exact: true })).toBeVisible();
  await sheet.getByRole("button", { name: /^Dados da cobrança/ }).click();
  await sheet.getByRole("button", { name: /^Pagamentos anteriores/ }).click();
  await expectNothingLost(page, sheet.getByRole("button", { name: "Salvar" }));
});

test("the sheet of a charge leads to its payment and gives the focus back", async ({ page }) => {
  await open(page, path, 360);
  const name = button(page, "Anuidade do CRECI");
  await name.click();
  await button(page, "Registrar pagamento").click();
  const sheet = page.getByRole("dialog", { name: "Registrar pagamento de Anuidade do CRECI" });
  await expect(sheet.getByText("Vencimento de 10/01/2027")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(name).toBeFocused();
});

for (const { width, height } of [
  { width: 360, height: 800 },
  { width: 1280, height: 1200 },
]) {
  test(`one click on Salvar answers a half-typed date at ${width}x${height}`, async ({ page }) => {
    await open(page, path, width);
    await page.setViewportSize({ width, height });
    await button(page, "Nova cobrança").click();
    const sheet = page.getByRole("dialog");
    await sheet.getByLabel("Cobrança", { exact: true }).fill("Aluguel");
    await sheet.getByLabel("Valor de referência em reais").fill("100,00");
    await sheet.getByLabel("Dia do vencimento").fill("10");
    await sheet.getByLabel("Dia do aviso").fill("5");
    await sheet.getByLabel("Categoria").selectOption("Escritório");
    await expect(sheet.getByText(/^Próximo vencimento/)).toBeVisible();
    await sheet.getByRole("button", { name: /^Já pagou este vencimento/ }).click();
    await expect(sheet.getByLabel("Pago até (opcional)")).toBeFocused();
    await page.keyboard.type("10");
    await clickLeavingTheField(page, sheet.getByRole("button", { name: "Salvar" }));
    await expect(sheet.getByLabel("Pago até (opcional)")).toHaveAttribute("aria-invalid", "true");
  });
}
