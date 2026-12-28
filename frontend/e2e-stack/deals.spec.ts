import type { BrowserContext, Locator, Page } from "@playwright/test";
import { newCpf } from "./stack";
import {
  address,
  button,
  call,
  expect,
  get,
  heading,
  holdOver,
  newPhone,
  region,
  send,
  signUpOwner,
  test,
  type Schemas,
} from "./test";

type Deal = Schemas["DealDto"];
type Stage = Schemas["StageDto"];
type Contact = Schemas["ContactDto"];

const today = () => new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Sao_Paulo" }).format(new Date());
const handle = (page: Page, name: string) => button(page, `Arrastar negócio de ${name}`);
const mover = (page: Page, name: string) => button(page, `Mover negócio de ${name}`);
const stagesOf = async (context: BrowserContext) =>
  Object.fromEntries((await get<Stage[]>(context, "/stages")).filter(({ funnel }) => funnel !== "rent").map(({ id, name }) => [name, id]));

async function pressTabUntil(page: Page, target: Locator) {
  await expect(target).toBeVisible();
  for (let step = 0; step < 100; step += 1) {
    if (await target.evaluate((element) => element === document.activeElement)) return;
    await page.keyboard.press("Tab");
  }
  throw new Error(`Tab never reached ${target}`);
}

/** How each way of working fills a field, presses a button and takes a card to a stage. */
type Way = {
  width: number;
  fill: (page: Page, field: Locator, text: string) => Promise<void>;
  press: (page: Page, target: Locator) => Promise<void>;
  move: (page: Page, name: string, from: string, stage: string) => Promise<void>;
};

const byPointer = {
  fill: (_: Page, field: Locator, text: string) => field.fill(text),
  press: (_: Page, target: Locator) => target.click(),
};

const ways: Record<string, Way> = {
  "mouse at 1280px": {
    ...byPointer,
    width: 1280,
    move: async (page, name, _, stage) => {
      await holdOver(page, name, stage);
      await expect(region(page, stage).locator("[data-gap]")).toBeVisible();
      await page.mouse.up();
    },
  },
  "keyboard only": {
    width: 1280,
    fill: async (page, field, text) => {
      await pressTabUntil(page, field);
      await page.keyboard.type(text);
    },
    press: async (page, target) => {
      await pressTabUntil(page, target);
      await page.keyboard.press("Enter");
    },
    move: async (page, name, from, stage) => {
      await pressTabUntil(page, handle(page, name));
      await page.keyboard.press("Space");
      await expect(page.getByText(`Negócio de ${name} selecionado.`, { exact: false })).toBeAttached();
      const names = await page.getByRole("heading", { level: 2 }).allTextContents();
      for (let step = 0; step < names.indexOf(stage) - names.indexOf(from); step += 1) await page.keyboard.press("ArrowRight");
      await expect(region(page, stage).locator("[data-gap]")).toBeVisible();
      await page.keyboard.press("Space");
    },
  },
  "Mover para at 360px": {
    ...byPointer,
    width: 360,
    move: async (page, name, _, stage) => {
      await mover(page, name).click();
      const sheet = page.getByRole("dialog", { name: `Mover negócio de ${name}` });
      await sheet.getByRole("radio", { name: stage, exact: true }).click();
      await sheet.getByRole("button", { name: "Mover" }).click();
    },
  },
};

async function fillPerson(page: Page, person: Locator, fill: Way["fill"]) {
  await fill(page, person.getByLabel("CPF", { exact: true }), newCpf());
  await fill(page, person.getByLabel("RG", { exact: true }), "7654321");
  await fill(page, person.getByLabel("CEP"), address.zip_code);
  await fill(page, person.getByLabel("Rua"), address.street);
  await fill(page, person.getByLabel("Número"), address.number);
  await fill(page, person.getByLabel("Bairro"), address.district);
  await fill(page, person.getByLabel("Cidade"), address.city);
  await fill(page, person.getByLabel("Estado (UF)"), address.state);
}

