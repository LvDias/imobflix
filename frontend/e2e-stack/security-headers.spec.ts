import type { APIResponse } from "@playwright/test";
import { bucketUrl, webUrl } from "./stack";
import { call, expect, signUpOwner, test } from "./test";

function expectCommonHeaders(response: APIResponse) {
  const headers = response.headers();
  expect(headers).toMatchObject({
    "x-content-type-options": "nosniff",
    "x-frame-options": "DENY",
    "referrer-policy": "strict-origin-when-cross-origin",
    "permissions-policy": "camera=(), geolocation=(), microphone=()",
  });
  expect(headers).not.toHaveProperty("server");
  expect(headers).not.toHaveProperty("x-powered-by");
  expect(headers["content-security-policy"]).toContain("frame-ancestors 'none'");
}

const directives = (response: APIResponse) =>
  Object.fromEntries(
    response
      .headers()
      ["content-security-policy"].split(";")
      .map((directive) => directive.trim().split(" "))
      .map(([name, ...values]) => [name, values.join(" ")]),
  );

test("pages have a CSP with a nonce per request, and scripts carry it", async ({ request }) => {
  const nonces = new Set<string>();
  for (const path of ["/", "/entrar", "/cadastro", "/termos", "/configuracoes/perfil", "/nao-existe", "/entrar"]) {
    const response = await request.get(path);
    expectCommonHeaders(response);
    const policy = directives(response);
    expect(policy["script-src"], path).not.toContain("unsafe-inline");
    expect(policy["script-src"], path).not.toContain("unsafe-eval");
    expect(policy["img-src"].split(" "), path).toContain(bucketUrl);
    expect(policy).toMatchObject({ "default-src": "'self'", "object-src": "'none'", "base-uri": "'self'" });
    const nonce = /'nonce-([^']+)'/.exec(policy["script-src"])?.[1] ?? "";
    expect(nonce.length, path).toBeGreaterThan(20);
    nonces.add(nonce);
    const scripts = (await response.text()).match(/<script\b[^>]*>/g) ?? [];
    expect(scripts.length, path).toBeGreaterThan(0);
    for (const script of scripts) expect(script, path).toContain(`nonce="${nonce}"`);
  }
  expect(nonces.size).toBe(7);
});

test("a link pasted in a chat has a picture at the address of the site, and no page is for the search engines", async ({ request }) => {
  for (const path of ["/", "/entrar", "/termos"]) {
    const answer = await request.get(path, { headers: { "User-Agent": "WhatsApp/2.23.20.0" } });
    expect(answer.headers()["x-robots-tag"], path).toBe("noindex");
    const head = (await answer.text()).split("</head>")[0];
    expect(head, path).toContain('<meta property="og:title" content="Imobflix"');
    const image = /<meta property="og:image" content="([^"]+)"/.exec(head)?.[1] ?? "";
    expect(image.startsWith(`${webUrl}/opengraph-image`), `${path}: ${image}`).toBe(true);
    expect((await request.get(image)).status(), path).toBe(200);
  }
});

test("API answers are locked down and never cached", async ({ request }) => {
  for (const [path, status] of [["/api/health", 200], ["/api/me", 401], ["/api/nao-existe", 404]] as const) {
    const response = await request.get(path);
    expect(response.status(), path).toBe(status);
    expectCommonHeaders(response);
    expect(response.headers()["cache-control"], path).toContain("no-store");
    expect(response.headers()["x-robots-tag"], path).toBe("noindex");
  }
  expect((await request.post("/api/webhooks/evolution", { data: {} })).status()).toBe(404);
});

test("a page only takes reads, and a form sent before its page was ready opens the same page", async ({ request }) => {
  const form = await request.post("/entrar?x=1", { form: { email: "ana@example.com" }, maxRedirects: 0 });
  expect([form.status(), form.headers().location]).toEqual([303, "?x=1"]);
  expectCommonHeaders(form);
  expect((await request.put("/entrar", { data: "x" })).status()).toBe(405);
  expect((await request.post("/api/sign-in", { data: {}, maxRedirects: 0 })).status()).toBe(403);
});

test("a write from another site is refused and changes nothing", async ({ context, request }) => {
  await signUpOwner(context, "Ana");
  const forged: Record<string, string>[] = [{}, { Origin: "https://exemplo.invalid" }, { "Sec-Fetch-Site": "cross-site" }];
  for (const headers of forged) {
    for (const path of ["/api/sign-out", "/api/sessions/refresh", "/api/sign-in"]) {
      const response = await context.request.post(path, { headers, data: {} });
      expect(response.status(), `${path} ${JSON.stringify(headers)}`).toBe(403);
    }
  }
  expect((await call(context, "GET", "/me")).status).toBe(200);
  expect((await request.get("/api/me")).status()).toBe(401);
});
