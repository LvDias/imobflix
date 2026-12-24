import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { asAgency, expect, owner, test } from "./test";

type Schemas = components["schemas"];

const until = "2027-01-10";
const customer = { contact_id: "0193e0a0-0000-7000-8000-0000000000b1", name: "Bia Inventada de Sobrenome Comprido ".repeat(3).trim() };
const broker = "Caio Teste de Sobrenome Bastante Comprido ".repeat(2).trim();
const stage: Schemas["StageDto"] = { id: "0193e0a0-0000-7000-8000-0000000000f1", kind: "new", name: "Novo" };
const deal: Schemas["DealDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000d1",
  version: 1,
  stage_id: stage.id,
  property_title: "Apartamento Exemplo no Residencial Inventado",
  value_cents: 35_000_000,
  fee: null,
  assignees: [],
  labels: [],
  leads: [],
  erasure_request_ids: [],
  missing: null,
  parties: [{ ...customer, role: "buyer", whatsapp: "+5562999990000", is_main: true }],
  is_late: true,
  stopped_days: 9,
  possible_duplicate: false,
  created_at: "2026-12-01T15:00:00Z",
  updated_at: "2026-12-01T15:00:00Z",
};
const contact: Schemas["ContactDto"] = {
  id: customer.contact_id,
  version: 1,
  contact_type: "person",
  name: customer.name,
  whatsapp: "+5562999990000",
  profiles: ["buyer"],
  labels: [],
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
  origin: { ownership: "broker", owner_id: "caio", assignee_id: null, changed_by_others: [] },
};
const stages: Schemas["StageDto"][] = [
  stage,
  { id: "0193e0a0-0000-7000-8000-0000000000f2", kind: "closed", name: "Fechado" },
  { id: "0193e0a0-0000-7000-8000-0000000000f3", kind: "lost", name: "Perdido" },
];
const members: Schemas["MemberDto"][] = [
  { id: "ana", name: owner.name, email: owner.email, role: "owner", is_current_user: true, finance_granted: false },
];

async function serve(page: Page, broker_name: string | null = broker) {
  await asAgency(page);
  const card: Schemas["DealCardDto"] = { ...deal, customer, checklist: { done: 0, total: 0 }, held_until: until };
  const free = { ...card, id: "0193e0a0-0000-7000-8000-0000000000d2", customer: { ...customer, name: "Davi Teste" }, held_until: null };
  const hold = { until, broker_name, customer_leaves: true, deal_leaves: true, leaves_outside_deal: false, leaving_contact_ids: [customer.contact_id] };
  await page.route("**/api/**", (route) => {
    const path = new URL(route.request().url()).pathname.replace("/api/", "");
    const answer = (data: unknown, total = 0) => route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total } } });
    if (path === "me") return route.fallback();
    if (path === "members") return answer(members, 1);
    if (path === "stages") return answer(stages);
    if (path === "deals/board") return answer([{ stage, deals: [card, free], total: 2 }]);
    if (path === "deals") return answer([card, free], 2);
    if (path === `deals/${deal.id}`) return answer({ ...deal, hold });
    if (path === `contacts/${contact.id}`) return answer({ ...contact, hold: { until, broker_name } });
    return answer([]);
  });
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