for (const [way, { width, fill, press, move }] of Object.entries(ways)) {
  test(`a deal with three buyers goes from Novo to Fechado: ${way}`, async ({ page, context }) => {
    await signUpOwner(context, "Ana");
    await page.setViewportSize({ width, height: 800 });
    const [bia, caio, davi] = [
      { name: "Bia Inventada", whatsapp: newPhone() },
      { name: "Caio Inventado", whatsapp: newPhone() },
      { name: "Davi Inventado", whatsapp: newPhone() },
    ] as const;
    // Davi is the one already registered, with everything a closing needs.
    await send(context, "POST", "/contacts", { ...davi, ...address, document: { type: "cpf", value: newCpf() }, rg: "1234567" });

    await test.step("a new customer enters by the quick creation", async () => {
      await page.goto("/negocios");
      await press(page, button(page, "Adicionar negócio em Novo"));
      const form = page.getByRole("form", { name: "Adicionar negócio em Novo" });
      await fill(page, form.getByLabel("Nome"), bia.name);
      await fill(page, form.getByLabel("WhatsApp"), bia.whatsapp);
      await press(page, form.getByRole("button", { name: "Adicionar" }));
      await expect(region(page, "Novo").getByRole("link", { name: bia.name })).toBeVisible();
    });
    const [{ id }] = await get<{ id: string }[]>(context, "/deals");
    const read = () => get<Deal>(context, `/deals/${id}`);

    await test.step("a registered and a new person take part", async () => {
      await page.goto(`/negocios/${id}`);
      const sheet = page.getByRole("dialog", { name: "Adicionar participante" });
      const search = sheet.getByLabel("Buscar cliente");
      await press(page, button(page, "Adicionar participante"));
      await fill(page, search, "Davi");
      await press(page, sheet.getByRole("button", { name: new RegExp(davi.name) }));
      await press(page, sheet.getByRole("button", { name: "Salvar" }));
      await expect(region(page, "Participantes").getByRole("link", { name: davi.name, exact: true })).toBeVisible();
      await expect(sheet).toHaveCount(0);

      await press(page, button(page, "Adicionar participante"));
      await fill(page, search, "Caio");
      await press(page, sheet.getByRole("button", { name: "Cadastrar novo cliente" }));
      await fill(page, sheet.getByLabel("Nome"), caio.name);
      await fill(page, sheet.getByLabel("WhatsApp"), caio.whatsapp);
      await press(page, sheet.getByRole("button", { name: "Salvar" }));
      await expect(region(page, "Participantes").getByRole("link", { name: caio.name, exact: true })).toBeVisible();
      await expect(sheet).toHaveCount(0);
    });

    const stages = await stagesOf(context);
    await test.step("the card moves to another stage", async () => {
      await page.goto("/negocios");
      await move(page, bia.name, "Novo", "Em contato");
      await expect(region(page, "Em contato").getByRole("link", { name: bia.name })).toBeVisible();
      await expect.poll(async () => (await read()).stage_id).toBe(stages["Em contato"]);
    });

    await test.step("the closing opens with data missing and completes it", async () => {
      await move(page, bia.name, "Em contato", "Fechado");
      await expect(page.getByRole("heading", { name: `Fechar negócio de ${bia.name}` })).toBeVisible();
      const sheet = page.getByRole("dialog");
      const confirm = sheet.getByRole("button", { name: "Fechar negócio" });
      await press(page, confirm);
      await expect(sheet.getByText(/^Falta.* para fechar\.$/).first()).toBeVisible();
      expect((await read()).stage_id).toBe(stages["Em contato"]);

      await fill(page, sheet.getByLabel("Título do imóvel"), "Casa Inventada");
      await fill(page, sheet.getByLabel("Valor de venda em reais"), "350.000,00");
      await fill(page, sheet.getByLabel("Honorários em %"), "2,6");
      for (const { name } of [bia, caio]) {
        const person = page.getByRole("form", { name: `Dados de ${name}` });
        await fillPerson(page, person, fill);
        await press(page, person.getByRole("button", { name: `Salvar dados de ${name}` }));
        await expect(page.getByText(`${name}: dados completos`, { exact: true })).toBeVisible();
      }
      await press(page, confirm);
      await expect(page.getByText("Negócio fechado.")).toBeVisible();
      await expect(region(page, "Fechado").getByRole("link", { name: bia.name })).toBeVisible();
    });

    const closed = await read();
    expect(closed).toMatchObject({
      stage_id: stages["Fechado"],
      closed_on: today(),
      property_title: "Casa Inventada",
      value_cents: 35_000_000,
      fee: { typed: "percentage", percentage: "2.6000", amount_cents: 910_000 },
      missing: null,
    });
    expect(closed.parties.map(({ name, role }) => `${name} ${role}`)).toEqual(
      [bia, davi, caio].map(({ name }) => `${name} buyer`),
    );
    const contacts = await get<Contact[]>(context, "/contacts?per_page=100");
    expect(contacts.map(({ name }) => name).sort()).toEqual([bia.name, caio.name, davi.name]);
  });
}

