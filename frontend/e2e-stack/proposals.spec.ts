import { randomUUID } from "node:crypto";
import { button, call, expect, get, newPhone, region, send, signUpOwner, test, type Schemas } from "./test";

type Entry = Extract<Schemas["TimelineEntryDto"], { type: "record" }>;

test.describe.configure({ timeout: 240_000 });

test("a proposal is registered, countered and accepted, and another account never reaches it", async ({ page, context, newContext }) => {
  await signUpOwner(context, "Ana");
  const bia = await send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name: "Bia Inventada", whatsapp: newPhone() });
  const deal = await send<Schemas["SavedDealDto"]>(context, "POST", "/deals", {
    contact_id: bia.id,
    intent: "buy",
    value_cents: 50_000_000,
  });
  const proposals = () => get<Entry[]>(context, `/deals/${deal.id}/timeline?type=proposal`);
  const valueOf = async () => (await get<Schemas["DealDto"]>(context, `/deals/${deal.id}`)).value_cents;
  const answer = (id: string, version: number, status: Schemas["ProposalAnswerDto"], who = context) =>
    call(who, "POST", `/activities/${id}/answer`, { action_id: randomUUID(), version, status });
  const dialog = page.getByRole("dialog");
  const block = region(page, "Propostas");
  const save = () => dialog.getByRole("button", { name: "Salvar" }).click();

  await test.step("registered in the deal", async () => {
    await page.goto(`/negocios/${deal.id}`);
    await button(page, "Registrar proposta").click();
    await dialog.getByRole("radio", { name: "Comprador" }).click();
    await dialog.getByLabel("Valor da proposta em reais").fill("480000");
    await dialog.getByLabel("Condições (opcional)").fill("Entrada de 20%.");
    await save();
    await expect(page.getByText("Proposta registrada.", { exact: true })).toBeVisible();
    await expect(block).toContainText("Proposta do comprador: R$ 480.000,00");
  });

  await test.step("answered with a counter-offer, which is the open one now", async () => {
    await block.getByRole("button", { name: /^Registrar resposta/ }).click();
    await dialog.getByRole("radio", { name: "Teve contraproposta" }).click();
    await dialog.getByLabel("Valor da proposta em reais").fill("490000");
    await save();
    await expect(block).toContainText("Contraproposta do proprietário: R$ 490.000,00");
    expect((await proposals()).map(({ proposal }) => proposal?.status).sort()).toEqual(["countered", "open"]);
  });
  const counter = (await proposals()).find(({ proposal }) => proposal?.status === "open")!;

  await test.step("another account finds nothing and answers nothing", async () => {
    const other = await newContext();
    await signUpOwner(other, "Caio");
    expect((await call(other, "GET", `/deals/${deal.id}/timeline?type=proposal`)).status).toBe(404);
    expect((await answer(counter.id, counter.version, "accepted", other)).status).toBe(404);
  });

  await test.step("an answer over one that was answered elsewhere is refused", async () => {
    await block.getByRole("button", { name: /^Registrar resposta/ }).click();
    expect((await answer(counter.id, counter.version, "accepted")).status).toBe(200);
    await dialog.getByRole("radio", { name: "Foi recusada" }).click();
    await save();
    await expect(dialog.getByRole("alert")).toBeVisible();
    await page.reload();
    await expect(block.getByText("Aceita", { exact: true })).toBeVisible();
  });

  await test.step("the amount of the deal changes only when the person asks", async () => {
    expect(await valueOf()).toBe(50_000_000);
    await block.getByRole("button", { name: /^Usar este valor no negócio/ }).click();
    await expect(page.getByText("Valor do negócio atualizado.")).toBeVisible();
    expect(await valueOf()).toBe(49_000_000);
  });

  await test.step("and the answer is undone, with both in the history", async () => {
    await block.getByRole("button", { name: /^Desfazer resposta/ }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer resposta" }).click();
    await expect(page.getByText("A proposta voltou a ficar aberta.")).toBeVisible();
    const history = region(page, "Comentários e histórico");
    await expect(history.getByText("Proposta de R$ 490.000,00: aceita")).toBeVisible();
    await expect(history.getByText("Proposta de R$ 490.000,00: voltou a ficar aberta")).toBeVisible();
  });
});
