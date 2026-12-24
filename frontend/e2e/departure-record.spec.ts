import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { asAgency, expect, test } from "./test";

type Schemas = components["schemas"];

const id = "0193e0a0-0000-7000-8000-0000000000a1";
const longName = "Caio Teste de Sobrenome Bastante Comprido ".repeat(3).trim();
const property = "Apartamento Exemplo ".repeat(8).trim();
const held: Schemas["SettledDealDto"] = {
  deal_id: "retido",
  property_title: property,
  customer_name: "Bia I.",
  is_seen: true,
  has_left: false,
  takes_commission: true,
  hold: { state: "in_progress", until: "2099-03-20", ended_on: null, reasons: ["proposal"] },
  in_agency: { can_open: true, has_assignee: false },
  commission: { id: "comissao", value: { amount_cents: 910_000 }, recorded_on: "2026-12-21", answer: null, answered_on: null },
  contest: null,
  contestable: null,
};
const lost: Schemas["SettledDealDto"] = {
  ...held,
  deal_id: "perdido",
  takes_commission: false,
  hold: null,
  commission: null,
  contestable: { reason: "lost", on: "2026-12-10" },
};
const contest = { contested_on: "2026-12-22", reason: "Eu levei a proposta. ".repeat(20), asked: null, answer: null, answered_on: null };
const mine: Schemas["MyDepartureDto"] = {
  id, agency_name: longName, left_on: "2026-12-20", was_removed: false, hold_days: 90, held_deals: 1, commissions_to_answer: 1, without_commission: 0,
};
const theirs: Schemas["MemberDepartureDto"] = {
  id, member_name: longName, left_on: "2026-12-20", was_removed: true, ended_by_name: "Ana Exemplo", hold_days: 90, held_deals: 1, without_commission: 1, contests_to_answer: 1,
};

async function serve(page: Page) {
  await asAgency(page);
  const list = (data: unknown[]) => ({ data, meta: { page: 1, per_page: 20, total: data.length } });
  await page.route("**/api/departures?*", (route) => route.fulfill({ json: list([mine]) }));
  await page.route(`**/api/departures/${id}`, (route) => route.fulfill({ json: { data: mine, deals: [held, lost] } }));
  await page.route("**/api/member-departures?*", (route) => route.fulfill({ json: list([theirs]) }));
  await page.route(`**/api/member-departures/${id}`, (route) =>
    route.fulfill({
      json: {
        data: theirs,
        deals: [{ ...held, contest }, { ...lost, contest: { ...contest, reason: null, asked: { percentage: "2.5000" } } }],
      },
    }),
  );
}

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`${width}px ${colorScheme}`, () => {
      test.beforeEach(async ({ page }) => {
        await serve(page);
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      });

      test("the person reads their departure and contests a deal", async ({ page }) => {
        await page.goto("/configuracoes/seguranca/saidas");
        await expect(page.getByText("1 coisa esperando você")).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("link", { name: /^Ver saída de/ }).click();
        await page.getByRole("button", { name: "Comissão para responder: Bia I." }).click();
        await expect(page.getByRole("region", { name: "Negócios retidos" }).getByRole("heading", { level: 3 })).toBeFocused();
        await expectAccessible(page, width);
        await page.getByRole("button", { name: /^Contestar e pedir comissão/ }).click();
        await page.getByRole("radio", { name: "Porcentagem dos honorários" }).click();
        await expect(page.getByLabel("Porcentagem", { exact: true })).toBeVisible();
        await expectAccessible(page, width);
      });

      test("the agency reads who left and answers", async ({ page }) => {
        await page.goto("/configuracoes/membros/saidas");
        await expect(page.getByText("Contestação para responder")).toBeVisible();
        await expectAccessible(page, width);
        await page.getByRole("link", { name: /^Ver saída de/ }).click();
        await expect(page.getByRole("region", { name: "Contestações" })).toContainText("O texto não foi guardado");
        await expectAccessible(page, width);
        await page.getByRole("button", { name: /^Alterar comissão/ }).click();
        await expect(page.getByRole("dialog", { name: "Alterar comissão" })).toBeVisible();
        await expectAccessible(page, width);
      });
    });
  }
}

const recordPath = `/configuracoes/membros/saidas/${id}`;

async function typeCommission(page: Page, value: string) {
  await page.getByRole("radio", { name: "Valor", exact: true }).click();
  await page.getByLabel("Valor em reais").fill(value);
}