test("a deal is worked, closed, reopened, lost and brought back", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const bia = { name: "Bia Inventada", whatsapp: newPhone() };
  const dialog = page.getByRole("dialog");
  const stages = await stagesOf(context);

  await test.step("the customer is registered and gets a deal", async () => {
    await page.goto("/clientes");
    await button(page, "Novo cliente").first().click();
    await dialog.getByLabel("Nome", { exact: true }).fill(bia.name);
    await dialog.getByLabel("WhatsApp").fill(bia.whatsapp);
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(heading(page, bia.name)).toBeVisible();
    await page.getByRole("link", { name: "Novo negócio" }).first().click();
    await expect(dialog.getByText(bia.name)).toBeVisible();
    await dialog.getByRole("radio", { name: "Comprar" }).click();
    await dialog.getByLabel("Imóvel (opcional)").fill("Casa Inventada");
    await dialog.getByLabel("Valor em reais (opcional)").fill("300.000,00");
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Negócio criado.")).toBeVisible();
    await region(page, "Novo").getByRole("link", { name: bia.name }).click();
    await expect(heading(page, bia.name)).toBeVisible();
  });
  const [{ id }] = await get<{ id: string }[]>(context, "/deals");
  const read = () => get<Deal>(context, `/deals/${id}`);
  const write = async (action: string, body: object) =>
    (await call<{ error: { code: string } }>(context, "POST", `/deals/${id}/${action}`, { version: (await read()).version, ...body })).status;
  const moveTo = async (stage: string) => {
    await button(page, "Mover para").click();
    await dialog.getByRole("radio", { name: stage, exact: true }).click();
    await dialog.getByRole("button", { name: "Mover" }).click();
  };

  await test.step("the checklist counts on the card", async () => {
    const checklist = region(page, "Checklist");
    for (const item of ["Pedir certidões", "Marcar vistoria"]) {
      await checklist.getByLabel("Novo item").fill(item);
      await checklist.getByLabel("Novo item").press("Enter");
      await expect(checklist.getByRole("checkbox", { name: item })).toBeVisible();
    }
    const saved = page.waitForResponse((response) => response.request().method() === "PATCH");
    await checklist.getByRole("checkbox", { name: "Pedir certidões" }).click();
    await saved;
    await expect(checklist.getByText("1 de 2")).toBeVisible();
    await page.goto("/negocios");
    await expect(region(page, "Novo").getByText("1/2")).toBeVisible();
    await page.goto(`/negocios/${id}`);
    await expect(checklist.getByRole("checkbox", { name: "Pedir certidões" })).toBeChecked();
  });

  await test.step("a follow-up is scheduled, shows in the agenda and is completed", async () => {
    await button(page, "Novo follow-up").first().click();
    await dialog.getByLabel("O que fazer?").fill("Ligar para a Bia");
    await dialog.getByRole("button", { name: "Amanhã" }).click();
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText(/^Follow-up salvo\. Ele aparece no Início em /)).toBeVisible();
    await page.goto("/agenda?ver=follow-ups");
    await button(page, "Concluir: Ligar para a Bia").click();
    await dialog.getByLabel("Como foi? (opcional)").fill("Vai visitar no sábado");
    await dialog.getByRole("button", { name: "Concluir" }).click();
    await expect(page.getByText("Follow-up concluído.")).toBeVisible();
    await page.goto(`/negocios/${id}`);
    await expect(region(page, "Comentários e histórico").getByText("Vai visitar no sábado")).toBeVisible();
  });

  await test.step("a cancelled closing keeps what was saved of the person and changes nothing else", async () => {
    await moveTo("Documentação");
    await expect(page.getByText(`Negócio de ${bia.name} movido para Documentação.`)).toBeVisible();
    const before = await read();
    await button(page, "Fechar negócio").click();
    const person = page.getByRole("form", { name: `Dados de ${bia.name}` });
    await fillPerson(page, person, byPointer.fill);
    await person.getByRole("button", { name: `Salvar dados de ${bia.name}` }).click();
    await expect(page.getByText(`${bia.name}: dados completos`, { exact: true })).toBeVisible();
    await dialog.getByRole("button", { name: "Cancelar" }).click();
    await expect(dialog).toHaveCount(0);
    expect(await read()).toMatchObject({
      version: before.version,
      stage_id: before.stage_id,
      missing: { deal: ["fee"], contacts: [] },
    });
  });

  await test.step("closing without the rest is refused, by the API too, and then accepted", async () => {
    const incomplete = await call<Schemas["CloseDealErrorBody"]>(context, "POST", `/deals/${id}/close`, {
      version: (await read()).version,
      property_title: "Casa Inventada",
      sale_value_cents: 30_000_000,
      closed_on: today(),
    });
    expect(incomplete.status).toBe(422);
    expect(incomplete.body.error).toMatchObject({
      code: "closing_incomplete",
      missing: { deal: ["fee"], contacts: [] },
    });
    await button(page, "Fechar negócio").click();
    await dialog.getByLabel("Honorários em reais").fill("9.000,00");
    await dialog.getByRole("button", { name: "Fechar negócio" }).click();
    await expect(page.getByText(/^Negócio fechado em /)).toBeVisible();
    await expect(button(page, "Editar Imóvel e valores")).toHaveCount(0);
    const { fee, version: closedVersion } = await read();
    expect(fee).toMatchObject({ typed: "amount_cents", amount_cents: 900_000, percentage: "3.0000" });
    const locked = await call(context, "PATCH", `/deals/${id}`, { version: closedVersion, value_cents: 1 });
    expect(locked.status).toBe(409);
    expect(await write("lose", { reason: "price" })).toBe(409);
    expect((await call(context, "DELETE", `/deals/${id}`)).status).toBe(409);
  });

  await test.step("reopening asks for a reason", async () => {
    await button(page, "Reabrir").click();
    await dialog.getByRole("button", { name: "Reabrir negócio" }).click();
    await expect(dialog.getByLabel("Motivo")).toBeFocused();
    await dialog.getByLabel("Motivo").fill("Banco pediu outro contrato");
    await dialog.getByRole("button", { name: "Reabrir negócio" }).click();
    await expect(page.getByText("Negócio reaberto.")).toBeVisible();
    expect(await read()).toMatchObject({ stage_id: stages["Documentação"], closed_on: null });
  });

  await test.step("losing asks for a reason, and a lost deal goes back only to an open stage", async () => {
    await moveTo("Perdido");
    await dialog.getByRole("button", { name: "Marcar como perdido" }).click();
    await expect(dialog.getByText("Escolha um motivo.")).toBeVisible();
    expect((await read()).stage_id).toBe(stages["Documentação"]);
    await dialog.getByRole("radio", { name: "Crédito não aprovado" }).click();
    await dialog.getByRole("button", { name: "Marcar como perdido" }).click();
    await expect(page.getByText("Negócio marcado como perdido.")).toBeVisible();
    expect(await read()).toMatchObject({ stage_id: stages["Perdido"], loss_reason: "credit_denied" });
    const straight = { property_title: "Casa Inventada", sale_value_cents: 30_000_000, fee: { amount_cents: 0 }, closed_on: today() };
    expect(await write("close", straight)).toBe(409);
    await expect(button(page, "Fechar negócio")).toHaveCount(0);
    await moveTo("Proposta");
    await expect(page.getByText(`Negócio de ${bia.name} movido para Proposta.`)).toBeVisible();
    expect((await read()).stage_id).toBe(stages["Proposta"]);
  });

  const history = region(page, "Comentários e histórico");
  for (const event of [
    "Negócio criado",
    "Etapa: Novo → Documentação",
    "Negócio fechado",
    "Negócio reaberto: Banco pediu outro contrato",
    "Negócio perdido: Crédito não aprovado",
    "Etapa: Perdido → Proposta",
  ]) {
    await expect(history.getByText(event, { exact: true })).toBeVisible();
  }
});

