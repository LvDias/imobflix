import { globSync } from "node:fs";
import { unstable_doesMiddlewareMatch as doesMatch } from "next/experimental/testing/server";
import { NextRequest } from "next/server";
import { afterEach, expect, it, vi } from "vitest";
import { config, proxy } from "./proxy";

afterEach(() => vi.unstubAllEnvs());

const policy = (headers?: HeadersInit) => {
  const response = proxy(new NextRequest("http://localhost/", { headers }));
  return { response, value: response.headers.get("Content-Security-Policy") ?? "" };
};

it("gives every request its own nonce and ignores one sent by the client", () => {
  const nonces = [1, 2].map(() => {
    const { response, value } = policy({ "x-nonce": "forged", "content-security-policy": "script-src 'nonce-forged'" });
    const nonce = /'nonce-([^']+)' 'strict-dynamic'/.exec(value)?.[1];
    expect(response.headers.get("x-middleware-request-x-nonce")).toBe(nonce);
    expect(response.headers.get("x-middleware-request-content-security-policy")).toBe(value);
    return nonce;
  });
  expect(nonces).not.toContain("forged");
  expect(new Set(nonces).size).toBe(2);
});

it("allows images from the bucket and scripts without unsafe-inline or unsafe-eval", () => {
  vi.stubEnv("S3_PUBLIC_ENDPOINT", "https://files.example.com");
  const directives = policy().value.split("; ");
  expect(directives).toContain("img-src 'self' data: blob: https://files.example.com");
  expect(directives).toContain("frame-ancestors 'none'");
  expect(directives.find((directive) => directive.startsWith("script-src"))).not.toContain("unsafe");
});

it.each([
  ["https://example.com", true],
  ["http://localhost:3000", false],
])("with the site at %s, upgrade-insecure-requests is %s", (url, upgrades) => {
  vi.stubEnv("WEB_URL", url);
  expect(policy().value.includes("upgrade-insecure-requests")).toBe(upgrades);
});

it("keeps every page out of the search engines", () => {
  const pages = globSync("app/**/page.tsx").map(
    (file) => file.replace(/^app|\/page\.tsx$|\/\([^)]+\)/g, "").replace(/\[+[^\]]+\]+/g, "1") || "/",
  );
  expect(pages).toEqual(expect.arrayContaining(["/", "/entrar", "/cadastro", "/termos", "/clientes/1"]));
  for (const path of pages) {
    expect(doesMatch({ config, nextConfig: {}, url: path }), path).toBe(true);
    const answer = proxy(new NextRequest(`https://app.example.com${path}`));
    expect(answer.headers.get("X-Robots-Tag"), path).toBe("noindex");
  }
});
