import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { asAgency, expect, test } from "./test";

type Schemas = components["schemas"];

const today = "2026-12-22";
const ana = { id: "0193e0a0-0000-7000-8000-00000000000a", name: "Ana Exemplo" };

const followUp = (id: string, action: string, due_on: string, due_time: string | null, more = {}): Schemas["FollowUpDto"] => ({
  id,
  action,
  due_on,
  due_time,
  contact: { id: "bia", name: "Bia Inventada de Nome Bastante Comprido", whatsapp: "+5562999990000" },
  deal: { id: "negocio", property_title: "Casa Exemplo" },
  assignee: ana,
  ...more,
});

const followUps = [
  followUp("feito", "Confirmar os documentos", "2026-12-21", "09:00", { is_completed: true }),
  followUp("atrasado", "Enviar a tabela", "2026-12-21", null),
  followUp("cedo", "Ligar para confirmar", today, "10:00"),
  followUp("visita", "Visita: Casa Exemplo no Residencial Inventado", today, "15:00", { visit: { property_id: null, property_code: null, note: null } }),
  followUp("junto", "Levar as chaves", "2026-12-23", "15:00"),
  followUp("junto-2", "Buscar o contrato", "2026-12-23", "15:20"),
  followUp("ano-novo", "Retomar a conversa", "2027-01-02", null),
  ...["a", "b", "c"].map((id) => followUp(`cheio-${id}`, `Reunião ${id}`, "2027-01-13", null)),
];
const birthday: Schemas["BirthdayDto"] = {
  id: "caio",
  name: "Caio Inventado",
  whatsapp: "+5562999990000",
  birth_date: "1984-12-22",
  birthday_on: today,
  turns: 42,
};

// The page stands still at noon of `today`.
async function serve(page: Page) {
  await page.clock.setFixedTime(new Date(`${today}T15:00:00Z`));
  const list = (data: unknown[]) => ({ data, meta: { page: 1, per_page: 100, total: data.length } });
  await page.route(/\/api\/members(\?.*)?$/, (route) =>
    route.fulfill({ json: list([{ ...ana, email: null, role: "owner", finance_granted: false, is_current_user: true }]) }),
  );
  const isIn = (url: string, day: string) => {
    const query = new URL(url).searchParams;
    return day >= (query.get("from") ?? day) && day <= (query.get("to") ?? day);
  };
  await page.route(/\/api\/follow-ups\?.*$/, (route) => {
    const url = route.request().url();
    const isOfNobody = url.includes("assignee=nobody");
    return route.fulfill({ json: list(isOfNobody ? [] : followUps.filter(({ due_on }) => isIn(url, due_on))) });
  });
  await page.route(/\/api\/contacts\/birthdays\?.*$/, (route) =>
    route.fulfill({ json: list([birthday].filter(({ birthday_on }) => isIn(route.request().url(), birthday_on))) }),
  );
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name });
const title = (page: Page, name: string) => page.getByRole("heading", { level: 2, name });