for (const height of [720, 900]) {
  for (const field of ["Honorários em reais", "Valor de venda em reais"]) {
    test(`one click closes the deal straight from "${field}" at 1280x${height}`, async ({ page, context }) => {
      await page.setViewportSize({ width: 1280, height });
      await signUpOwner(context, "Ana");
      const person = { document: { type: "cpf", value: newCpf() }, rg: "1234567", ...address };
      const contact = await send<Contact>(context, "POST", "/contacts", { name: "Bia Inventada", whatsapp: newPhone(), ...person });
      const property = { property_title: "Casa Inventada", value_cents: 30_000_000 };
      const { id } = await send<{ id: string }>(context, "POST", "/deals", { contact_id: contact.id, intent: "buy", ...property });
      if (field.startsWith("Valor")) {
        const { version } = await get<Deal>(context, `/deals/${id}`);
        await send(context, "PATCH", `/deals/${id}`, { version, fee: { amount_cents: 900_000 } });
      }
      await page.goto(`/negocios/${id}`);
      await button(page, "Fechar negócio").click();
      const sheet = page.getByRole("dialog");
      const confirm = sheet.getByRole("button", { name: "Fechar negócio" });
      await expect(confirm).toBeVisible();
      if (field.startsWith("Valor")) await expect(sheet.getByLabel("Honorários em reais")).toHaveValue("9.000,00");
      // Typed key by key: fill() leaves the sheet as it is after the field was left, and hides a button that moves.
      await sheet.getByLabel(field).click();
      await page.keyboard.press("ControlOrMeta+A");
      await page.keyboard.type(field.startsWith("Valor") ? "350000" : "9000");
      await confirm.click({ delay: 100 });
      await expect(page.getByText(/^Negócio fechado em /)).toBeVisible();
      expect(await get<Deal>(context, `/deals/${id}`)).toMatchObject({
        closed_on: today(),
        value_cents: field.startsWith("Valor") ? 35_000_000 : 30_000_000,
        fee: { amount_cents: 900_000 },
      });
    });
  }
}

