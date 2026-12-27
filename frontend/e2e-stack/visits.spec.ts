import { randomUUID } from "node:crypto";
import { button, call, expect, get, newPhone, region, send, signUpOwner, test, type Schemas } from "./test";

type FollowUp = Schemas["FollowUpDto"];

test.describe.configure({ timeout: 240_000 });

const today = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());

test("a visit is scheduled, moved and given its result, and another account never reaches it", async ({ page, context, newContext }) => {
  await signUpOwner(context, "Ana");
  const bia = await send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name: "Bia Inventada", whatsapp: newPhone() });
  const house = await send<Schemas["PropertyDto"]>(context, "POST", "/properties", {
    action_id: randomUUID(),
    belongs_to: "captor",
    title: "Casa da Visita",
    purpose: "rent",
    category: "house",
    state: "GO",
    city: "Goiânia",
    district: "Setor Inventado",
    rent_cents: 250_000,
  } satisfies Schemas["RegisterPropertyBody"]);
  const open = () => get<FollowUp[]>(context, `/follow-ups?contact_id=${bia.id}`);
  const dialog = page.getByRole("dialog");

  await test.step("scheduled in the customer, with a property only for rent", async () => {
    await page.goto(`/clientes/${bia.id}`);
    await button(page, "Marcar visita").click();
    await dialog.getByRole("button", { name: "Escolher um imóvel cadastrado" }).click();
    await dialog.getByRole("searchbox").fill("Casa da Visita");
    await dialog.getByRole("button", { name: /^Casa da Visita/ }).click();
    await dialog.getByRole("button", { name: "Hoje", exact: true }).click();
    await dialog.getByLabel("Horário").fill("23:00");
    await dialog.getByLabel("Observação (opcional)").fill("Chave na portaria.");
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Visita salva.")).toBeVisible();
    const [saved] = await open();
    expect(saved).toMatchObject({
      action: "Visita: Casa da Visita",
      due_on: today,
      visit: { property_id: house.id, property_code: house.code, note: "Chave na portaria." },
    });
  });
  const [{ id }] = await open();

  await test.step("another account finds nothing, and does not schedule at this property", async () => {
    const other = await newContext();
    await signUpOwner(other, "Caio");
    const own = await send<Schemas["ContactDto"]>(other, "POST", "/contacts", { name: "Cliente do Caio", whatsapp: newPhone() });
    expect(await get<FollowUp[]>(other, "/follow-ups")).toEqual([]);
    expect((await call(other, "POST", `/follow-ups/${id}/complete`, { visit_outcome: "happened" })).status).toBe(404);
    const body = { action: "Visita: Casa", due_on: today, due_time: "10:00", contact_id: own.id, visit: { property_id: house.id } };
    expect((await call(other, "POST", "/follow-ups", body)).status).toBe(422);
  });

  await test.step("moved in the Agenda, and first on the home page", async () => {
    await page.goto("/agenda");
    await button(page, "Editar: Visita: Casa da Visita").click();
    await dialog.getByLabel("Horário").fill("23:30");
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(dialog).toBeHidden();
    await page.goto("/");
    await expect(region(page, "Para hoje (1)").getByText("Casa da Visita")).toBeVisible();
    await expect(region(page, "Para hoje (1)")).toContainText("23:30");
  });

  await test.step("a result over a visit that was moved elsewhere is refused, and saved after it is read again", async () => {
    await button(page, "Concluir: Visita: Casa da Visita").click();
    const [{ action, due_on, assignee }] = await open();
    const visit = { property_id: house.id, note: "Chave na portaria." };
    await send(context, "PUT", `/follow-ups/${id}`, {
      action,
      due_on,
      due_time: "23:45",
      contact_id: bia.id,
      assignee_id: assignee?.id,
      visit,
    });
    const tell = async () => {
      await dialog.getByRole("radio", { name: "Aconteceu", exact: true }).click();
      await dialog.getByLabel("Conte em poucas palavras (opcional)").fill("Gostou da varanda.");
      await dialog.getByRole("button", { name: "Salvar resultado" }).click();
    };
    await tell();
    await expect(dialog.getByRole("alert")).toBeVisible();
    expect(await open()).toHaveLength(1);
    await page.reload();
    await button(page, "Concluir: Visita: Casa da Visita").click();
    await tell();
    await expect(page.getByText("Resultado da visita salvo.")).toBeVisible();
    expect(await open()).toEqual([]);
  });

  await test.step("and the timeline of the customer tells it", async () => {
    await page.goto(`/clientes/${bia.id}`);
    const history = region(page, "Linha do tempo");
    await expect(history.getByText(/Aconteceu\. Visita: Casa da Visita, .* às 23:45\./)).toBeVisible();
    await expect(history.getByText(/Gostou da varanda\./)).toBeVisible();
  });
});