// A badge never wraps, so what does not fit would be cut without a scroll of the page.
async function expectWholeBadge(page: Page) {
  const badge = page.locator("[data-slot=badge]").filter({ hasText: "Retido até 10/01/2027", visible: true });
  await expect(badge).toHaveCount(1);
  expect(await badge.evaluate((element) => element.scrollWidth - element.clientWidth)).toBeLessThanOrEqual(1);
}

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    for (const [view, path] of [["board", "/negocios"], ["list", "/negocios?ver=lista"]] as const) {
      test(`the ${view} marks only the held deal at ${width}px ${colorScheme}`, async ({ page }) => {
        await serve(page);
        await open(page, path, width, colorScheme);
        await expectWholeBadge(page);
        await expectAccessible(page, width);
      });
    }

    for (const [who, name] of [["a name", broker], ["no name", null]] as const) {
      test(`the deal and the customer say until when, with ${who}, at ${width}px ${colorScheme}`, async ({ page }) => {
        await serve(page, name);
        await open(page, `/negocios/${deal.id}`, width, colorScheme);
        const notice = page.getByRole("note").filter({ hasText: "Retido até o fim do dia" });
        const whoLeft = name ? `${name}, que trouxe este cliente,` : "O corretor que trouxe este cliente";
        await expect(notice).toContainText(
          `Retido até o fim do dia 10/01/2027. ${whoLeft} saiu da imobiliária. Se o negócio não fechar até lá, o cliente e o negócio são entregues ao corretor. Use os dados do cliente só para este negócio.`,
        );
        await expect(notice.getByRole("button", { name: `Liberar negócio de ${customer.name}` })).toBeVisible();
        await expectWholeBadge(page);
        await expectAccessible(page, width);

        await page.goto(`/clientes/${contact.id}`);
        await expect(notice).toHaveText(
          `Retido até o fim do dia 10/01/2027. ${whoLeft} saiu da imobiliária. Se o negócio não fechar até lá, o cliente é entregue ao corretor. Use os dados do cliente só para este negócio.`,
        );
        await expect(page.getByRole("region", { name: "Atendimento" })).toBeVisible();
        await expect(page.getByRole("button", { name: "Pedir mudança" })).toHaveCount(0);
        await expectAccessible(page, width);
      });
    }

    test(`a closed deal names who left with the broker, without a link, at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      const [party] = deal.parties;
      const data = { ...deal, is_late: false, closed_on: "2026-12-20", parties: [{ ...party, whatsapp: null, left_on: "2026-12-21" }] };
      await page.route(`**/api/deals/${deal.id}`, (route) => route.fulfill({ json: { data } }));
      await open(page, `/negocios/${deal.id}`, width, colorScheme);
      const parties = page.getByRole("region", { name: "Participantes" });
      await expect(parties.getByText("O cadastro foi entregue ao corretor em 21/12/2026.")).toBeVisible();
      await expect(parties.getByRole("link")).toHaveCount(0);
      await expectAccessible(page, width);
    });

    test(`losing, closing and releasing say what leaves first, at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      const ready = {
        ...deal,
        fee: { typed: "percentage", percentage: "2.6000", amount_cents: 910_000 },
        missing: { deal: [], contacts: [] },
        hold: { until, broker_name: broker, customer_leaves: true, deal_leaves: true, leaves_outside_deal: false, leaving_contact_ids: [customer.contact_id] },
      };
      await page.route(`**/api/deals/${deal.id}`, (route) => route.fulfill({ json: { data: ready } }));
      const released: unknown[] = [];
      await page.route(`**/api/deals/${deal.id}/release`, (route) => {
        released.push(route.request().postDataJSON());
        return route.fulfill({ status: 204 });
      });
      await open(page, `/negocios/${deal.id}`, width, colorScheme);

      for (const [action, warning] of [
        ["Marcar como perdido", "o cliente e o negócio saem da imobiliária na hora"],
        ["Fechar negócio", "O negócio fechado fica na imobiliária."],
      ] as const) {
        const sheet = page.getByRole("dialog");
        if (action === "Fechar negócio") await page.getByRole("button", { name: action }).click();
        else {
          await page.getByRole("button", { name: "Mover para" }).click();
          await sheet.getByRole("radio", { name: "Perdido" }).click();
          await sheet.getByRole("button", { name: "Mover" }).click();
        }
        await expect(sheet.getByRole("note").filter({ hasText: warning })).toBeVisible();
        await expect(sheet.getByRole("button", { name: action })).toHaveAccessibleDescription(new RegExp(warning));
        await expectAccessible(page, width);
        await sheet.getByRole("button", { name: "Cancelar" }).click();
        await expect(sheet).toHaveCount(0);
      }

      await page.getByRole("button", { name: /^Liberar/ }).click();
      const dialog = page.getByRole("alertdialog");
      await expect(dialog).toContainText("O cliente e o negócio saem da imobiliária agora");
      await expectAccessible(page, width);
      const otherTab = await page.context().newPage();
      await serve(otherTab);
      let hasLeft = false;
      for (const tab of [page, otherTab]) {
        await tab.route("**/api/deals/board**", (route) =>
          hasLeft ? route.fulfill({ json: { data: [{ stage, deals: [], total: 0 }] } }) : route.fallback(),
        );
        await tab.route(/\/api\/deals(\?|$)/, (route) =>
          hasLeft ? route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }) : route.fallback(),
        );
      }
      await otherTab.goto("/negocios");
      await expect(otherTab.getByText(customer.name).filter({ visible: true }).first()).toBeVisible();
      hasLeft = true;
      await dialog.getByRole("button", { name: "Liberar" }).click();
      await expect(page).toHaveURL(/\/negocios$/);
      await expect(page.getByText("Negócio liberado. O cliente foi entregue ao corretor.")).toBeVisible();
      await expect(otherTab.getByText(customer.name)).toHaveCount(0);
      expect(released).toEqual([{ version: 1, confirms_customer_leaves: true, confirms_deal_leaves: true }]);
    });
  }
}
