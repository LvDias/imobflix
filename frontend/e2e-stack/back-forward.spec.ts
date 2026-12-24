import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { expect, test } from "@playwright/test";

// The control of every test that uses Voltar: a page that may be kept has to come back alive. When this fails, those
// tests prove less than they say.
test("this browser keeps the page that was left, as a real one does", async ({ page }) => {
  const server = createServer((request, response) => {
    response.setHeader("Content-Type", "text/html");
    response.end(`<h1>${request.url}</h1>`);
  }).listen(0);
  try {
    const origin = `http://localhost:${(server.address() as AddressInfo).port}`;
    await page.goto(`${origin}/one`);
    await page.evaluate(() => document.body.append("left like this"));
    await page.evaluate((url) => window.location.assign(url), `${origin}/two`);
    await expect(page.getByRole("heading", { name: "/two" })).toBeVisible();
    await page.evaluate(() => window.history.back());
    await expect(page.getByRole("heading", { name: "/one" })).toBeVisible();
    await expect(page.getByText("left like this")).toBeVisible();
  } finally {
    server.closeAllConnections();
    server.close();
  }
});
