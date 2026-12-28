import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { dealCounts } from "./deal-counts";
import { expectAccessible } from "./axe";
import { clickLeavingTheField } from "./click-leaving-the-field";
import { expectNothingLost, largeText, settled } from "./large-text";
import { expect, owner, test } from "./test";
import { openRecordRows } from "./record-rows";

test.beforeEach(({ context }) => openRecordRows(context));

type Schemas = components["schemas"];

// The page stands still at noon of this day (serve), so that no scene has one day in the answers and another on the screen.
const day = (daysFromToday = 0) => new Date(Date.UTC(2026, 11, 22 + daysFromToday)).toISOString().slice(0, 10);

const ana = { id: "0193e0a0-0000-7000-8000-00000000000a", name: "Ana Exemplo" };
const caio = { id: "0193e0a0-0000-7000-8000-00000000000c", name: "Caio Exemplo de Nome Bastante Comprido" };
const stage = { id: "0193e0a0-0000-7000-8000-0000000000f1", kind: "open", name: "Visita" };

const followUp = (id: string, action: string, days: number, more = {}): Schemas["FollowUpDto"] => ({
  id,
  action,
  due_on: day(days),
  due_time: null,
  contact: { id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000" },
  deal: { id: "negocio", property_title: "Apartamento Exemplo no Residencial Inventado" },
  assignee: ana,
  ...more,
});

const birthdays: Schemas["BirthdayDto"][] = [0, 1, 9].map((days) => ({
  id: `aniversario-${days}`,
  name: `Cliente Inventado ${days}`,
  whatsapp: "+5562999990000",
  birth_date: "1984-02-29",
  birthday_on: day(days),
  turns: 42,
}));

const deals = Array.from({ length: 7 }, (_, index) => ({
  id: `negocio-${index}`,
  assignees: [ana],
  checklist: { done: 0, total: 0 },
  customer: { contact_id: "bia", name: `Comprador Inventado ${index}` },
  is_late: false,
  labels: [],
  property_title: index === 1 ? null : `Casa Exemplo ${index}`,
  stage_id: stage.id,
  stopped_days: 20 - index,
  updated_at: "2026-12-01T12:00:00Z",
  version: 1,
}));

// At noon of the day of serve: the first waits for more than two days, and the last wrote now.
const newLeads = [51 * 60, 26 * 60, 200, 45, 1, 0].map((minutes, index) => ({
  ...deals[0],
  id: `novo-${index}`,
  customer: { contact_id: `novo-${index}`, name: `Visitante Inventado de Nome Bastante Comprido ${index}` },
  property_title: index === 1 ? null : `Apartamento Exemplo ${index}`,
  stopped_days: null,
  waiting_name: `Visitante Inventado de Nome Bastante Comprido ${index}`,
  waiting_since: new Date(Date.UTC(2026, 11, 22, 15) - minutes * 60_000).toISOString(),
}));

type Failure = "no answer" | "refused";

async function serve(page: Page, { contacts = 1, late = 0, reach = true, failures = [] as Failure[], more = [] as Schemas["FollowUpDto"][], leads = [] as typeof newLeads } = {}) {
  await page.clock.setFixedTime(new Date(`${day()}T15:00:00Z`));
  const created: Record<string, unknown>[] = [];
  let followUps = [
    followUp("ligar", "Ligar para confirmar a visita de sábado", -1),
    followUp("proposta", "Enviar a proposta", 0),
    followUp("caio", "Levar as chaves", 0, { assignee: caio }),
    followUp("sobrou", "Retomar a conversa", -3, { assignee: null, deal: null }),
    ...more,
    ...Array.from({ length: late }, (_, index) => followUp(`velho-${index}`, `Retorno ${index}`, -1)),
    ...Array.from({ length: 23 }, (_, index) => followUp(`novo-${index}`, `Conversa ${index}`, 2)),
  ].map((row) => (reach ? row : { ...row, contact: { ...row.contact, whatsapp: null } }));
  const list = (url: URL, rows: unknown[]) => {
    const current = Number(url.searchParams.get("page") ?? 1);
    const per_page = Number(url.searchParams.get("per_page") ?? 20);
    return { data: rows.slice((current - 1) * per_page, current * per_page), meta: { page: current, per_page, total: rows.length } };
  };
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname.replace("/api/", "");
    const id = path.split("/")[1];
    if (path === "me" || path === "finance/charge-notices") return route.fallback();
    if (path === "members") {
      const members = [caio, ana].map((member) => ({
        ...member,
        email: null,
        role: "broker",
        finance_granted: false,
        is_current_user: member === ana,
      }));
      return route.fulfill({ json: list(url, members) });
    }
    if (path === "stages") return route.fulfill({ json: { data: [stage] } });
    if (path === "deals" && url.searchParams.has("new_leads")) {
      return route.fulfill({ json: { ...list(url, leads), counts: dealCounts(leads) } });
    }
    if (path === "deals") return route.fulfill({ json: { ...list(url, deals), counts: dealCounts(deals) } });
    if (path === "contacts") return route.fulfill({ json: list(url, Array(url.searchParams.has("arrival") ? 0 : contacts).fill({})) });
    if (path === "contacts/birthdays") return route.fulfill({ json: list(url, birthdays) });
    if (path === "follow-ups" && request.method() === "POST") {
      const { action, due_on, due_time, deal_id, ...body } = request.postDataJSON();
      created.push({ action, due_on, due_time, deal_id, ...body });
      const failure = failures.shift();
      if (failure === "no answer") return route.abort();
      if (failure) {
        const message = "Escolha um responsável que faz parte da conta.";
        return route.fulfill({ status: 422, json: { error: { code: "validation", field: "assignee_id", message } } });
      }
      const data = { ...followUp("de-volta", action, 0), due_on, due_time };
      followUps = [data, ...followUps];
      return route.fulfill({ status: 201, json: { data } });
    }
    if (path === "follow-ups") {
      const [when, assignee] = [url.searchParams.get("when"), url.searchParams.get("assignee")];
      const wanted = { me: ana.id, nobody: undefined }[assignee ?? ""] ?? (assignee === "nobody" ? undefined : assignee);
      const rows = followUps
        .filter(({ due_on }) => {
          if (!when) return true;
          if (when === "until_today") return due_on <= day();
          return when === (due_on < day() ? "late" : due_on > day() ? "next" : "today");
        })
        .filter((row) => !assignee || row.assignee?.id === wanted);
      return route.fulfill({ json: list(url, rows) });
    }
    if (path.startsWith("follow-ups/")) {
      const [data] = followUps.filter((row) => row.id === id);
      followUps = followUps.filter((row) => row.id !== id);
      return route.fulfill({ json: { data } });
    }
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  return { created };
}

async function open(
  page: Page,
  path: string,
  width: number,
  colorScheme: "light" | "dark" = "light",
  reducedMotion: "reduce" | "no-preference" = "reduce",
) {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion });
  await page.goto(path);
}

