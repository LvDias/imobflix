import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, describe, expect, it, vi } from "vitest";
import { replaceDocument, signOut } from "@/lib/session";
import { server } from "@/test/server";
import { SettingsList } from "./settings-list";
import { SettingsPage } from "./settings-page";
import { SignOut } from "./sign-out";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));

afterEach(() => {
  vi.mocked(replaceDocument).mockReset();
  vi.restoreAllMocks();
});

const everyone = ["/configuracoes/perfil", "/configuracoes/seguranca", "/configuracoes/membros"];
const managers = [
  "/configuracoes/perfil",
  "/configuracoes/seguranca",
  "/configuracoes/plano",
  "/configuracoes/membros",
  "/configuracoes/funil",
  "/configuracoes/formularios",
  "/configuracoes/auditoria",
];

describe("SettingsList", () => {
  it.each([
    [["billing:read", "audit:read", "customer:read", "workspace:write"], managers],
    [["billing:read"], managers.filter((href) => !/auditoria|funil|formularios/.test(href))],
    [["audit:read"], managers.filter((href) => !/plano|funil|formularios/.test(href))],
    [["customer:read"], managers.filter((href) => !/plano|formularios|auditoria/.test(href))],
    [["member:read"], everyone],
  ])("shows the rows that %o can open", (permissions, hrefs) => {
    render(<SettingsList permissions={permissions} />);
    expect(screen.getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual(hrefs);
  });

  it.each([
    [true, ["customer:manage"], 1],
    [true, ["customer:read"], 0],
    [false, ["customer:manage"], 0],
  ])("with the templates turned on: %s, and %o, shows their row %i times", (hasContractTemplates, permissions, rows) => {
    render(<SettingsList permissions={permissions} hasContractTemplates={hasContractTemplates} />);
    expect(screen.queryAllByRole("link", { name: /^Modelos de contrato/ })).toHaveLength(rows);
  });

  it("says how many profile items are missing", () => {
    const { rerender } = render(<SettingsList permissions={[]} />);
    expect(screen.getByText("Seus dados profissionais.")).toBeInTheDocument();
    rerender(<SettingsList permissions={[]} missingProfileItems={1} />);
    expect(screen.getByText("Falta 1 item no seu perfil.")).toBeInTheDocument();
    rerender(<SettingsList permissions={[]} missingProfileItems={3} />);
    expect(screen.getByText("Faltam 3 itens no seu perfil.")).toBeInTheDocument();
  });
});

describe("SignOut", () => {
  it("shows Saindo…, ignores a second click and goes to /entrar", async () => {
    let finish = () => {};
    const onSignOut = vi.fn(() => new Promise<void>((resolve) => (finish = resolve)));
    render(<SignOut name="Corretor Exemplo" onSignOut={onSignOut} />);
    expect(screen.getByText("Corretor Exemplo")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Sair" }));
    await userEvent.click(screen.getByRole("button", { name: "Saindo…" }));
    expect(onSignOut).toHaveBeenCalledOnce();
    expect(replaceDocument).not.toHaveBeenCalled();
    finish();
    await vi.waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar"));
  });

  it("says that the account may still be open here, and what to do, when the answer was lost", async () => {
    const error = vi.spyOn(toast, "error");
    render(<SignOut name="Corretor Exemplo" onSignOut={() => Promise.reject(new Error())} />);
    await userEvent.click(screen.getByRole("button", { name: "Sair" }));
    expect(error).toHaveBeenCalledWith(
      "Não deu para confirmar se você saiu. Verifique sua conexão e toque de novo em Sair. Até lá, a conta pode continuar aberta neste aparelho. Se ele não é seu e isso não funcionar, entre no Imobflix pelo seu celular e, em Segurança, encerre a sessão dele.",
      expect.objectContaining({ duration: Infinity }),
    );
    expect(await screen.findByRole("button", { name: "Sair" })).toHaveAttribute("aria-disabled", "false");
    expect(replaceDocument).not.toHaveBeenCalled();
  });
});

describe("SettingsPage", () => {
  it("shows the signed-in person, the rows they can open, and signs out through the API", async () => {
    let signedOut = false;
    server.use(
      http.get("*/api/me", () =>
        HttpResponse.json({
          data: {
            id: "1",
            name: "Ana Exemplo",
            email: "ana@exemplo.com",
            phone: "+5511912345678",
            workspace: { id: "2", role: "broker", permissions: ["member:read"] },
          },
        }),
      ),
      http.post("*/api/sign-out", () => {
        signedOut = true;
        return new HttpResponse(null, { status: 204 });
      }),
    );
    render(
      <QueryClientProvider client={new QueryClient()}>
        <SettingsPage />
      </QueryClientProvider>,
    );
    expect(await screen.findByText("Ana Exemplo")).toBeInTheDocument();
    expect(screen.getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual(everyone);
    await userEvent.click(screen.getByRole("button", { name: "Sair" }));
    await vi.waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar"));
    expect(signedOut).toBe(true);
  });

  it("stays signed in when the API refuses the sign-out", async () => {
    server.use(http.post("*/api/sign-out", () => new HttpResponse(null, { status: 500 })));
    await expect(signOut()).rejects.toThrow();
  });
});