test("a rental goes through a board of its own, and is only marked as rented", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const name = "Bia Inventada";

  await test.step("it enters by the board of rentals, and not by the one of sales", async () => {
    await page.goto("/negocios");
    await page.getByRole("navigation", { name: "Funil", exact: true }).getByRole("link", { name: "Aluguel" }).click();
    await expect(region(page, "Análise cadastral")).toBeAttached();
    await button(page, "Adicionar negócio em Novo").click();
    const form = page.getByRole("form", { name: "Adicionar negócio em Novo" });
    await form.getByLabel("Nome").fill(name);
    await form.getByLabel("WhatsApp").fill(newPhone());
    await form.getByRole("button", { name: "Adicionar" }).click();
    await expect(region(page, "Novo").getByRole("link", { name })).toBeVisible();
    await page.goto("/negocios");
    await expect(region(page, "Documentação")).toBeAttached();
    await expect(page.getByRole("link", { name })).toHaveCount(0);
  });

  await test.step("only the day is asked to mark it", async () => {
    const [{ id }] = await get<{ id: string }[]>(context, "/deals?funnel=rent");
    await page.goto(`/negocios/${id}`);
    await button(page, "Marcar como alugado").click();
    await page.getByRole("dialog").getByRole("button", { name: "Marcar como alugado" }).click();
    await expect(page.getByText("Negócio marcado como alugado.", { exact: true })).toBeVisible();
    expect(await get<Deal>(context, `/deals/${id}`)).toMatchObject({ funnel: "rent", closed_on: today() });
  });

  await test.step("its stages are changed apart from the ones of sales", async () => {
    await page.goto("/configuracoes/funil");
    const rentals = region(page, "Etapas de aluguel");
    await rentals.getByLabel("Nova etapa de aluguel").fill("Vistoria");
    await rentals.getByLabel("Nova etapa de aluguel").press("Enter");
    await expect(rentals.getByText("Vistoria", { exact: true })).toBeVisible();
    await expect(region(page, "Etapas").getByText("Vistoria", { exact: true })).toHaveCount(0);
    await rentals.getByRole("button", { name: "Remover Vistoria, de aluguel" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Remover etapa" }).click();
    await expect(rentals.getByText("Vistoria", { exact: true })).toHaveCount(0);
  });
});

test("Mover opens before the stages arrive, and stays closed for who gave up", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const name = "Bia Inventada";
  await send(context, "POST", "/deals", { name, whatsapp: newPhone(), intent: "buy" });
  let release = () => {};
  // The real answer, only late.
  await page.route("**/api/stages", async (route) => {
    await new Promise<void>((resolve) => (release = resolve));
    await route.continue();
  });
  const sheet = page.getByRole("dialog", { name: `Mover negócio de ${name}` });
  const stage = sheet.getByRole("radio", { name: "Visita", exact: true });

  await page.goto("/negocios");
  await mover(page, name).click();
  await expect(sheet).toBeVisible();
  await expect(sheet.getByRole("radio")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(sheet).toHaveCount(0);
  const arrived = page.waitForResponse("**/api/stages");
  release();
  await arrived;
  await page.waitForLoadState("networkidle");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.goto("/negocios");
  await mover(page, name).click();
  await expect(sheet).toBeVisible();
  release();
  await stage.click();
  await sheet.getByRole("button", { name: "Mover" }).click();
  await expect(region(page, "Visita").getByRole("link", { name })).toBeVisible();
});

test("one click saves a follow-up before the members arrive", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const { id } = await send<{ id: string }>(context, "POST", "/deals", { name: "Bia Inventada", whatsapp: newPhone(), intent: "buy" });
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  // The real answer, only late.
  await page.route("**/api/members?*", async (route) => {
    await held;
    await route.continue();
  });
  await page.goto(`/negocios/${id}`);
  await button(page, "Novo follow-up").first().click();
  const sheet = page.getByRole("dialog");
  await sheet.getByLabel("O que fazer?").fill("Ligar para a Bia");
  await sheet.getByRole("button", { name: "Amanhã" }).click();
  await sheet.getByRole("button", { name: "Salvar" }).click();
  await expect(sheet.getByRole("button", { name: "Salvando…" })).toBeVisible();
  release();
  await expect(page.getByText(/^Follow-up salvo\. Ele aparece no Início em /)).toBeVisible();
  const saved = await get<Schemas["FollowUpDto"][]>(context, `/follow-ups?deal_id=${id}`);
  expect(saved.map(({ action }) => action)).toEqual(["Ligar para a Bia"]);
});
