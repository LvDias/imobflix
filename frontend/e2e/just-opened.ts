import { expect, type BrowserContext, type Page } from "@playwright/test";

const acts = (key: string) => key === "Enter" || key === "Space";
const ready = (page: Page) =>
  expect(page.locator("[data-just-opened]").filter({ visible: true }), "a question or a sheet has just opened").toHaveCount(0);

// Radix gives Escape to a new layer some milliseconds after it shows: until then the key is of the one underneath, or of
// nobody. The photos of a site can be inside the frame of the phone, over the dialog of the page.
async function topTakesEscape(page: Page) {
  const top = () =>
    page.evaluate(() => {
      const frames = [...document.querySelectorAll("iframe")].flatMap((frame) => frame.contentDocument ?? []);
      const layers = [document, ...frames].flatMap((each) => [
        ...each.querySelectorAll<HTMLElement>(":is([role=dialog], [role=alertdialog])[data-state=open]"),
      ]);
      return layers.filter((layer) => layer.checkVisibility()).at(-1)?.style.pointerEvents ?? "no layer";
    });
  await expect.poll(top, { message: "the dialog on top takes Escape" }).toMatch(/^(auto|no layer)$/);
  // The listener comes in the effect after that style.
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => setTimeout(done))));
}

/**
 * For half a second a question or a sheet that opens takes no press. A click waits for that, because the button is not
 * enabled; a key does not, so here Enter and Space wait too. `page.keyboard` does not know where the key goes: wait for the
 * field or for the focus before it. Escape waits for the layer on top to listen, which takes less than a person does.
 */
export function waitsForWhatOpens(context: BrowserContext) {
  context.on("page", (page) => {
    const { keyboard } = page;
    const press = keyboard.press.bind(keyboard);
    keyboard.press = async (key, options) => {
      if (acts(key)) await ready(page);
      if (key === "Escape") await topTakesEscape(page);
      return press(key, options);
    };

    const kind = Object.getPrototypeOf(page.locator("html"));
    if (kind.waitsForWhatOpens) return;
    kind.waitsForWhatOpens = true;
    const pressIn = kind.press;
    kind.press = async function (this: ReturnType<Page["locator"]>, key: string, options?: { timeout?: number }) {
      if (acts(key)) {
        // First it has to be there: a sheet may read something before it shows the field and its button.
        await this.waitFor({ state: "attached", timeout: options?.timeout });
        await ready(this.page());
      }
      if (key === "Escape") await topTakesEscape(this.page());
      return pressIn.call(this, key, options);
    };
  });
}
