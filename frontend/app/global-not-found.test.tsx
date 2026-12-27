import { render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { answerOf } from "@/e2e/broker-site-api";
import { MissingPage } from "@/features/broker-site/components/missing-page";
import GlobalNotFound, { generateMetadata } from "./global-not-found";
import NotFound from "./not-found";

const sent = vi.hoisted(() => ({ headers: new Headers() }));
vi.mock("next/headers", () => ({ headers: () => Promise.resolve(sent.headers) }));
vi.mock("next/navigation", async (original) => ({ ...(await original<object>()), usePathname: () => "/corretor/ana-exemplo" }));
vi.mock("./layout", () => ({ default: ({ children }: { children: React.ReactNode }) => children, metadata: { description: "do aplicativo" } }));
vi.mock("./(site)/layout", () => ({ default: ({ children }: { children: React.ReactNode }) => children }));

const asked = (pathname?: string) => {
  sent.headers = new Headers(pathname ? { "x-site-page": pathname } : {});
};
const shown = async (pathname: string) => {
  render(await MissingPage({ pathname }));
  return screen.getByRole("heading", { level: 1 }).textContent;
};

const api = vi.fn<typeof fetch>((input) => {
  const { status, body } = answerOf(new URL((input as Request).url));
  return Promise.resolve(Response.json(body, { status }));
});

beforeEach(() => {
  asked();
  api.mockClear();
  vi.stubEnv("API_INTERNAL_URL", "http://api.example:8080");
  vi.stubGlobal("fetch", api);
});

it("keeps the page of the app for an address of the app", async () => {
  expect((await generateMetadata()).title).toBe("Página não encontrada · Imobflix");
  const page = await GlobalNotFound();
  expect(page.props.children.type).toBe(NotFound);
  expect(api).not.toHaveBeenCalled();
});

it("shows the page of the site for an address of a site", async () => {
  asked("/corretor/ana-exemplo/imoveis/casa-im-9999");
  expect((await generateMetadata()).title).toEqual({ absolute: "Este imóvel não está neste site · Ana Exemplo" });
  const page = await GlobalNotFound();
  expect(page.props.children.props.children.type).toBe(MissingPage);
});

it("keeps the broker and the way to the other properties when a property is not there", async () => {
  expect(await shown("/corretor/ana-exemplo/imoveis/casa-im-9999")).toBe("Este imóvel não está neste site.");
  expect(screen.getByRole("banner")).toHaveTextContent("Ana Exemplo");
  expect(screen.getByRole("link", { name: "Ver imóveis" })).toHaveAttribute("href", "/corretor/ana-exemplo/imoveis");
});

it.each(["/corretor/ninguem", "/corretor/ninguem/imoveis/casa-im-0042", "/corretor/ana-exemplo/outra"])(
  "says nothing of a broker at %s",
  async (pathname) => {
    expect(await shown(pathname)).toBe("Esta página não está disponível.");
    expect(screen.queryByRole("banner")).not.toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/Ana Exemplo|CRECI/);
    asked(pathname);
    expect((await generateMetadata()).title).toBe("Esta página não está disponível.");
  },
);

it("says nothing of a broker while the address of the API is not set", async () => {
  vi.stubEnv("API_INTERNAL_URL", undefined);
  expect(await shown("/corretor/ana-exemplo/imoveis/casa-im-0042")).toBe("Esta página não está disponível.");
  expect(api).not.toHaveBeenCalled();
});
