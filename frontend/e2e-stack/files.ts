import type { APIRequestContext, BrowserContext, Locator, Page } from "@playwright/test";
import { bucketUrl } from "./stack";
import { expect, send } from "./test";

const pixel = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
  "base64",
);
/** An image that the browser opens, with enough after its end to take a while to send. */
export const picture = (name: string) => ({ name, mimeType: "image/png", buffer: Buffer.concat([pixel, Buffer.alloc(3 * 1024 * 1024, name)]) });

/** A real photo for the server to prepare, each one of its color. */
export async function photosOf(context: BrowserContext, ...colors: string[]) {
  const page = await context.newPage();
  const files = [];
  for (const color of colors) {
    await page.setContent(`<body style="background: ${color}">`);
    files.push({ name: `foto-${color}.png`, mimeType: "image/png", buffer: await page.screenshot() });
  }
  await page.close();
  return files;
}

/** An address signed for the browser. */
export const address = async (context: BrowserContext, path: string) => (await send<{ url: string }>(context, "POST", `${path}/reveals`)).url;
/** What the storage answers to these addresses: 404 means that the object is gone. */
export const statuses = (request: APIRequestContext, urls: string[]) => Promise.all(urls.map(async (url) => (await request.get(url)).status()));

export async function choose(page: Page, opener: Locator, file: { name: string; mimeType: string; buffer: Buffer }) {
  const [chooser] = await Promise.all([page.waitForEvent("filechooser"), opener.click()]);
  await chooser.setFiles(file);
}

/** Opens the file in a new tab, as the person does, and compares it with what was sent. */
export async function expectOpens(page: Page, opener: Locator, file: ReturnType<typeof picture>) {
  const [tab] = await Promise.all([page.context().waitForEvent("page"), opener.click()]);
  await tab.waitForURL((url) => url.origin === bucketUrl);
  const response = await page.request.get(tab.url());
  expect(response.status()).toBe(200);
  expect((await response.body()).equals(file.buffer)).toBe(true);
  await tab.close();
}
