import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, expect, it, vi } from "vitest";
import { brandName } from "@/lib/brand";
import { legalVersions, versionText } from "@/lib/legal";
import { legalTexts } from "@/lib/legal-texts";
import { server } from "@/test/server";
import { LegalBody, LegalInForce, LegalOfVersion } from "./legal-document";

vi.mock("next/navigation", async (original) => ({
  ...(await original<typeof import("next/navigation")>()),
  notFound: () => {
    throw new Error("not found");
  },
}));

const [first] = legalVersions;
const names = ["1.1", "1.0"];

afterEach(() => {
  vi.unstubAllEnvs();
  legalVersions.splice(0, Infinity, first);
  for (const name of names) delete legalTexts[name];
});

function publishTwo() {
  legalVersions.unshift(
    { number: "1.1", effectiveOn: "2027-06-01", changes: ["Outra"] },
    { number: "1.0", effectiveOn: "2027-01-15", changes: ["Uma"] },
  );
  for (const name of names) {
    legalTexts[name] = { terms: [{ body: [`Termos ${name}`] }], privacy: [{ body: [`Privacidade ${name}`] }] };
  }
}
const inForce = (version: string) => http.get("*/api/terms", () => HttpResponse.json({ data: { version } }));
function open(page: React.ReactNode) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(<QueryClientProvider client={client}>{page}</QueryClientProvider>);
}

it("shows version, placeholder and the other page, with support as plain text while unset, and asks nothing", () => {
  vi.stubEnv("NEXT_PUBLIC_SUPPORT_EMAIL", "");
  open(<LegalInForce document="terms" />);
  expect(screen.getByRole("heading", { level: 1, name: "Termos de uso" })).toBeInTheDocument();
  expect(screen.getByText("Versão 0.1, de 21 de dezembro de 2026.")).toBeInTheDocument();
  expect(
    screen.getByText(`Texto provisório. A versão final será publicada antes da abertura do ${brandName}.`),
  ).toBeInTheDocument();
  expect(screen.getByText("Dúvidas? Fale com o suporte.")).toBeInTheDocument();
  expect(screen.getAllByRole("link")).toHaveLength(2);
  expect(screen.getByRole("link", { name: "Política de privacidade" })).toHaveAttribute("href", "/privacidade");
  expect(screen.getByRole("link", { name: "Licenças de terceiros" })).toHaveAttribute("href", "/licencas.txt");
});

it("shows the address of the support when it is configured", () => {
  vi.stubEnv("NEXT_PUBLIC_SUPPORT_EMAIL", "suporte@exemplo.com");
  open(<LegalInForce document="terms" />);
  expect(screen.getByRole("link", { name: "suporte@exemplo.com" })).toHaveAttribute("href", "mailto:suporte@exemplo.com");
  expect(screen.getByText(/^Dúvidas\?/)).toHaveTextContent("Dúvidas? Escreva para suporte@exemplo.com.");
});

it("shows the text in force, the way to the one that comes and to the previous ones", async () => {
  publishTwo();
  server.use(inForce("1.0"));
  open(<LegalInForce document="privacy" />);
  expect(await screen.findByText("Privacidade 1.0")).toBeInTheDocument();
  expect(screen.getByText("Versão 1.0, de 15 de janeiro de 2027.")).toBeInTheDocument();
  expect(screen.queryByText("Privacidade 1.1")).not.toBeInTheDocument();
  expect(screen.getByText("A versão 1.1 vale a partir de 01/06/2027.")).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Ler a versão 1.1" })).toHaveAttribute("href", "/privacidade/1.1");
  expect(screen.getByRole("heading", { level: 2, name: "Versões anteriores" })).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Versão 0.1, de 21 de dezembro de 2026" })).toHaveAttribute(
    "href",
    "/privacidade/0.1",
  );
});

it.each([
  ["cannot be read", () => http.get("*/api/terms", () => new HttpResponse(null, { status: 500 }))],
  ["is one this page does not have", () => inForce("9.9")],
])("never says that a version is in force when it %s, and leads to each one", async (_, answer) => {
  publishTwo();
  server.use(answer());
  open(<LegalInForce document="terms" />);
  expect(await screen.findByRole("alert")).toHaveTextContent("Não foi possível saber qual versão vale hoje.");
  expect(screen.getAllByRole("link", { name: /^Versão/ }).map((link) => link.getAttribute("href"))).toEqual([
    "/termos/1.1",
    "/termos/1.0",
    "/termos/0.1",
  ]);
  expect(screen.queryByText(/^Termos 1/)).not.toBeInTheDocument();
});

it("shows the text when trying again works", async () => {
  publishTwo();
  server.use(http.get("*/api/terms", () => new HttpResponse(null, { status: 500 })));
  open(<LegalInForce document="terms" />);
  const again = await screen.findByRole("button", { name: "Tentar novamente" });
  server.use(inForce("1.1"));
  await userEvent.click(again);
  expect(await screen.findByText("Termos 1.1")).toBeInTheDocument();
});

it("opens each version by its number, with the other text of the same one, and no other number", () => {
  publishTwo();
  open(<LegalOfVersion document="terms" number="1.1" />);
  expect(screen.getByText("Termos 1.1")).toBeInTheDocument();
  expect(screen.getByText(versionText(legalVersions[0]))).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Ver a versão em vigor" })).toHaveAttribute("href", "/termos");
  expect(screen.getByRole("link", { name: "Política de privacidade" })).toHaveAttribute("href", "/privacidade/1.1");
  expect(() => LegalOfVersion({ document: "terms", number: "9.9" })).toThrow("not found");
});

it("writes titles, paragraphs and lists", () => {
  open(<LegalBody text={[{ body: ["Começo"] }, { title: "1. Quem somos", body: ["Um parágrafo", ["Um", "Dois"]] }]} />);
  expect(screen.getByRole("heading", { level: 2, name: "1. Quem somos" })).toBeInTheDocument();
  expect(screen.getAllByRole("listitem").map((line) => line.textContent)).toEqual(["Um", "Dois"]);
});