for (const colorScheme of ["light", "dark"] as const) {
  test(`the week on a computer, by mouse and by keyboard, ${colorScheme}`, async ({ page }) => {
    await serve(page);
    await open(page, "/agenda", 1280, colorScheme);
    await expect(title(page, "20 a 26 de dezembro de 2026")).toBeVisible();
    const early = button(page, /^10:00, Passou da hora, Ligar para confirmar/);
    const visit = button(page, /^15:00, Visita: Casa Exemplo/);
    await expect(early).toBeVisible();
    await expect(button(page, /^Atrasado, Enviar a tabela/)).toBeVisible();
    await expect(page.getByRole("link", { name: /^Aniversário: Caio Inventado/ })).toBeVisible();
    await expectAccessible(page, 1280);

    // Noon is between the two.
    const line = (await page.locator("[data-now]").boundingBox())!;
    expect(line.y).toBeGreaterThan((await early.boundingBox())!.y);
    expect(line.y).toBeLessThan((await visit.boundingBox())!.y);
    const [first, second] = [(await button(page, /Levar as chaves/).boundingBox())!, (await button(page, /Buscar o contrato/).boundingBox())!];
    expect(first.x + first.width).toBeLessThanOrEqual(second.x + 1);

    const thursday = page.locator('[data-day="2026-12-24"]');
    const box = (await thursday.boundingBox())!;
    // The middle of the third hour from 07:00.
    await thursday.click({ position: { x: box.width / 2, y: (box.height / 14) * 2.5 } });
    const sheet = page.getByRole("dialog", { name: "Novo follow-up" });
    await expect(sheet.getByLabel("Data", { exact: true })).toHaveValue("2026-12-24");
    await expect(sheet.getByLabel("Horário (opcional)")).toHaveValue("09:00");
    await page.keyboard.press("Escape");
    await expect(sheet).toBeHidden();
    await expect(title(page, "20 a 26 de dezembro de 2026")).toBeFocused();

    await visit.press("Enter");
    const edit = page.getByRole("dialog", { name: "Editar visita" });
    await expect(edit.getByLabel("Horário")).toHaveValue("15:00");
    await page.keyboard.press("Escape");
    await expect(edit).toBeHidden();
    await expect(visit).toBeFocused();

    await button(page, "Próxima semana").press("Enter");
    await expect(title(page, "27 de dezembro de 2026 a 2 de janeiro de 2027")).toBeVisible();
    await expect(page).toHaveURL("/agenda?data=2026-12-29");
    await expect(button(page, /Retomar a conversa/)).toBeVisible();

    await button(page, "Mês").press("Enter");
    await expect(title(page, "dezembro de 2026")).toBeVisible();
    await expect(button(page, /Enviar a tabela/)).toBeVisible();
    await expectAccessible(page, 1280);
    await page.getByRole("button", { name: "terça-feira, 22 de dezembro de 2026: ver o dia", exact: true }).press("Enter");
    await expect(title(page, "terça-feira, 22 de dezembro de 2026")).toBeFocused();
  });

  test(`the day and the month on a phone, ${colorScheme}`, async ({ page }) => {
    await serve(page);
    await open(page, "/agenda", 360, colorScheme);
    await expect(title(page, "terça-feira, 22 de dezembro de 2026")).toBeVisible();
    const visit = button(page, /^15:00, Visita: Casa Exemplo/);
    await expect(visit).toBeVisible();
    expect((await visit.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    await expectAccessible(page, 360);

    await button(page, "Mês").click();
    await expect(button(page, "Concluir: Ligar para confirmar")).toBeVisible();
    await expectAccessible(page, 360);
    await button(page, "segunda-feira, 21 de dezembro de 2026, 2 compromissos").click();
    const list = page.getByRole("region", { name: "segunda-feira, 21 de dezembro de 2026" });
    await expect(list.getByRole("link", { name: /^09:00, Concluído/ })).toHaveAttribute("href", "/negocios/negocio");
    await expect(list.getByRole("button", { name: "Concluir: Enviar a tabela" })).toBeVisible();

    await button(page, "Semana").click();
    await expect(title(page, "20 a 26 de dezembro de 2026")).toBeVisible();
    await expect(button(page, /Enviar a tabela/)).toBeVisible();
    await expectAccessible(page, 360);
  });
}

// The size of the window of a small notebook, and a month of six weeks.
for (const [path, isAgency] of [
  ["/agenda?visao=mes&data=2027-01-10", false],
  ["/agenda?visao=mes&data=2027-01-10", true],
  ["/agenda?visao=semana", false],
  ["/agenda?visao=dia", false],
] as const) {
  test(`the page does not roll in ${path}${isAgency ? " of an agency" : ""}, and the notices open in a popup`, async ({ page }) => {
    await serve(page);
    if (isAgency) await asAgency(page);
    await page.route("**/api/me/push-device", (route) =>
      route.fulfill({ json: { data: { public_key: "AAAA", is_on: false } } }),
    );
    await page.setViewportSize({ width: 1280, height: 750 });
    await page.goto(path);
    await expect(page.getByRole("region", { name: "Calendário" })).toHaveAttribute("aria-busy", "false");
    if (path.includes("mes")) await expect(button(page, /^\+2 em quarta-feira, 13 de janeiro de 2027/)).toBeVisible();
    if (isAgency) await expect(page.getByLabel("De quem")).toBeVisible();
    const rolls = () => page.evaluate(() => document.documentElement.scrollHeight - window.innerHeight);
    expect(await rolls()).toBeLessThanOrEqual(0);
    await expect(page.getByText("Com o Imobflix fechado")).toHaveCount(0);
    await button(page, "Avisos da agenda: desligados").click();
    const popup = page.getByRole("dialog", { name: "Avisos da agenda" });
    await expect(popup.getByRole("region", { name: "Com o Imobflix fechado" })).toBeVisible();
    expect(await rolls()).toBeLessThanOrEqual(0);
    await expectAccessible(page, 1280);
  });
}

for (const [name, path] of [["day", "/agenda"], ["month", "/agenda?visao=mes"]] as const) {
  test(`the ${name} fits at 320px with the text at 200%`, async ({ page }) => {
    await largeText(page);
    await serve(page);
    await page.goto(path);
    await expect(button(page, /Ligar para confirmar/).first()).toBeVisible();
    await expectNothingLost(page);
  });
}
