import { businessDate } from "../components/shared/business-date";
import { openAll } from "../e2e/record-rows";
import { createBook, createEntry } from "./finance";
import { button, confirmBothChannels, expect, fillSignUp, get, heading, newPerson, newPhone, region, test, type Schemas } from "./test";

test.describe.configure({ timeout: 180_000 });

/** The first day of last month. */
function firstOfLastMonth() {
  const [year, month] = businessDate().split("-").map(Number);
  return new Date(Date.UTC(year, month - 2, 1)).toISOString().slice(0, 10);
}

test("a new person goes from the sign-up to the first month of a rent, only by the screens", async ({ page, context }) => {
  const ana = newPerson("Ana");
  const [customer, owner, tenant] = ["Rui Inventado", "Olga Inventada", "Tomás Inventado"];
  const start = firstOfLastMonth();
  const [year, number] = start.split("-");
  await page.emulateMedia({ reducedMotion: "reduce" });
  const dialog = (name: string) => page.getByRole("dialog", { name });
  const section = region(page, "Locação");
  const nextSteps = region(page, "Próximos passos");
  const goHome = () => page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: "Início" }).click();

  await test.step("signs up and creates the account", async () => {
    await page.goto("/cadastro");
    await fillSignUp(page, ana);
    await confirmBothChannels(page, ana);
    await expect(page).toHaveURL("/criar-conta");
    await page.getByLabel("CPF", { exact: true }).fill(ana.cpf);
    await button(page, "Criar conta").click();
    await expect(page).toHaveURL("/");
  });

  await test.step("the first customer comes from Início", async () => {
    const first = region(page, "Comece pelo primeiro cliente");
    await expect(nextSteps).toHaveCount(0);
    await first.getByRole("link", { name: "Cadastrar cliente e negócio" }).click();
    const form = dialog("Novo negócio");
    await form.getByLabel("Nome", { exact: true }).fill(customer);
    await form.getByLabel("WhatsApp", { exact: true }).fill(newPhone());
    await form.getByRole("radio", { name: "Comprar" }).click();
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Negócio criado.").first()).toBeVisible();
    await expect(form).toBeHidden();
    // The record of the deal, where the first follow-up already knows both; going back leads to the board, without the form.
    await expect(page).toHaveURL(/\/negocios\/[0-9a-f-]{36}$/);
    await expect(heading(page, customer)).toBeVisible();
    await expect(button(page, "Novo follow-up").first()).toBeVisible();
    await page.goBack();
    await expect(page).toHaveURL("/negocios");
    await expect(region(page, "Novo").getByRole("link", { name: customer })).toBeVisible();
    await expect(form).toBeHidden();
  });

  await test.step("Início goes on with the first property", async () => {
    await goHome();
    await expect(nextSteps.getByRole("link")).toHaveText(["Cadastrar imóvel", "Cadastrar empreendimento", "Criar livro"]);
    await nextSteps.getByRole("link", { name: "Cadastrar imóvel" }).click();
    const form = dialog("Cadastrar imóvel");
    await form.getByRole("radio", { name: "Locação", exact: true }).click();
    await form.getByRole("radio", { name: "Casa", exact: true }).click();
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Estado (UF)").fill("GO");
    await form.getByLabel("Cidade").fill("Goiânia");
    await form.getByLabel("Bairro").fill("Centro");
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(heading(page, "Casa, Centro")).toBeFocused();
  });

  await test.step("the record says that the owner is missing, and leads there", async () => {
    const missing = page.getByText("Para registrar uma locação, adicione antes um proprietário ao imóvel.");
    // Only in the header: Locação does not repeat it.
    await expect(missing).toHaveCount(1);
    await button(page, "Ir para Proprietários").first().click();
    await expect(heading(page, "Proprietários", 2)).toBeFocused();
    await button(page, "Adicionar proprietário").click();
    const form = dialog("Adicionar proprietário");
    await form.getByLabel("Buscar cliente").fill(owner);
    await form.getByRole("button", { name: "Cadastrar novo cliente" }).click();
    await form.getByLabel("WhatsApp").fill(newPhone());
    await form.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Proprietário adicionado.").first()).toBeVisible();
    await expect(form).toBeHidden();
    await expect(missing).toHaveCount(0);
  });

  await test.step("the rental is not registered before saying whether she manages it", async () => {
    await openAll(page);
    await section.getByRole("button", { name: "Registrar locação" }).click();
    const form = dialog("Registrar locação");
    await form.getByRole("radio", { name: "Residencial" }).click();
    await form.getByLabel("Início").fill(start);
    await form.getByRole("radio", { name: "Sem prazo" }).click();
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByRole("button", { name: "Cadastrar novo cliente" }).click();
    await form.getByLabel("Nome", { exact: true }).fill(tenant);
    await form.getByLabel("WhatsApp", { exact: true }).fill(newPhone());
    await form.getByRole("button", { name: "Cadastrar e incluir" }).click();
    await expect(form.getByRole("button", { name: /^Tirar.*Tomás Inventado$/ })).toBeVisible();
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByLabel("Aluguel por mês").fill("2.500,00");
    await form.getByLabel("Dia do vencimento").fill("10");
    await form.getByRole("button", { name: "Continuar" }).click();
    await form.getByRole("button", { name: "Registrar locação" }).click();
    await expect(form.getByText("Escolha se você administra este aluguel.")).toBeVisible();
    await form.getByRole("radio", { name: "Sim", exact: true }).click();
    await form.getByRole("radio", { name: "Passa pela minha conta" }).click();
    await form.getByRole("button", { name: "Registrar locação" }).click();
    await expect(page.getByText("Locação registrada.").first()).toBeVisible();
    await expect(form).toBeHidden();
  });

  await test.step("the control is turned on and the first month is received", async () => {
    // It opens by itself after the rental.
    const control = dialog("Controlar o mês a mês");
    await control.getByLabel("Mês", { exact: true }).selectOption(number);
    await control.getByLabel("Ano", { exact: true }).selectOption(year);
    await control.getByRole("radio", { name: /^De fevereiro/ }).click();
    await control.getByRole("button", { name: "Começar controle" }).click();
    await expect(control).toBeHidden();

    // By its name: from the 11th on, the month of today is late too.
    const name = new Intl.DateTimeFormat("pt-BR", { month: "long", year: "numeric", timeZone: "UTC" }).format(new Date(start));
    const row = section.getByRole("button", { name: new RegExp(`^${name}`, "i") });
    await expect(row).toContainText("Em atraso");
    await row.click();
    await section.getByRole("button", { name: /^Registrar recebimento/ }).click();
    const receipt = dialog("Registrar recebimento");
    await expect(receipt.getByLabel("Valor", { exact: true })).toHaveValue("2.500,00");
    await receipt.getByRole("button", { name: "Salvar recebimento" }).click();
    await expect(receipt).toBeHidden();
    await expect(row).toContainText("Pago");

    const [property] = await get<Schemas["PropertySummaryDto"][]>(context, "/properties?status=all");
    const [rental] = await get<Schemas["PropertyRentalDto"][]>(context, `/properties/${property.id}/rentals`);
    const path = `/properties/${property.id}/rentals/${rental.id}/months/${start.slice(0, 7)}`;
    expect(await get(context, path)).toMatchObject({ received_cents: 250_000, missing_cents: 0 });
  });

  await test.step("Início only has the finances left: the book, then its first entry, and then nothing", async () => {
    await goHome();
    await expect(nextSteps.getByRole("link")).toHaveText(["Criar livro"]);
    const book = await createBook(context, "Livro da Ana", "personal");
    await page.reload();
    await expect(nextSteps.getByRole("link")).toHaveText(["Novo lançamento"]);
    await nextSteps.getByRole("link").click();
    await expect(dialog("Novo lançamento")).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`livro=${book.id}`));
    await createEntry(context, book, { category: "Essencial", date: businessDate(), amount: 1_000, description: "Mercado", payment_method: "pix" });
    await page.goto("/");
    await expect(region(page, /^Para hoje/)).toBeVisible();
    await expect(page.locator("[data-loading]")).toHaveCount(0);
    await expect(nextSteps).toBeHidden();
  });
});
