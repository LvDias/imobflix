import { expect, type BrowserContext, type Page } from "@playwright/test";

const acts = (key: string) => key === "Enter" || key === "Space";
const ready = (page: Page) =>
  expect(page.locator("[data-just-opened]").filter({ visible: true }), "a question or a sheet has just opened").toHaveCount(0);

/**
 * For half a second a question or a sheet that opens takes no press. A click waits for that, because the button is not
 * enabled; a key does not, so here Enter and Space wait too. `page.keyboard` does not know where the key goes: wait for the
 * field or for the focus before it.
 */
export function waitsForWhatOpens(context: BrowserContext) {
  context.on("page", (page) => {
    const { keyboard } = page;
    const press = keyboard.press.bind(keyboard);
    keyboard.press = async (key, options) => {
      if (acts(key)) await ready(page);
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
      return pressIn.call(this, key, options);
    };
  });
}
