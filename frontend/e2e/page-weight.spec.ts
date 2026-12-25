import { gzipSync } from "node:zlib";
import { expect, test } from "./test";

// Everything new turned off, on a phone, each page opened with nothing kept before.
for (const path of ["/", "/clientes", "/negocios", "/financeiro"]) {
  test(`what ${path} downloads`, async ({ page }) => {
    test.setTimeout(60_000);
    const files = new Map<string, Promise<Buffer>>();
    page.on("response", (response) => {
      const { pathname } = new URL(response.url());
      if (pathname.startsWith("/_next/static/") && pathname.endsWith(".js") && response.ok()) files.set(pathname, response.body());
    });
    await page.setViewportSize({ width: 360, height: 800 });
    await page.goto(path);
    await expect(page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: "Financeiro" })).toBeVisible();
    // The links of the menu are loaded ahead when the page is idle.
    await page.waitForTimeout(5_000);
    const all = await Promise.all(files.values());
    expect(all.length).toBeGreaterThan(0);
    const bytes = all.reduce((sum, content) => sum + gzipSync(content).length, 0);
    const chart = all.filter((content) => content.includes("recharts-zIndex-layer"));
    console.log(
      `\nDOWNLOADED ${path}: ${(bytes / 1024).toFixed(1)} KB gzip, ${all.length} files, chart: ${
        chart.length ? `yes, ${(chart.reduce((sum, content) => sum + gzipSync(content).length, 0) / 1024).toFixed(1)} KB in its files` : "no"
      }`,
    );
  });
}
