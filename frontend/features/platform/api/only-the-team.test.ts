import { beforeEach, expect, it, vi } from "vitest";
import { isInTheTeam, onlyTheTeam, teamMetadata } from "./only-the-team";

const sent = vi.hoisted(() => ({ cookies: new Map<string, { value: string }>() }));
vi.mock("next/headers", () => ({
  cookies: () => Promise.resolve(sent.cookies),
  headers: () => Promise.resolve(new Headers({ "x-forwarded-for": "203.0.113.7" })),
}));
vi.mock("next/navigation", () => ({
  notFound: () => {
    throw new Error("not found");
  },
}));

const api = vi.fn<typeof fetch>();
const answers = (status: number) => api.mockResolvedValue(new Response("{}", { status }));

beforeEach(() => {
  sent.cookies = new Map([
    ["__Host-access", { value: "acesso" }],
    ["__Host-refresh", { value: "renovacao" }],
  ]);
  api.mockReset();
  vi.stubEnv("API_INTERNAL_URL", "http://api.example:8080");
  vi.stubGlobal("fetch", api);
});

it.each([200, 403])("opens the area with a %i, and sends only the access of the visitor", async (status) => {
  answers(status);
  await expect(onlyTheTeam()).resolves.toBeUndefined();
  const [address, init] = api.mock.calls[0]!;
  expect(address).toBe("http://api.example:8080/api/platform/entry");
  expect(init).toMatchObject({
    cache: "no-store",
    headers: { Cookie: "__Host-access=acesso", "X-Forwarded-For": "203.0.113.7" },
  });
  expect(await teamMetadata("CRECI")()).toEqual({ title: { absolute: "CRECI · Área da equipe" } });
});

it.each([401, 404, 429, 500, 502])("is the page that does not exist with a %i, title included", async (status) => {
  answers(status);
  await expect(onlyTheTeam()).rejects.toThrow("not found");
  expect(await teamMetadata("CRECI")()).toEqual({ title: { absolute: "Página não encontrada · Imobflix" } });
});

it("is the page that does not exist without an answer", async () => {
  api.mockRejectedValue(new TypeError("no network"));
  expect(await isInTheTeam()).toBe(false);
});

it("does not even ask for who is signed out, nor without the address of the API", async () => {
  sent.cookies.delete("__Host-access");
  expect(await isInTheTeam()).toBe(false);
  sent.cookies.set("__Host-access", { value: "acesso" });
  vi.stubEnv("API_INTERNAL_URL", undefined);
  expect(await isInTheTeam()).toBe(false);
  expect(api).not.toHaveBeenCalled();
});
