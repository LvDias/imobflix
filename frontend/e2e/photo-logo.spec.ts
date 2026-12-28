import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expectNothingLost, largeText } from "./large-text";
import { expect, owner, test } from "./test";

type PhotoLogo = components["schemas"]["PhotoLogoDto"];

const pixel = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
  "base64",
);
const picture = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="600" height="200"><rect width="600" height="200" fill="#fff"/></svg>')}`;
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const example = (page: Page, which: string) =>
  page.getByRole("img", { name: `Foto de exemplo com a logo ${which} no canto de baixo, à direita` });

async function serve(page: Page, first: Partial<PhotoLogo> = {}) {
  let logo: PhotoLogo = { logo_url: null, version: 1, can_change: true, photos_total: 80, photos_waiting: 0, photos_failed: 0, ...first };
  const sent: string[] = [];
  const workspace = { ...owner.workspace, permissions: [...(owner.workspace?.permissions ?? []), "property:read", "property:write"] };
  await page.route("**/api/me", (route) => route.fulfill({ json: { data: { ...owner, properties_enabled: true, workspace } } }));
  await page.route(/\/api\/photo-logo(\?.*)?$/, (route) => {
    const request = route.request();
    const method = request.method();
    if (method !== "GET") {
      sent.push(`${method} ${new URL(request.url()).search}`);
      const isSaved = method === "PUT";
      logo = { ...logo, version: logo.version + 1, logo_url: isSaved ? picture : null, photos_waiting: isSaved ? 12 : 1 };
    }
    return route.fulfill({ json: { data: logo } });
  });
  return sent;
}

for (const width of [320, 360, 768, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the logo of the photos is chosen, seen, saved and removed at ${width}px ${colorScheme}`, async ({ page }) => {
      const sent = await serve(page);
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/configuracoes");
      await page.getByRole("link", { name: /^Logo nas fotos/ }).click();
      await expect(page.getByText("Nenhuma logo ainda.")).toBeVisible();
      await expectAccessible(page, width);

      const chooser = page.waitForEvent("filechooser");
      await button(page, "Escolher logo").click();
      await (await chooser).setFiles({ name: "logo.png", mimeType: "image/png", buffer: pixel });
      const photo = example(page, "escolhida");
      await expect(photo).toBeVisible();
      await expect.poll(() => photo.locator("img").evaluate((image: HTMLImageElement) => image.naturalWidth)).toBe(1);
      expect(sent).toEqual([]);
      await expectAccessible(page, width);

      await button(page, "Salvar").click();
      await expect(page.getByText("Atualizando as fotos: faltam 12 de 80.")).toBeVisible();
      await expect(button(page, "Trocar logo")).toBeFocused();
      const saved = example(page, "atual");
      const mark = saved.locator("img");
      await expect.poll(() => mark.evaluate((image: HTMLImageElement) => image.naturalWidth)).toBe(600);
      const [around, box] = [(await saved.boundingBox())!, (await mark.boundingBox())!];
      expect(box.width / around.width).toBeCloseTo(0.22, 2);
      expect(box.height / around.height).toBeCloseTo(0.14, 2);
      expect((around.x + around.width - box.x - box.width) / around.width).toBeCloseTo(0.03, 2);
      expect((around.y + around.height - box.y - box.height) / around.width).toBeCloseTo(0.03, 2);
      await expectAccessible(page, width);

      await button(page, "Remover logo").click();
      const question = page.getByRole("alertdialog", { name: "Remover a logo?" });
      await expect(question).toBeVisible();
      await expectAccessible(page, width);
      await question.getByRole("button", { name: "Remover logo" }).click();
      await expect(page.getByText("Logo removida.")).toBeVisible();
      await expect(button(page, "Escolher logo")).toBeFocused();
      expect(sent).toEqual(["PUT ?version=1", "DELETE ?version=2"]);
    });
  }
}

test("large text loses nothing in Logo nas fotos", async ({ page }) => {
  await largeText(page);
  await serve(page, { logo_url: picture, photos_waiting: 12, photos_failed: 3 });
  await page.goto("/configuracoes/logo-nas-fotos");
  await expect(example(page, "atual")).toBeVisible();
  await expectNothingLost(page);
});
