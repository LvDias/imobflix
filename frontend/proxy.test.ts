import { globSync } from "node:fs";
import {
  getRewrittenUrl,
  unstable_doesMiddlewareMatch as doesMatch,
  unstable_getResponseFromNextConfig as answerOfConfig,
} from "next/experimental/testing/server";
import { NextRequest } from "next/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import nextConfig from "./next.config";
import { config, proxy } from "./proxy";

afterEach(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const policy = async (headers?: HeadersInit) => {
  const response = await proxy(new NextRequest("http://localhost/", { headers }));
  return { response, value: response.headers.get("Content-Security-Policy") ?? "" };
};

it("gives every request its own nonce and ignores one sent by the client", async () => {
  const forged = { "x-nonce": "forged", "content-security-policy": "script-src 'nonce-forged'" };
  const nonces = (await Promise.all([policy(forged), policy(forged)])).map(({ response, value }) => {
    const nonce = /'nonce-([^']+)' 'strict-dynamic'/.exec(value)?.[1];
    expect(response.headers.get("x-middleware-request-x-nonce")).toBe(nonce);
    expect(response.headers.get("x-middleware-request-content-security-policy")).toBe(value);
    return nonce;
  });
  expect(nonces).not.toContain("forged");
  expect(new Set(nonces).size).toBe(2);
});

it("allows images from the bucket and scripts without unsafe-inline or unsafe-eval", async () => {
  vi.stubEnv("S3_PUBLIC_ENDPOINT", "https://files.example.com");
  const directives = (await policy()).value.split("; ");
  expect(directives).toContain("img-src 'self' data: blob: https://files.example.com");
  expect(directives).toContain("worker-src 'self' blob:");
  expect(directives).toContain("frame-ancestors 'none'");
  expect(directives.find((directive) => directive.startsWith("script-src"))).not.toContain("unsafe");
});

it.each([
  ["https://example.com", true],
  ["http://localhost:3000", false],
])("with the site at %s, upgrade-insecure-requests is %s", async (url, upgrades) => {
  vi.stubEnv("WEB_URL", url);
  expect((await policy()).value.includes("upgrade-insecure-requests")).toBe(upgrades);
});

it("keeps every page out of the search engines", async () => {
  const pages = globSync("app/**/page.tsx").map(
    (file) => file.replace(/^app|\/page\.tsx$|\/\([^)]+\)/g, "").replace(/\[+[^\]]+\]+/g, "1") || "/",
  );
  expect(pages).toEqual(expect.arrayContaining(["/", "/entrar", "/cadastro", "/termos", "/clientes/1"]));
  for (const path of pages) {
    expect(doesMatch({ config, nextConfig: {}, url: path }), path).toBe(true);
    const answer = await proxy(new NextRequest(`https://app.example.com${path}`));
    expect(answer.headers.get("X-Robots-Tag"), path).toBe("noindex");
  }
});

