import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SettingsList, type Role } from "./settings-list";
import { SignOut } from "./sign-out";

const replace = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({ useRouter: () => ({ replace }) }));

afterEach(() => {
  replace.mockReset();
  vi.restoreAllMocks();
});

const everyone = ["/configuracoes/perfil", "/configuracoes/seguranca", "/configuracoes/membros"];
const managers = [
  "/configuracoes/perfil",
  "/configuracoes/seguranca",
  "/configuracoes/plano",
  "/configuracoes/membros",
  "/configuracoes/auditoria",
];

describe("SettingsList", () => {
  it.each<[Role, string[]]>([
    ["owner", managers],
    ["admin", managers],
    ["broker", everyone],
    ["finance", everyone],
    ["assistant", everyone],
  ])("shows the rows %s can open", (role, hrefs) => {
    render(<SettingsList role={role} />);
    expect(screen.getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual(hrefs);
  });

  it("says how many profile items are missing", () => {
    const { rerender } = render(<SettingsList role="owner" />);
    expect(screen.getByText("Seus dados profissionais.")).toBeInTheDocument();
    rerender(<SettingsList role="owner" missingProfileItems={1} />);
    expect(screen.getByText("Falta 1 item para publicar imóveis.")).toBeInTheDocument();
    rerender(<SettingsList role="owner" missingProfileItems={3} />);
    expect(screen.getByText("Faltam 3 itens para publicar imóveis.")).toBeInTheDocument();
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
    expect(replace).not.toHaveBeenCalled();
    finish();
    await vi.waitFor(() => expect(replace).toHaveBeenCalledWith("/entrar"));
  });

  it("stays on the page with a toast when it fails", async () => {
    const error = vi.spyOn(toast, "error");
    render(<SignOut name="Corretor Exemplo" onSignOut={() => Promise.reject(new Error())} />);
    await userEvent.click(screen.getByRole("button", { name: "Sair" }));
    expect(error).toHaveBeenCalledWith("Não foi possível sair. Tente de novo.");
    expect(await screen.findByRole("button", { name: "Sair" })).toHaveAttribute("aria-disabled", "false");
    expect(replace).not.toHaveBeenCalled();
  });
});