const region = (page: Page, name: string) => page.getByRole("region", { name, exact: true });

for (const width of [320, 1280]) {
  test(`a completed follow-up gives its text to the next one, and its notice leads to the deal, at ${width}px`, async ({ page }) => {
    await serve(page);
    await open(page, "/agenda?ver=follow-ups", width);
    const complete = async (action: string) => {
      await page.getByRole("button", { name: `Concluir: ${action}`, exact: true }).click();
      return page.getByRole("dialog", { name: "Concluir follow-up" });
    };
    const first = await complete("Ligar para confirmar a visita de sábado");
    await first.getByRole("checkbox", { name: "Criar o próximo follow-up" }).click();
    await first.getByRole("button", { name: "Concluir" }).click();
    const next = page.getByRole("dialog", { name: "Novo follow-up" });
    const text = next.getByLabel("O que fazer?");
    await expect(text).toBeFocused();
    await expect(text).toHaveValue("Ligar para confirmar a visita de sábado");
    await expectAccessible(page, width);
    await page.keyboard.type("Levar a proposta");
    await expect(text).toHaveValue("Levar a proposta");
    await text.fill("Ligar para confirmar a visita de sábado");
    await page.keyboard.press("Escape");
    await expect(next).toBeHidden();

    await (await complete("Enviar a proposta")).getByRole("button", { name: "Concluir" }).click();
    const way = page.getByRole("link", { name: "Abrir negócio" });
    await expect(way).toBeInViewport({ ratio: 0.99 });
    if (width === 320) expect((await way.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    await expectAccessible(page, width);
    await way.click();
    await expect(page).toHaveURL("/negocios/negocio");
    await expect(way).toHaveCount(0);
  });
}

test.describe("a follow-up removed by mistake, by keyboard at 360px", () => {
  const action = "Ligar para confirmar a visita de sábado";
  const row = (page: Page, text: string) => page.getByRole("listitem").filter({ hasText: text });

  async function remove(page: Page) {
    await open(page, "/agenda?ver=follow-ups&responsavel=todos", 360);
    await page.getByRole("button", { name: `Editar: ${action}` }).press("Enter");
    await page.getByRole("button", { name: "Remover follow-up" }).press("Enter");
    const question = page.getByRole("alertdialog", { name: "Remover este follow-up?" });
    await expect(question).toContainText(`“${action}”. Data: Ontem. Depois de remover, você tem alguns segundos para desfazer.`);
    await expectAccessible(page, 360);
    await question.getByRole("button", { name: "Remover" }).press("Enter");
    await expect(page.getByText("Follow-up removido.")).toBeVisible();
    await expect(row(page, action)).toHaveCount(0);
    await expect(row(page, "Retomar a conversa")).toBeFocused();
  }

  // The notices are out of the order of Tab: Alt+T is the key of the library that goes to them.
  async function pressInNotice(page: Page, name: string) {
    const target = page.getByRole("button", { name, exact: true });
    await expect(target).toBeInViewport({ ratio: 0.99 });
    expect((await target.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    await page.keyboard.press("Alt+KeyT");
    const isThere = () => target.evaluate((button) => button === document.activeElement);
    for (let tabs = 0; tabs < 6 && !(await isThere()); tabs++) await page.keyboard.press("Tab");
    await expect(target).toBeFocused();
    await page.keyboard.press("Enter");
  }

  test("comes back once, also when the first answer is lost", async ({ page }) => {
    const { created } = await serve(page, { failures: ["no answer"] });
    await remove(page);
    await pressInNotice(page, "Desfazer");
    await expect(page.getByText(/^Não deu para confirmar se o follow-up voltou\. .* ele não vai repetir\.$/)).toBeVisible();
    await expect(row(page, "Retomar a conversa")).toBeFocused();
    await expectAccessible(page, 360);
    await pressInNotice(page, "Tentar de novo");
    await expect(page.getByText("O follow-up voltou para a lista.")).toBeVisible();
    await expect(row(page, action)).toHaveCount(1);
    await expect(row(page, "Retomar a conversa")).toBeFocused();
    expect(created).toHaveLength(2);
    expect(created[1]).toEqual(created[0]);
    expect(created[0]).toMatchObject({
      action,
      due_on: day(-1),
      due_time: null,
      assignee_id: ana.id,
      contact_id: "bia",
      deal_id: "negocio",
      action_id: expect.any(String),
    });
  });

  test("says why when the API refuses it", async ({ page }) => {
    const { created } = await serve(page, { failures: ["refused"] });
    await remove(page);
    await pressInNotice(page, "Desfazer");
    const why = page.getByText("O follow-up não voltou. Escolha um responsável que faz parte da conta.");
    await expect(why).toBeVisible();
    await expect(row(page, action)).toHaveCount(0);
    await expect(row(page, "Retomar a conversa")).toBeFocused();
    await expectAccessible(page, 360);
    await pressInNotice(page, "Fechar");
    await expect(why).toHaveCount(0);
    expect(created).toHaveLength(1);
  });
});

for (const [width, isLarge] of [[320, false], [320, true], [360, false], [1280, false]] as const) {
  test(`a visit of 10:00 is still of today at noon, at ${width}px ${isLarge ? "with the text at 200%" : "with the common text"}`, async ({ page }) => {
    if (isLarge) await largeText(page);
    await serve(page, { more: [followUp("visita", "Visita na Casa Exemplo", 0, { due_time: "10:00:00" })] });
    const check = () => (isLarge ? expectNothingLost(page) : expectAccessible(page, width));
    const visit = page.getByRole("listitem").filter({ hasText: "Visita na Casa Exemplo" });
    await open(page, "/agenda?ver=follow-ups", width);
    const today = region(page, "Hoje (2)");
    await expect(today.getByRole("listitem").filter({ hasText: "Visita na Casa Exemplo" })).toContainText("Passou da horaHoje às 10:00");
    await expect(today.getByText("Atrasado")).toHaveCount(0);
    await expect(region(page, "Atrasados (1)").getByText("Atrasado", { exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: "1 atrasado, ir para a lista" })).toBeVisible();
    await check();

    await page.goto("/");
    await expect(region(page, "Para hoje (3)")).toBeVisible();
    await expect(visit).toContainText("Passou da horaHoje às 10:00");
    await expect(visit.getByText("Atrasado")).toHaveCount(0);
    await check();

    await visit.getByRole("button", { name: /^Editar/ }).click();
    const sheet = page.getByRole("dialog", { name: "Editar follow-up" });
    await expect(sheet.getByLabel("Horário (opcional)")).toHaveAccessibleDescription("Este horário já passou. O follow-up fica em Hoje.");
    await expect(sheet.getByText("vai aparecer como atrasado")).toHaveCount(0);
    await check();
  });
}

for (const [place, path] of [["Início", "/"], ["the agenda", "/agenda?ver=follow-ups"]] as const) {
  for (const isLarge of [false, true]) {
    const size = isLarge ? "with the text of the browser at 200%" : "with the common text";
    test(`to write and to call in ${place} does not move Concluir, at 320px ${size}`, async ({ page }) => {
      if (isLarge) await largeText(page);
      const row = page.getByRole("listitem").filter({ hasText: "Ligar para confirmar a visita de sábado" });
      const complete = row.getByRole("button", { name: /^Concluir/ });
      const call = row.getByRole("link", { name: "Ligar: Bia Inventada", exact: true });
      const write = row.getByRole("link", { name: "Escrever no WhatsApp: Bia Inventada (abre em nova aba)" });
      // Where the button starts, from the corner of its follow-up.
      const start = async () => {
        await expect(complete).toBeVisible();
        await settled(page);
        const [button, item] = [(await complete.boundingBox())!, (await row.boundingBox())!];
        return [Math.round(button.x - item.x), Math.round(button.y - item.y)];
      };
      await serve(page, { reach: false });
      await open(page, path, 320);
      const before = await start();
      await expect(call).toHaveCount(0);

      await page.unrouteAll();
      await serve(page);
      await open(page, path, 320);
      await expect(call).toBeVisible();
      expect(await start()).toEqual(before);
      for (const link of [write, call]) {
        await link.scrollIntoViewIfNeeded();
        await expect(link).toBeInViewport({ ratio: 0.99 });
        expect((await link.boundingBox())!.height).toBeGreaterThanOrEqual(44);
      }
      const edit = row.getByRole("button", { name: /^Editar/ });
      if (!isLarge) return expectAccessible(page, 320);
      await expectNothingLost(page, edit);
      await edit.click();
      const remove = page.getByRole("button", { name: "Remover follow-up" });
      // The work of the day is not where a follow-up is removed.
      if (path === "/") {
        await expect(page.getByRole("dialog", { name: "Editar follow-up" })).toBeVisible();
        return expect(remove).toHaveCount(0);
      }
      await expectNothingLost(page, remove);
      await remove.click();
      await expectNothingLost(page, page.getByRole("alertdialog").getByRole("button", { name: "Remover" }));
    });
  }

  test(`the buttons of a follow-up are in one row in ${place}, with Editar beside the text, at 360px`, async ({ page }) => {
    await serve(page);
    await open(page, path, 360);
    const row = page.getByRole("listitem").filter({ hasText: "Ligar para confirmar a visita de sábado" });
    const boxOf = async (role: "button" | "link", name: RegExp) => (await row.getByRole(role, { name }).boundingBox())!;
    await expect(row.getByRole("link", { name: /^Ligar/ })).toBeVisible();
    await settled(page);
    const complete = await boxOf("button", /^Concluir/);
    for (const name of [/WhatsApp/, /^Ligar/]) expect((await boxOf("link", name)).y).toBe(complete.y);
    const edit = await boxOf("button", /^Editar/);
    expect(edit.height).toBeGreaterThanOrEqual(44);
    expect(edit.y + edit.height).toBeLessThanOrEqual(complete.y);
  });
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`Início has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page, { contacts: 0 });
      await open(page, "/", width, colorScheme);
      await expect(region(page, "Para hoje (2)").getByRole("button", { name: /^Editar/ })).toHaveCount(2);
      await expect(region(page, "Para hoje (2)").getByRole("button", { name: /^Remover/ })).toHaveCount(0);
      await expect(region(page, "Negócios parados (7)")).toBeVisible();
      await expect(region(page, "Aniversários de hoje (1)")).toBeVisible();
      await expect(page.getByText("Comece pelo primeiro cliente")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`the agenda has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, "/agenda?ver=follow-ups", width, colorScheme);
      await expect(region(page, "Próximos (23)")).toBeVisible();
      await expectAccessible(page, width);

      await page.getByRole("link", { name: "Aniversários" }).click();
      await expect(region(page, "Amanhã")).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`handing over has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, "/agenda?ver=follow-ups&responsavel=sem-responsavel", width, colorScheme);
      await expect(page.getByText("Estes follow-ups eram de quem saiu da conta.")).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Passar para…: Retomar a conversa" }).click();
      await expect(page.getByRole("radio", { name: caio.name })).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`failed blocks, without the empty ones, have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await page.route("**/api/follow-ups?*", (route) => route.fulfill({ status: 404, json: {} }));
      // Without any customer Início shows no block at all.
      await page.route("**/api/contacts?*", (route) => {
        const total = route.request().url().includes("arrival=") ? 0 : 1;
        return route.fulfill({ json: { data: [], meta: { page: 1, per_page: 1, total } } });
      });
      await open(page, "/", width, colorScheme);
      await expect(page.getByText("Não foi possível carregar.")).toBeVisible();
      await expect(page.getByRole("heading", { name: /^(Negócios parados|Aniversários)/ })).toHaveCount(0);
      await expectAccessible(page, width);
      await page.goto("/agenda?ver=follow-ups");
      await expect(page.getByText("Não foi possível carregar sua agenda.")).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the open proposals say which one expired, at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      const user: Schemas["CurrentUserDto"] = { ...owner, proposals_enabled: true, proposals_on_home_enabled: true };
      await page.route("**/api/me", (route) => route.fulfill({ json: { data: user } }));
      const proposals: Schemas["OpenProposalDto"][] = (["open", "expired"] as const).map((status) => ({
        id: status,
        customer_name: "Visitante Inventado de Nome Bastante Comprido",
        amount_cents: 40_000_000,
        deal: { id: status, property_title: null },
        proposal: { made_by: "buyer", valid_until: status === "open" ? "2026-12-23" : "2026-12-20", status },
      }));
      await page.route("**/api/proposals/open?*", (route) =>
        route.fulfill({ json: { data: proposals, meta: { page: 1, per_page: 5, total: proposals.length } } }),
      );
      await open(page, "/", width, colorScheme);
      const block = region(page, "Propostas abertas (2)");
      await expect(block.getByRole("listitem").first()).toContainText("Aberta. Prazo: até 23/12/2026");
      await expect(block.getByRole("listitem").nth(1)).toContainText("Prazo vencido em 20/12/2026");
      await expectAccessible(page, width);
    });

    test(`who wrote through the site is above the day, at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page, { leads: newLeads });
      await open(page, "/", width, colorScheme);
      const block = region(page, "Contatos novos pelo site (6)");
      await expect(block.getByRole("listitem")).toHaveCount(5);
      await expect(block.getByRole("listitem").first()).toContainText("Espera há 2 dias");
      const today = region(page, "Para hoje (2)");
      await expect(today).toBeVisible();
      expect((await block.boundingBox())!.y).toBeLessThan((await today.boundingBox())!.y);
      await expectAccessible(page, width);
      await block.getByRole("button", { name: "Mostrar mais" }).press("Enter");
      await expect(block.getByRole("listitem").nth(5)).toBeFocused();
      await expect(block.getByRole("listitem").nth(5)).toContainText("Espera há menos de 1 minuto");
      await page.keyboard.press("Tab");
      await expect(block.getByRole("link", { name: "Apartamento Exemplo 5" })).toBeFocused();
    });
  }
}

for (const reducedMotion of ["reduce", "no-preference"] as const) {
  test(`the day waits for a quick answer about who wrote through the site, with motion ${reducedMotion}`, async ({ page }) => {
    await serve(page, { leads: newLeads });
    await page.route(/\/api\/deals\?.*new_leads/, async (route) => {
      await new Promise((resolve) => setTimeout(resolve, 300));
      return route.fallback();
    });
    // In every frame: whether the day was ever seen without the block that would push it.
    await page.addInitScript(() => {
      const look = () => {
        const titles = [...document.querySelectorAll("section h2")];
        const today = titles.find((title) => title.textContent?.startsWith("Para hoje"));
        const isAlone = !titles.some((title) => title.textContent?.startsWith("Contatos novos"));
        if (today && isAlone && getComputedStyle(today).visibility === "visible") document.documentElement.dataset.seenAlone = "";
        requestAnimationFrame(look);
      };
      requestAnimationFrame(look);
    });
    await open(page, "/", 360, "light", reducedMotion);
    await expect(region(page, "Contatos novos pelo site (6)")).toBeVisible();
    await expect(region(page, "Para hoje (2)")).toBeVisible();
    await expect(page.locator("html")).not.toHaveAttribute("data-seen-alone");
  });

  test(`the day shows without an answer about who wrote through the site, with motion ${reducedMotion}`, async ({ page }) => {
    await serve(page, { leads: newLeads });
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    await page.route(/\/api\/deals\?.*new_leads/, async (route) => {
      await held;
      return route.fallback();
    });
    await open(page, "/", 360, "light", reducedMotion);
    await expect(region(page, "Para hoje (2)")).toBeVisible();
    const leads = region(page, "Contatos novos pelo site (6)");
    await expect(leads).toHaveCount(0);
    answer();
    await expect(leads).toBeVisible();
  });
}

test("who wrote through the site fits at 320px with the text at 200%", async ({ page }) => {
  await largeText(page);
  await serve(page, { leads: newLeads });
  await open(page, "/", 320);
  await expect(region(page, "Contatos novos pelo site (6)")).toBeVisible();
  await expectNothingLost(page);
});

for (const width of [320, 1280]) {
  test(`a quiet day has the next follow-up, and leaves no empty column at ${width}px`, async ({ page }) => {
    await serve(page);
    const none = { data: [], meta: { page: 1, per_page: 20, total: 0 } };
    await page.route("**/api/contacts/birthdays?*", (route) => route.fulfill({ json: none }));
    await page.route("**/api/follow-ups?*", (route) => {
      const data = route.request().url().includes("until_today") ? [] : [followUp("depois", "Levar o contrato", 2)];
      return route.fulfill({ json: { data, meta: { page: 1, per_page: 1, total: data.length } } });
    });
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    await page.route("**/api/deals?*", async (route) => {
      await held;
      await route.fulfill({ json: { ...none, counts: dealCounts([]) } });
    });
    await open(page, "/", width);
    const today = region(page, "Para hoje (0)");
    await expect(today.getByText("O próximo:")).toBeVisible();
    await expect(today.getByRole("button", { name: "Concluir: Levar o contrato" })).toBeVisible();
    const before = (await today.boundingBox())!;
    release();
    if (width === 320) {
      await expect(page.locator("[data-loading]")).toHaveCount(0);
      expect((await today.boundingBox())!.width).toBe(before.width);
    } else {
      // Half of the page while something may come beside it, and then up to the width of a comfortable line.
      expect(before.width).toBeLessThan(560);
      await expect.poll(async () => (await today.boundingBox())!.width).toBeGreaterThan(700);
      const after = (await today.boundingBox())!;
      expect(after.width).toBeLessThanOrEqual(768);
      expect(after.x).toBe(before.x);
    }
    await expectAccessible(page, width);
  });
}

test("follow-ups are completed on Início by keyboard, with the focus on the next one", async ({ page }) => {
  await serve(page);
  await open(page, "/", 360);
  await page.getByRole("button", { name: "Concluir: Enviar a proposta" }).press("Enter");
  await page.getByRole("dialog", { name: "Concluir follow-up" }).getByRole("button", { name: "Concluir" }).press("Enter");
  await expect(region(page, "Para hoje (1)")).toBeVisible();
  await expect(page.getByRole("listitem").filter({ hasText: "Ligar para confirmar a visita de sábado" })).toBeFocused();
  await page.getByRole("link", { name: "Ver agenda" }).press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: "Agenda" })).toBeFocused();
});

for (const isLarge of [false, true]) {
  test(`five late ones do not hide the visit of today, at 320px ${isLarge ? "with the text at 200%" : "with the common text"}`, async ({ page }) => {
    if (isLarge) await largeText(page);
    // With the one that is always there, five of yesterday.
    await serve(page, { late: 4 });
    await open(page, "/", 320);
    const today = region(page, "Para hoje (6)");
    await expect(today.getByRole("listitem")).toHaveCount(4);
    await expect(today.getByRole("listitem").first()).toContainText("Enviar a proposta");
    await expect(today.getByRole("link", { name: "Ver agenda (mais 2)" })).toBeVisible();
    if (isLarge) return expectNothingLost(page);
    // Without scrolling.
    await expect(today.getByRole("button", { name: "Concluir: Enviar a proposta" })).toBeInViewport({ ratio: 0.99 });
    await expectAccessible(page, 320);
  });
}

test("today comes before the late ones, and their line takes there by keyboard at 360px", async ({ page }) => {
  // With the one that is always there, six late.
  await serve(page, { late: 5 });
  await open(page, "/agenda?ver=follow-ups", 360);
  const visit = page.getByRole("button", { name: "Concluir: Enviar a proposta" });
  await expect(visit).toBeInViewport({ ratio: 0.99 });
  await page.getByRole("button", { name: "6 atrasados, ir para a lista" }).press("Enter");
  const late = region(page, "Atrasados (6)");
  await expect(late.getByRole("heading")).toBeFocused();
  await expect(late.getByRole("heading")).toBeInViewport();
  await page.keyboard.press("Tab");
  await expect(late.getByRole("listitem").first().locator(":focus")).toHaveCount(1);
  await expectAccessible(page, 360);
});

test("the line of the late ones fits at 320px with the text at 200%", async ({ page }) => {
  await largeText(page);
  await serve(page, { late: 5 });
  await open(page, "/agenda?ver=follow-ups", 320);
  await expect(page.getByRole("button", { name: "6 atrasados, ir para a lista" })).toBeVisible();
  await expectNothingLost(page);
});

test("switching the view keeps the focus and the person, and more items take the focus", async ({ page }) => {
  await serve(page);
  await open(page, `/agenda?ver=follow-ups&responsavel=${ana.id}`, 1280);
  await expect(page.getByRole("combobox", { name: "De quem" })).toHaveValue("meus");
  await page.getByRole("combobox", { name: "De quem" }).selectOption("todos");
  await expect(page.getByText("27 follow-ups.")).toBeAttached();
  const birthdaysLink = page.getByRole("link", { name: "Aniversários" });
  await birthdaysLink.press("Enter");
  await expect(page).toHaveURL("/agenda?ver=aniversarios&responsavel=todos");
  await expect(page.getByText("3 aniversários.")).toBeAttached();
  await expect(birthdaysLink).toBeFocused();
  await page.getByRole("link", { name: "Follow-ups" }).press("Enter");
  await expect(page).toHaveURL("/agenda?ver=follow-ups&responsavel=todos");
  await expect(page.getByRole("combobox", { name: "De quem" })).toHaveValue("todos");
  const next = region(page, "Próximos (23)");
  await expect(next.getByRole("listitem")).toHaveCount(5);
  await page.getByRole("button", { name: "Mostrar mais 15" }).press("Enter");
  await expect(next.getByRole("listitem").nth(5)).toBeFocused();
  await page.getByRole("button", { name: "Carregar mais" }).press("Enter");
  await expect(page.getByRole("listitem").filter({ hasText: "Conversa 20" })).toBeFocused();
});

for (const width of [360, 1280]) {
  test(`late ones come 20 at a time, with today in sight and none skipped at ${width}px`, async ({ page }) => {
    await serve(page, { late: 44 });
    await open(page, "/agenda?ver=follow-ups", width);
    const late = region(page, "Atrasados (45)");
    await expect(late.getByRole("listitem")).toHaveCount(20);
    await expect(region(page, "Hoje (1)")).toBeVisible();
    await expectAccessible(page, width);
    await page.getByRole("button", { name: "Concluir: Retorno 3", exact: true }).press("Enter");
    await page.getByRole("dialog", { name: "Concluir follow-up" }).getByRole("button", { name: "Concluir" }).press("Enter");
    const left = region(page, "Atrasados (44)");
    await expect(left.getByRole("listitem")).toHaveCount(20);
    await expect(left.getByRole("listitem").filter({ hasText: "Retorno 4" })).toBeFocused();
    await page.getByRole("button", { name: "Carregar mais atrasados" }).press("Enter");
    await expect(left.getByRole("listitem").nth(20)).toBeFocused();
    await expect(left.getByRole("listitem")).toHaveCount(40);
    await page.getByRole("button", { name: "Carregar mais atrasados" }).press("Enter");
    await expect(left.getByRole("listitem")).toHaveCount(44);
    const shown = await left.getByRole("button", { name: /^Concluir: Retorno/ }).evaluateAll((all) => all.map((button) => button.getAttribute("aria-label")));
    expect(shown).toEqual(Array.from({ length: 44 }, (_, index) => `Concluir: Retorno ${index}`).filter((name) => !name.endsWith(" 3")));
  });
}

test("a failure to bring more keeps the focus of who uses the keyboard, until the first new one", async ({ page }) => {
  await serve(page);
  const secondPage = /\/api\/follow-ups\?(.*&)?page=2(&|$)/;
  let fails = true;
  await page.route(secondPage, (route) =>
    fails ? route.fulfill({ status: 404, json: {} }) : route.fallback(),
  );
  await open(page, "/agenda?ver=follow-ups", 360);
  await page.getByRole("button", { name: "Mostrar mais 15" }).press("Enter");
  const more = page.getByRole("button", { name: "Carregar mais" });
  await more.focus();
  await page.keyboard.press("Enter");
  const again = page.getByRole("alert").filter({ hasText: "Não foi possível carregar mais." }).getByRole("button");
  await expect(again).toBeFocused();
  // A link half under the bar on top would be measured by the half that shows.
  await page.evaluate(() => window.scrollTo(0, 0));
  await expectAccessible(page, 360);
  const refused = page.waitForResponse((response) => secondPage.test(response.url()));
  await page.keyboard.press("Enter");
  await refused;
  await expect(again).toBeFocused();
  fails = false;
  await page.keyboard.press("Enter");
  await expect(page.getByRole("listitem").filter({ hasText: "Conversa 20" })).toBeFocused();
  await expect(again).toBeHidden();
});

test("the agenda is closed to who cannot read customers", async ({ page }) => {
  await page.route("**/api/me", (route) =>
    route.fulfill({ json: { data: { ...owner, workspace: { ...owner.workspace, permissions: [] } } } }),
  );
  await open(page, "/agenda?ver=follow-ups", 360);
  await expect(page.getByText("Você não tem permissão para ver esta página.")).toBeVisible();
  await page.goto("/");
  await expect(page.getByText("Disponível em breve")).toBeVisible();
});

for (const width of [360, 1280]) {
  test(`leaving a half-typed time for Salvar moves nothing at ${width}px`, async ({ page }) => {
    await serve(page);
    await open(page, "/agenda?ver=follow-ups", width);
    await page.getByRole("button", { name: "Novo follow-up" }).click();
    const save = page.getByRole("dialog").getByRole("button", { name: "Salvar" });
    await save.click();
    await page.getByLabel("O que fazer?").fill("Ligar para confirmar");
    await page.getByLabel("Horário (opcional)").focus();
    await page.keyboard.type("09");
    await clickLeavingTheField(page, save);
  });
}

test("a follow-up with an hour is told with one sound on another page, leads to the agenda and does not repeat", async ({ page }) => {
  await page.addInitScript(() => {
    const { start } = OscillatorNode.prototype;
    OscillatorNode.prototype.start = function (when) {
      document.documentElement.dataset.notes = String(Number(document.documentElement.dataset.notes ?? 0) + 1);
      start.call(this, when);
    };
  });
  await page.clock.install({ time: new Date(`${day()}T15:00:00Z`) });
  const row = followUp("proposta", "Enviar a proposta", 0, { due_time: "12:20" });
  await page.route(/\/api\/follow-ups\?/, (route) =>
    route.fulfill({ json: { data: [row], meta: { page: 1, per_page: 100, total: 1 } } }),
  );
  await page.route(/\/api\/members\?/, (route) =>
    route.fulfill({ json: { data: [], meta: { page: 1, per_page: 100, total: 0 } } }),
  );
  await open(page, "/configuracoes/avisos", 360);
  await page.getByRole("button", { name: "Ativar avisos com som" }).click();
  await expect(page.getByText("O som tocou agora.")).toBeVisible();
  await expectAccessible(page, 360);
  await page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: "Início" }).click();
  const title = page.getByRole("heading", { level: 1, name: "Início" });
  await expect(title).toBeFocused();
  const notes = page.locator("html");
  await expect(notes).toHaveAttribute("data-notes", "2");

  await page.clock.runFor("10:30");
  const notice = page.getByText("Daqui a pouco, às 12:20");
  await expect(notice).toBeVisible();
  await expect(notes).toHaveAttribute("data-notes", "4");
  await expect(title).toBeFocused();
  const way = page.getByRole("link", { name: "Ver na agenda" });
  expect((await way.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await expectAccessible(page, 360);

  await page.reload();
  await expect(page.getByRole("heading", { level: 1, name: "Início" })).toBeVisible();
  await page.clock.runFor(30_000);
  await expect(notice).toHaveCount(0);

  await page.clock.runFor("10:00");
  await expect(page.getByText("Marcado para 12:20")).toBeVisible();
  await way.click();
  await expect(page).toHaveURL("/agenda?ver=follow-ups");
  await expect(way).toHaveCount(0);
});

for (const permission of ["granted", "denied", "unsupported"] as const) {
  test(`the notices with the site closed, with the browser ${permission}`, async ({ page }) => {
    // No push service answers in a test: only the browser is made up, never the page.
    await page.addInitScript((permission) => {
      const replace = (target: object, name: string, value: unknown) =>
        Object.defineProperty(target, name, { configurable: true, value });
      if (permission === "unsupported") return void Reflect.deleteProperty(window, "PushManager");
      let kept: object | null = null;
      const pushManager = {
        getSubscription: async () => kept,
        subscribe: async () =>
          (kept = {
            // The bytes of "AAAA", the key that the simulation of the API gives.
            options: { applicationServerKey: new Uint8Array(3).buffer },
            toJSON: () => ({ endpoint: "https://push.example.com/a", keys: { p256dh: "key", auth: "secret" } }),
            unsubscribe: async () => {
              kept = null;
              return true;
            },
          }),
      };
      const worker = { pushManager };
      replace(navigator, "serviceWorker", {
        register: async () => worker,
        ready: Promise.resolve(worker),
        getRegistration: async () => worker,
      });
      replace(Notification, "permission", permission);
      replace(Notification, "requestPermission", async () => permission);
    }, permission);
    let isOn = false;
    const sent: unknown[] = [];
    await page.route("**/api/me/push-device", (route) => {
      const method = route.request().method();
      if (method === "GET") return route.fulfill({ json: { data: { public_key: "AAAA", is_on: isOn } } });
      isOn = method === "PUT";
      if (isOn) sent.push(route.request().postDataJSON());
      return route.fulfill({ status: 204 });
    });
    await open(page, "/configuracoes/avisos", 360);
    const card = region(page, "Com o Imobflix fechado");
    await expect(card.getByText("No iPhone e no iPad, só com o Imobflix aberto pela tela de início")).toBeVisible();
    const turnOn = card.getByRole("button", { name: "Ligar neste aparelho", exact: true });
    const turnOff = card.getByRole("button", { name: "Desligar neste aparelho" });
    if (permission === "unsupported") {
      await expect(card.getByText("este navegador não recebe esses avisos")).toBeVisible();
      await expect(card.getByRole("button")).toHaveCount(0);
    } else {
      await turnOn.click();
    }
    if (permission === "denied") {
      await expect(card.getByRole("status")).toContainText("O navegador não permitiu os avisos.");
      await expect(turnOn).toBeVisible();
    }
    if (permission === "granted") {
      await expect(card.getByRole("status")).toHaveText("Avisos ligados neste aparelho.");
      expect(sent).toEqual([{ endpoint: "https://push.example.com/a", p256dh: "key", auth: "secret" }]);
      await expectAccessible(page, 360);
      await turnOff.click();
      await expect(card.getByRole("status")).toHaveText("Avisos desligados neste aparelho.");
      await expect(turnOn).toBeVisible();
      expect(isOn).toBe(false);
    }
    expect(sent).toHaveLength(permission === "granted" ? 1 : 0);
    await expectAccessible(page, 360);
  });
}
