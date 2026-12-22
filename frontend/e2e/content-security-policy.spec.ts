import { expect, test } from "./test";

const nonceOf = (policy = "") => /'nonce-([^']+)'/.exec(policy)?.[1] ?? "";

for (const path of ["/", "/termos", "/componentes", "/nao-existe"]) {
  test(`${path} runs only scripts with the nonce of its own request`, async ({ page, request }) => {
    const answer = await request.get(path);
    const policy = answer.headers()["content-security-policy"] ?? "";
    const nonce = nonceOf(policy);
    expect(nonce).not.toBe("");
    expect(/script-src [^;]*/.exec(policy)?.[0]).not.toContain("unsafe-inline");
    const scripts = (await answer.text()).match(/<script[^>]*>/g) ?? [];
    expect(scripts.length).toBeGreaterThan(0);
    expect(scripts.filter((script) => !script.includes(`nonce="${nonce}"`))).toEqual([]);

    const refused: string[] = [];
    page.on("console", (message) => {
      if (message.text().includes("Content Security Policy")) refused.push(message.text());
    });
    const visit = await page.goto(path);
    const visitNonce = nonceOf(visit?.headers()["content-security-policy"]);
    expect(visitNonce).not.toBe("");
    expect(visitNonce).not.toBe(nonce);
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
  });
}
