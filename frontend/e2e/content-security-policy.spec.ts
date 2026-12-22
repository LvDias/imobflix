import { expect, test } from "./test";

for (const path of ["/", "/entrar", "/termos", "/nao-existe"]) {
  test(`${path} runs only scripts with the nonce of its own request`, async ({ page, request }) => {
    const refused: string[] = [];
    page.on("console", (message) => {
      if (message.text().includes("Content Security Policy")) refused.push(message.text());
    });
    const response = await page.goto(path);
    const policy = response?.headers()["content-security-policy"] ?? "";
    const nonce = /'nonce-([^']+)'/.exec(policy)?.[1] ?? "";
    expect(nonce).not.toBe("");
    expect(/script-src [^;]*/.exec(policy)?.[0]).not.toContain("unsafe-inline");
    const html = (await response?.text()) ?? "";
    const scripts = html.match(/<script[^>]*>/g) ?? [];
    expect(scripts.length).toBeGreaterThan(0);
    expect(scripts.filter((script) => !script.includes(`nonce="${nonce}"`))).toEqual([]);

    await expect(page.locator("html")).toHaveClass(/light|dark/);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    expect(refused).toEqual([]);

    await page.evaluate(() => {
      const image = document.createElement("div");
      image.innerHTML = `<img src="data:," onerror="document.title = 'injected'">`;
      document.body.append(image);
    });
    await expect.poll(() => refused.length).toBeGreaterThan(0);
    await expect(page).not.toHaveTitle("injected");
    await expect(page.locator("html")).toHaveClass(/light|dark/);

    const next = await request.get(path);
    expect(next.headers()["content-security-policy"]).not.toContain(nonce);
  });
}
