import { render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { brandName } from "@/lib/brand";
import { LegalPage } from "./legal-page";

afterEach(() => vi.unstubAllEnvs());

const page = <LegalPage title="Termos de uso" other={{ label: "Política de privacidade", href: "/privacidade" }} />;

it("shows version, placeholder and the other page, with support as plain text while unset", () => {
  vi.stubEnv("NEXT_PUBLIC_SUPPORT_EMAIL", "");
  render(page);
  expect(screen.getByRole("heading", { level: 1, name: "Termos de uso" })).toBeInTheDocument();
  expect(screen.getByText(/^Versão .+, de .+\.$/)).toBeInTheDocument();
  expect(
    screen.getByText(`Texto provisório. A versão final será publicada antes da abertura do ${brandName}.`),
  ).toBeInTheDocument();
  expect(screen.getByText("Dúvidas? Fale com o suporte.")).toBeInTheDocument();
  expect(screen.getAllByRole("link")).toHaveLength(1);
  expect(screen.getByRole("link", { name: "Política de privacidade" })).toHaveAttribute("href", "/privacidade");
});

it("links the word suporte when the support e-mail is configured", () => {
  vi.stubEnv("NEXT_PUBLIC_SUPPORT_EMAIL", "suporte@exemplo.com");
  render(page);
  expect(screen.getByRole("link", { name: "suporte" })).toHaveAttribute("href", "mailto:suporte@exemplo.com");
});
