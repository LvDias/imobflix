import type { Locator, Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expect, owner, test } from "./test";
import { openContactRows } from "./record-rows";

test.beforeEach(({ context }) => openContactRows(context));

test.describe.configure({ mode: "parallel" });

// The API answers the first record to a code that it already knows, so the page has to repeat the code while it does not
// know whether the content was saved, and never after that.

const contact: components["schemas"]["ContactDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  version: 3,
  contact_type: "person",
  name: "Bia Teste",
  whatsapp: "+5562999990000",
  profiles: ["buyer"],
  labels: [],
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
};
const record = `/clientes/${contact.id}`;

function answerOf(path: string) {
  if (path === "me") return { data: owner };
  if (path === `contacts/${contact.id}`) return { data: contact };
  if (path === `contacts/${contact.id}/arrival`) return { data: null };
  const page = { page: 1, per_page: 20 };
  if (path === "members") {
    return { data: [{ id: owner.id, name: owner.name, role: "owner", is_current_user: true }], meta: { ...page, total: 1 } };
  }
  return { data: [], meta: { ...page, total: 0 } };
}

const forms = [
  {
    name: "follow-up",
    path: "follow-ups",
    button: "Novo follow-up",
    saved: /^Follow-up salvo\. Ele aparece no Início em /,
    list: { path: "follow-ups", block: "Follow-ups" },
    fill: async (sheet: Locator) => {
      await sheet.getByLabel("O que fazer?").fill("Ligar");
      await sheet.getByRole("button", { name: "Amanhã" }).click();
      await expect(sheet.getByText(/\(você\)$/)).toBeVisible();
    },
  },
  {
    name: "contact record",
    path: "activities",
    button: "Registrar contato",
    saved: "Registro salvo.",
    list: { path: `contacts/${contact.id}/timeline`, block: "Linha do tempo" },
    fill: (sheet: Locator) => sheet.getByLabel("Detalhes (opcional)").fill("Ligou de volta"),
  },
];

for (const form of forms) {
  test.describe(form.name, () => {
    // Each POST takes the next answer: lost, or saved.
    async function start(page: Page, ...answers: (() => Promise<"lost" | "saved">)[]) {
      const sent: { action_id: string }[] = [];
      await page.route("**/api/**", async (route) => {
        const request = route.request();
        const path = new URL(request.url()).pathname.replace("/api/", "");
        if (path === "assistant") return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "x" } } });
        if (request.method() === "GET") return route.fulfill({ json: answerOf(path) });
        expect(path).toBe(form.path);
        sent.push(request.postDataJSON());
        if ((await answers[sent.length - 1]!()) === "lost") return route.abort();
        return route.fulfill({ status: 201, json: { data: {} } });
      });
      await page.goto(record);
      const sheet = page.getByRole("dialog").filter({ visible: true });
      const save = sheet.getByRole("button", { name: "Salvar" });
      const fillNew = async () => {
        await page.getByRole("button", { name: form.button }).filter({ visible: true }).first().click();
        await form.fill(sheet);
      };
      await fillNew();
      await save.click();
      return { sent, sheet, save, fillNew };
    }

    test("a lost answer repeats the code, and the next record with the same words has another", async ({ page }) => {
      const { sent, sheet, save, fillNew } = await start(
        page,
        async () => "lost",
        async () => "saved",
        async () => "saved",
      );
      await expect(sheet.getByRole("alert")).toBeVisible();
      await save.click();
      await expect(page.getByText(form.saved)).toBeVisible();
      await expect(sheet).toHaveCount(0);
      expect(sent).toHaveLength(2);
      expect(sent[0]!.action_id).toMatch(/^[\da-f-]{36}$/);
      expect(sent[1]).toEqual(sent[0]);

      await fillNew();
      await save.click();
      await expect.poll(() => sent.length).toBe(3);
      expect(sent[2]!.action_id).toMatch(/^[\da-f-]{36}$/);
      expect(sent[2]!.action_id).not.toBe(sent[0]!.action_id);
    });

    test("a lost answer and a list that cannot be read again: the block says so, and trying again clears it", async ({ page }) => {
      let isDown = true;
      const { sheet } = await start(page, async () => {
        await page.route(`**/api/${form.list.path}?**`, (route) =>
          isDown ? route.fulfill({ status: 500, json: { error: { code: "internal", message: "x" } } }) : route.fallback(),
        );
        return "lost";
      });
      await expect(sheet.getByRole("alert")).toBeVisible();
      await sheet.getByRole("button", { name: "Cancelar" }).click();
      await page.getByRole("button", { name: "Descartar" }).click();
      await expect(sheet).toHaveCount(0);
      const block = page.getByRole("region", { name: form.list.block, exact: true });
      await expect(block.getByText("Não foi possível atualizar.")).toBeVisible({ timeout: 10_000 });
      isDown = false;
      await block.getByRole("button", { name: "Tentar novamente" }).click();
      await expect(block.getByRole("alert")).toHaveCount(0);
      await expect(block.getByRole("heading", { name: form.list.block })).toBeFocused();
    });

    test("left while sending: coming back sends nothing, and saving again repeats the code", async ({ page }) => {
      const answer = Promise.withResolvers<"lost">();
      const { sent, sheet, save } = await start(page, () => answer.promise, async () => "saved");
      await expect.poll(() => sent.length).toBe(1);
      // The open sheet covers the links of the page.
      await page.evaluate(() => {
        (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push("/configuracoes/perfil");
      });
      await expect(page).toHaveURL(/\/configuracoes\/perfil$/);
      await expect(sheet).toHaveCount(0);
      answer.resolve("lost");
      await expect(page.getByText("Não deu para confirmar se foi salvo. Confira antes de registrar de novo.")).toBeVisible();
      await page.goBack();
      await expect(sheet).toHaveCount(1);
      await page.waitForTimeout(500);
      expect(sent).toHaveLength(1);
      await save.click();
      await expect(page.getByText(form.saved)).toBeVisible();
      expect(sent).toHaveLength(2);
      expect(sent[1]).toEqual(sent[0]);
    });
  });
}