describe("a page of the site of a broker", () => {
  const api = vi.fn<typeof fetch>();
  const resolved = (data: object) => () => Promise.resolve(Response.json({ data: { path: null, is_indexed: false, ...data } }));
  const visit = (path = "/corretor/ana-exemplo/imoveis", headers?: HeadersInit) =>
    proxy(new NextRequest(`https://app.example.com${path}`, { headers }));
  const passed = (response: Response) => response.headers.get("x-middleware-request-x-site-page");

  beforeEach(() => {
    api.mockReset().mockImplementation(resolved({ outcome: "found" }));
    vi.stubGlobal("fetch", api);
    vi.stubEnv("API_INTERNAL_URL", "http://api.example:8080");
  });

  it("asks the API with the address of the visitor and without a cookie", async () => {
    await visit("/corretor/ana-exemplo/imoveis/casa-im-0042?origem=1", {
      Cookie: "__Host-session=secret",
      Authorization: "Bearer secret",
      "X-Forwarded-For": "203.0.113.7",
    });
    expect(api).toHaveBeenCalledTimes(1);
    const [url, options] = api.mock.calls[0]!;
    expect(url).toBe(
      "http://api.example:8080/api/public/sites/ana-exemplo/resolution?path=%2Fimoveis%2Fcasa-im-0042",
    );
    expect([...new Headers(options?.headers)]).toEqual([["x-forwarded-for", "203.0.113.7"]]);
    expect(options?.cache).toBe("no-store");
    expect(options?.signal).toBeInstanceOf(AbortSignal);
  });

  it("lets a page that exists go on", async () => {
    const response = await visit(undefined, { "x-site-page": "/corretor/outro" });
    expect(response.headers.get("x-middleware-next")).toBe("1");
    expect(passed(response)).toBeNull();
  });

  it("sends an old address to the one of now, with its query, and nobody keeps the answer", async () => {
    api.mockImplementation(resolved({ outcome: "moved", path: "/corretor/ana-nova/imoveis" }));
    const response = await visit("/corretor/ana-exemplo/imoveis?finalidade=alugar&pagina=2");
    expect(response.status).toBe(301);
    expect(response.headers.get("Location")).toBe(
      "https://app.example.com/corretor/ana-nova/imoveis?finalidade=alugar&pagina=2",
    );
    expect(response.headers.get("Cache-Control")).toBe("no-store");
  });

  const failing = (status: number, headers?: HeadersInit) => () =>
    Promise.resolve(Response.json({ data: { outcome: "found" } }, { status, headers }));
  const expectNotFound = (response: Response) => {
    expect(response.headers.get("x-middleware-rewrite")).toBe(
      "https://app.example.com/_site-not-found/corretor/ana-exemplo/imoveis",
    );
    expect(passed(response)).toBe("/corretor/ana-exemplo/imoveis");
  };

  it.each([
    ["nothing found", resolved({ outcome: "not_found" })],
    ["the routes turned off", failing(404)],
  ])("with %s, is the page that does not exist", async (_, answer) => {
    api.mockImplementation(answer);
    expectNotFound(await visit("/corretor/ana-exemplo/imoveis", { "x-site-page": "/corretor/outro" }));
  });

  it.each([
    ["too many pages", failing(429, { "Retry-After": "7" }), 429, "7", "Muitos acessos em pouco tempo."],
    ["a failure of the API", failing(500), 503, "60", "O site está fora do ar por alguns minutos."],
    ["an answer that is not of the API", () => Promise.resolve(new Response("<html>")), 503, "60", "fora do ar"],
    ["a move without an address", resolved({ outcome: "moved" }), 503, "60", "fora do ar"],
    ["the API down", () => Promise.reject(new TypeError("fetch failed")), 503, "60", "fora do ar"],
  ])("with %s, says so before the page starts", async (_, answer, status, retryAfter, text) => {
    api.mockImplementation(answer);
    const response = await visit();
    expect(response.status).toBe(status);
    expect(response.headers.get("Retry-After")).toBe(retryAfter);
    expect(response.headers.get("Cache-Control")).toBe("no-store");
    expect(await response.text()).toContain(text);
  });

  it("tells the page that does not exist which one was asked, and only the address says it", async () => {
    const response = await visit("/_site-not-found/corretor/ana-exemplo/imoveis/casa-im-0042", { "x-site-page": "/corretor/outro" });
    expect(passed(response)).toBe("/corretor/ana-exemplo/imoveis/casa-im-0042");
    expect(api).not.toHaveBeenCalled();
  });

  it("does not exist while the address of the API is not set", async () => {
    vi.stubEnv("API_INTERNAL_URL", undefined);
    expectNotFound(await visit());
    expect(api).not.toHaveBeenCalled();
  });

  it.each(["found", "moved", "not_found"])("keeps the policy and stays out of the search engines when %s", async (outcome) => {
    api.mockImplementation(resolved({ outcome, path: "/corretor/ana-nova", is_indexed: true }));
    const { headers } = await visit();
    expect(headers.get("X-Robots-Tag")).toBe("noindex");
    expect(headers.get("Content-Security-Policy")).toContain("frame-ancestors 'none'");
  });

  it.each(["/", "/clientes", "/imoveis", "/corretor"])("asks nothing for %s, and drops what only this server says", async (path) => {
    const response = await visit(path, { "x-site-page": "/corretor/outro" });
    expect(api).not.toHaveBeenCalled();
    expect(response.headers.get("x-middleware-next")).toBe("1");
    expect(passed(response)).toBeNull();
  });
});

