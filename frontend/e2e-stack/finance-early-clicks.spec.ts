import type { Page } from "@playwright/test";
import { closedDeal, createBook, createEntry, dialog, october, place, type Book } from "./finance";
import { button, expect, get, send, signUpOwner, test, type Schemas } from "./test";

/** The real answer with the lists of a book, only late. */
async function holdLists(page: Page, book: Book) {
  let release = () => {};
  const released = new Promise<void>((resolve) => (release = resolve));
  let asked = () => {};
  const held = new Promise<void>((resolve) => (asked = resolve));
  await page.route(`**/api/finance/books/${book.id}/catalog`, async (route) => {
    asked();
    await released;
    await route.continue();
  });
  return { release, held };
}

const entriesOf = (context: Parameters<typeof get>[0], book: Book) =>
  get<Schemas["EntryDto"][]>(context, `/finance/books/${book.id}/entries?year=2026`);

test("Novo lançamento opened before the lists arrive is filled in and saved", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const { release, held } = await holdLists(page, company);
  await page.goto(place("/lancamentos", company, october));
  await held;
  await button(page, "Novo lançamento").first().click();
  const form = dialog(page, "Novo lançamento");
  await expect(form).toBeVisible();
  release();
  await form.getByLabel("Valor em reais").fill("10,00");
  await form.getByLabel("Descrição").fill("Anúncio");
  await form.getByLabel("Categoria", { exact: true }).selectOption("Marketing");
  await form.getByLabel("Data", { exact: true }).fill("2026-10-05");
  await form.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(button(page, "Anúncio")).toBeVisible();
  expect(await entriesOf(context, company)).toHaveLength(1);
});

test("a transfer saved before the lists of the other book arrive is saved with one click", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const personal = await createBook(context, "Pessoal", "personal");
  const { release, held } = await holdLists(page, personal);
  await page.goto(place("/lancamentos", company, october));
  await button(page, "Mais ações").click();
  await button(page, "Transferência entre livros").click();
  await held;
  const form = dialog(page, "Transferência entre livros");
  await form.getByLabel("Valor em reais").fill("500,00");
  await form.getByLabel("Data", { exact: true }).fill("2026-10-05");
  await form.getByRole("button", { name: "Continuar" }).click();
  await expect(form.getByRole("button", { name: "Salvar" })).toBeEnabled();
  await form.locator("button[type=submit]").click();
  release();
  await expect(page.getByText("Transferência registrada.")).toBeVisible();
  expect(await entriesOf(context, personal)).toHaveLength(1);
});

test("personal money saved before the lists of the personal book arrive is saved with one click", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const personal = await createBook(context, "Pessoal", "personal");
  const { release, held } = await holdLists(page, personal);
  await page.goto(place("/lancamentos", company, october));
  await button(page, "Mais ações").click();
  await button(page, "Gasto pago com dinheiro pessoal").click();
  const form = dialog(page, "Gasto pago com dinheiro pessoal");
  await form.getByLabel("Categoria do gasto").selectOption("Marketing");
  await form.getByLabel("Valor em reais").fill("50,00");
  await form.getByLabel("Descrição").fill("Placa");
  await form.getByLabel("Data", { exact: true }).fill("2026-10-05");
  await form.getByRole("button", { name: "Continuar" }).click();
  await form.getByLabel("Livro pessoal de onde saiu (opcional)").selectOption("Pessoal");
  await held;
  await form.locator("button[type=submit]").click();
  release();
  await expect(page.getByText("Gasto e aporte registrados.")).toBeVisible();
  expect(await entriesOf(context, personal)).toHaveLength(1);
});

test("the missing side created before the lists arrive is saved with one click", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const personal = await createBook(context, "Pessoal", "personal");
  await createEntry(context, company, { category: "Retiradas dos sócios", date: "2026-10-05", amount: 50_000, description: "Retirada" });
  const { release, held } = await holdLists(page, personal);
  await page.goto(place("/conciliacao", company, { ano: "2026" }));
  await button(page, "Criar o lado que falta de Retirada, 05/10/2026").click();
  await held;
  await dialog(page, "Criar o lado que falta").locator("button[type=submit]").click();
  release();
  await expect(page.getByText("Lançamento criado e pareado.")).toBeVisible();
  expect(await entriesOf(context, personal)).toHaveLength(1);
});

test("a commission confirmed before the lists of the book arrive is confirmed with one click", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  await closedDeal(context, 1_000_000);
  const { release, held } = await holdLists(page, company);
  await page.goto("/financeiro/comissoes");
  await button(page, /^Revisar /).click();
  await held;
  await dialog(page, "Revisar comissão").locator("button[type=submit]").click();
  release();
  await expect(page.getByText("Comissão confirmada.")).toBeVisible();
  expect(await send(context, "GET", "/finance/commissions?view=confirmed")).toHaveLength(1);
});