test("an answer that is late leaves the sheet of another deal open, with what was typed", async ({ page }) => {
  await serve(page);
  const deals = [{ ...held, commission: null }, { ...held, deal_id: "outro", customer_name: "Davi T.", commission: null }];
  await page.route(`**/api/member-departures/${id}`, (route) => route.fulfill({ json: { data: theirs, deals } }));
  let release = () => {};
  const waiting = new Promise<void>((resolve) => (release = resolve));
  await page.route("**/deals/retido/commission", async (route) => {
    await waiting;
    await route.fulfill({ status: 204 });
  });
  await page.goto(recordPath);
  await page.getByRole("button", { name: "Registrar comissão: Bia I." }).click();
  await typeCommission(page, "100,00");
  const sent = page.waitForRequest("**/deals/retido/commission");
  await page.getByRole("button", { name: "Salvar" }).click();
  await sent;
  await page.getByRole("button", { name: "Cancelar" }).click();
  await page.getByRole("button", { name: "Descartar" }).click();
  await page.getByRole("button", { name: "Registrar comissão: Davi T." }).click();
  await typeCommission(page, "200,00");
  release();
  const notice = page.getByText("Comissão registrada.", { exact: true });
  await expect(notice).toBeVisible();
  // A sheet that closes stays for a moment: it is only sure to be open once the notice is gone.
  await expect(notice).toBeHidden({ timeout: 15_000 });
  await expect(page.getByRole("dialog", { name: "Registrar comissão" })).toBeVisible();
  await expect(page.getByLabel("Valor em reais")).toHaveValue("200,00");
});

test("a commission that another person recorded is shown first, and only the second save replaces it", async ({ page }) => {
  await serve(page);
  let commission: Schemas["SettledDealDto"]["commission"] = null;
  const sent: Schemas["RecordCommissionBody"][] = [];
  await page.route(`**/api/member-departures/${id}`, (route) =>
    route.fulfill({ json: { data: theirs, deals: [{ ...held, commission }] } }),
  );
  await page.route("**/deals/retido/commission", (route) => {
    const body: Schemas["RecordCommissionBody"] = route.request().postDataJSON();
    sent.push(body);
    if (body.replaces_id === commission?.id) return route.fulfill({ status: 204 });
    const message = "Outra pessoa mudou esta comissão. Confira antes de salvar.";
    return route.fulfill({ status: 409, json: { error: { code: "refused", field: null, message } } });
  });
  await page.goto(recordPath);
  await page.getByRole("button", { name: "Registrar comissão: Bia I." }).click();
  await typeCommission(page, "100,00");
  commission = { id: "outra", value: { amount_cents: 200_000 }, recorded_on: "2026-12-22", answer: null, answered_on: null };
  await page.getByRole("button", { name: "Salvar" }).click();
  const sheet = page.getByRole("dialog", { name: "Alterar comissão" });
  await expect(sheet.getByText(/^Agora ela é R\$\s2\.000,00 · esperando resposta\. Se você salvar, a sua entra no lugar\.$/)).toBeVisible();
  await expect(sheet.getByLabel("Valor em reais")).toHaveValue("100,00");
  const typed = { commission: { amount_cents: 10_000 } };
  expect(sent).toEqual([{ ...typed, replaces_id: null }]);
  await sheet.getByRole("button", { name: "Salvar" }).click();
  await expect(page.getByText("Comissão registrada.", { exact: true })).toBeVisible();
  await expect(sheet).toBeHidden();
  expect(sent).toEqual([{ ...typed, replaces_id: null }, { ...typed, replaces_id: "outra" }]);
});

test("a tab that only opened Segurança keeps what is typed when somebody is anonymized", async ({ page }) => {
  await serve(page);
  await page.goto("/configuracoes/seguranca");
  await expect(page.getByText("Suas saídas")).toBeVisible();
  await page.getByRole("button", { name: "Alterar senha" }).click();
  const field = page.getByLabel("Senha atual");
  await field.fill("frase inventada");
  // The list is read again once the notice was heard.
  const heard = page.waitForResponse("**/api/departures?*");
  await page.evaluate(() =>
    new BroadcastChannel("customer-erasure").postMessage({ id: "0193e0a0-0000-7000-8000-0000000000c1", reason: "anonymized" }),
  );
  await heard;
  await expect(page.getByText("Suas saídas")).toBeVisible();
  await expect(field).toHaveValue("frase inventada");
});
