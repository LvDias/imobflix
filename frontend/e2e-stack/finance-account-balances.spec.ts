import { createBook, createEntry, dialog, october, place } from "./finance";
import { button, call, expect, get, heading, send, signUpOwner, test, type Schemas } from "./test";

test("an account starts at the bank, follows what is settled and moved, and is checked against the bank", async ({ page, context, newContext }) => {
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const at = `/finance/books/${company.id}`;
  const { id: account } = await send<{ id: string }>(context, "POST", `${at}/accounts`, { name: "Conta" });
  await send(context, "POST", `${at}/accounts`, { name: "Poupança" });
  await createEntry(context, company, { category: "Marketing", date: "2026-10-05", amount: 30_000, description: "Anúncio", status: "pending", account });
  await createEntry(context, company, { category: "Marketing", date: "2026-10-07", amount: 5_000, description: "Tarifa" });
  const row = (name: string) => page.getByRole("listitem").filter({ has: heading(page, name, 3) });
  const balances = place("/ajustes", company, { secao: "saldo-das-contas" });

  await page.goto(balances);
  await button(page, "Informar saldo de Conta").click();
  const typed = dialog(page, "Saldo de Conta");
  await typed.getByLabel("Dia", { exact: true }).fill("2026-09-30");
  await typed.getByLabel("Saldo no banco no fim do dia, em reais").fill("1.000,00");
  await typed.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(row("Conta").getByText("R$ 1.000,00 hoje")).toBeVisible();
  await expect(row("Poupança").getByText("Informe o saldo para começar.")).toBeVisible();

  await page.goto(place("/lancamentos", company, october));
  await button(page, /^Marcar como efetivado/).click();
  await dialog(page, "Marcar como efetivado").getByRole("button", { name: "Marcar como efetivado" }).click();
  await expect(page.getByText("Lançamento efetivado.")).toBeVisible();
  await page.goto(balances);
  await expect(row("Conta").getByText("R$ 700,00 hoje")).toBeVisible();

  await button(page, "Movimentar entre contas").click();
  const move = dialog(page, "Movimentar entre contas");
  await move.getByLabel("Sai de").selectOption("Conta");
  await move.getByLabel("Entra em").selectOption("Poupança");
  await move.getByLabel("Dia", { exact: true }).fill("2026-10-06");
  await move.getByLabel("Valor em reais").fill("200,00");
  await move.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(page.getByText("Conta para Poupança")).toBeVisible();
  await expect(row("Conta").getByText("R$ 500,00 hoje")).toBeVisible();

  const before = await get<Schemas["EntryDto"][]>(context, `${at}/entries?year=2026`);
  await button(page, "Conferir saldo de Conta").click();
  const check = dialog(page, "Conferir Conta");
  await check.getByLabel("Dia", { exact: true }).fill("2026-10-31");
  await check.getByLabel("Saldo no banco no fim do dia, em reais").fill("450,00");
  await check.getByRole("button", { name: "Conferir", exact: true }).click();
  await expect(check.getByText("O banco tem R$ 50,00 a menos que o Imobflix.")).toBeFocused();
  await expect(check.getByRole("listitem").filter({ hasText: "Tarifa" })).toContainText("Mesmo valor da diferença");
  expect(await get(context, `${at}/entries?year=2026`)).toEqual(before);

  const stranger = await newContext();
  await signUpOwner(stranger, "Bruno");
  const own = await createBook(stranger, "Empresa do Bruno", "business");
  for (const book of [company.id, own.id]) {
    const path = `/finance/books/${book}/accounts/${account}`;
    expect((await call(stranger, "GET", `${path}/balance-check?date=2026-10-31&amount=1`)).status).toBe(404);
    expect((await call(stranger, "PUT", `${path}/balances/2026-10-31`, { amount: 1, version: null })).status).toBe(404);
  }
  expect((await call(stranger, "GET", `${at}/account-balances`)).status).toBe(404);
});