describe("the area of the team", () => {
  const api = vi.fn<typeof fetch>();
  const answers = (status: number) => () => Promise.resolve(new Response("{}", { status }));
  const signedIn = { Cookie: "__Host-access=acesso; __Host-refresh=renovacao", "X-Forwarded-For": "203.0.113.7" };
  const visit = (path: string, headers: HeadersInit = signedIn) =>
    proxy(new NextRequest(`https://app.example.com${path}`, { headers }));

  /** Where the two steps, the proxy and `next.config.ts`, send the visitor. */
  async function destination(path: string, response: Response) {
    // A rewrite, a redirect or a cookie of the proxy would be seen by the visitor.
    for (const name of ["x-middleware-rewrite", "location", "set-cookie"]) expect(response.headers.get(name)).toBeNull();
    expect(response.headers.get("x-middleware-next")).toBe("1");
    const outsider = response.headers.get("x-middleware-request-x-outsider");
    const url = `https://app.example.com${path}`;
    const answer = await answerOfConfig({ url, nextConfig, headers: outsider ? { "x-outsider": outsider } : {} });
    return getRewrittenUrl(answer);
  }

  beforeEach(() => {
    api.mockReset().mockImplementation(answers(200));
    vi.stubGlobal("fetch", api);
    vi.stubEnv("API_INTERNAL_URL", "http://api.example:8080");
  });

  it.each([200, 403])("opens with a %i, asked once and only with the access of the visitor", async (status) => {
    api.mockImplementation(answers(status));
    expect(await destination("/equipe/creci", await visit("/equipe/creci"))).toBeNull();
    expect(api).toHaveBeenCalledTimes(1);
    const [url, options] = api.mock.calls[0]!;
    expect(url).toBe("http://api.example:8080/api/platform/entry");
    expect([...new Headers(options?.headers)]).toEqual([
      ["cookie", "__Host-access=acesso"],
      ["x-forwarded-for", "203.0.113.7"],
    ]);
    expect(options?.cache).toBe("no-store");
  });

  it.each([
    ["somebody out of the team, or the switch off", answers(404)],
    ["an access that is over", answers(401)],
    ["too many requests", answers(429)],
    ["a failure of the API", answers(500)],
    ["the API down", () => Promise.reject(new TypeError("fetch failed"))],
  ])("with %s, is an address that does not exist", async (_, answer) => {
    api.mockImplementation(answer);
    for (const path of ["/equipe", "/equipe/creci", "/equipe/creci/1", "/%65quipe"]) {
      expect(await destination(path, await visit(path)), path).toBe(`https://app.example.com/_unknown${path}`);
    }
    expect(api).toHaveBeenCalledTimes(4);
  });

  it.each(["/equipe/creci/%E0%A4%A", "/%65quipe/%E0%A4%A", "/equipe%2Fcreci"])("asks for %s too", async (path) => {
    api.mockImplementation(answers(404));
    expect((await visit(path)).headers.get("x-middleware-request-x-outsider")).toBe("1");
  });

  it("does not wait more than 2 seconds", async () => {
    const limit = new AbortController();
    const timeout = vi.spyOn(AbortSignal, "timeout").mockReturnValue(limit.signal);
    api.mockImplementation(
      () => new Promise((_resolve, reject) => limit.signal.addEventListener("abort", () => reject(new Error("too late")))),
    );
    const response = visit("/equipe");
    await vi.waitFor(() => expect(api).toHaveBeenCalled());
    limit.abort();
    expect(await destination("/equipe", await response)).toBe("https://app.example.com/_unknown/equipe");
    expect(timeout).toHaveBeenCalledWith(2_000);
    expect(api.mock.calls[0]![1]?.signal).toBe(limit.signal);
  });

  it("does not exist, and asks nothing, for who is signed out and without the address of the API", async () => {
    const signedOut = await visit("/equipe", { Cookie: "__Host-refresh=renovacao" });
    expect(await destination("/equipe", signedOut)).toBe("https://app.example.com/_unknown/equipe");
    vi.stubEnv("API_INTERNAL_URL", undefined);
    expect(await destination("/equipe", await visit("/equipe"))).toBe("https://app.example.com/_unknown/equipe");
    expect(api).not.toHaveBeenCalled();
  });

  it.each(["/", "/entrar", "/clientes", "/equipes", "/clientes/equipe", "/_unknown/equipe", "/%E0%A4%A"])(
    "asks nothing for %s, and drops what only this server says",
    async (path) => {
      const response = await visit(path, { ...signedIn, "x-outsider": "1" });
      expect(response.headers.get("x-middleware-request-x-outsider")).toBeNull();
      expect(api).not.toHaveBeenCalled();
    },
  );
});
