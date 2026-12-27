import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClientProvider } from "@tanstack/react-query";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { AppShell } from "./app-shell";
import { MenuCount } from "./menu-count";
import { PagePermission } from "./page-permission";
import { createQueryClient } from "./providers";

const route = vi.hoisted(() => ({ pathname: "/" }));
vi.mock("next/navigation", () => ({ usePathname: () => route.pathname }));

const texts = (container: HTMLElement) => within(container).getAllByRole("link").map((link) => link.textContent);

function open(pathname: string, permissions: string[], counters?: React.ComponentProps<typeof AppShell>["counters"], propertiesEnabled = false) {
  route.pathname = pathname;
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({
        data: {
          id: "ana",
          name: "Ana Exemplo",
          email: "ana@exemplo.com",
          phone: "+5511912345678",
          properties_enabled: propertiesEnabled,
          rental_months_enabled: false,
          rental_fees_enabled: false,
          contract_templates_enabled: false,
          workspace: { id: "conta", role: "finance", permissions },
        },
      }),
    ),
  );
  render(
    <QueryClientProvider client={createQueryClient()}>
      <AppShell counters={counters}>
        <PagePermission>
          <p>Conteúdo</p>
        </PagePermission>
      </AppShell>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  route.pathname = "/";
});

describe("navigation by permission", () => {
  it("leaves out Clientes and Negócios without customer:read", async () => {
    open("/", ["member:read", "finance:access"]);
    await screen.findAllByRole("link", { name: "Financeiro" });
    const [sidebar, bar] = screen.getAllByRole("navigation", { name: "Principal" });
    expect(texts(sidebar)).toEqual(["Início", "Painel", "Financeiro", "Afiliados", "Publicações", "Configurações"]);
    expect(texts(bar)).toEqual(["Início", "Financeiro", "Painel", "Configurações"]);
    await userEvent.click(within(bar).getByRole("button", { name: "Mais" }));
    expect(texts(await screen.findByRole("dialog"))).toEqual(["Afiliados", "Publicações"]);
  });

  it("keeps the places of the hidden items until it knows the person", async () => {
    open("/", ["finance:access"]);
    const [sidebar, bar] = screen.getAllByRole("navigation", { name: "Principal" });
    expect(sidebar.querySelectorAll("li")).toHaveLength(11);
    expect(bar.querySelectorAll("li")).toHaveLength(5);
    expect(texts(bar)).toEqual(["Início"]);
    await waitFor(() => expect(texts(bar)).toEqual(["Início", "Financeiro", "Painel", "Configurações"]));
    expect(sidebar.querySelectorAll("li")).toHaveLength(6);
  });

  it("shows them with customer:read", async () => {
    open("/clientes/ana", ["customer:read"]);
    expect(await screen.findByText("Conteúdo")).toBeInTheDocument();
    const [sidebar, bar] = screen.getAllByRole("navigation", { name: "Principal" });
    expect(texts(sidebar)).toHaveLength(8);
    expect(texts(sidebar)).not.toContain("Financeiro");
    expect(texts(bar)).toEqual(["Início", "Clientes", "Negócios", "Painel"]);
  });

  it("puts the count beside Financeiro only for who can open it", async () => {
    const Counter = vi.fn(() => <MenuCount count={4} />);
    const counters = { "/financeiro": <Counter /> };
    open("/", ["finance:access"], counters);
    const [sidebar, bar] = screen.getAllByRole("navigation", { name: "Principal" });
    expect(await within(sidebar).findByRole("link", { name: "Financeiro, 4 para ver" })).toHaveTextContent("Financeiro (4)");
    expect(within(bar).getByRole("link", { name: "Financeiro, 4 para ver" })).toBeInTheDocument();
    cleanup();
    Counter.mockClear();
    open("/", ["customer:read"], counters);
    expect((await screen.findAllByRole("link", { name: "Clientes" })).length).toBeGreaterThan(0);
    expect(Counter).not.toHaveBeenCalled();
  });

  it.each(["/financeiro", "/financeiro/ajustes"])("refuses %s without finance:access", async (pathname) => {
    open(pathname, ["customer:read"]);
    expect(await screen.findByText("Você não tem permissão para ver esta página.")).toBeInTheDocument();
    expect(screen.queryByText("Conteúdo")).not.toBeInTheDocument();
  });

  it.each(["/clientes", "/clientes/ana", "/negocios"])("refuses %s opened by its address", async (pathname) => {
    open(pathname, ["finance:access"]);
    expect(await screen.findByText("Você não tem permissão para ver esta página.")).toBeInTheDocument();
    expect(screen.queryByText("Conteúdo")).not.toBeInTheDocument();
  });

  describe("Imóveis", () => {
    const broker = ["customer:read", "finance:access", "property:read"];

    it("takes a direct place on the phone when it is on", async () => {
      open("/imoveis", broker, undefined, true);
      expect(await screen.findByText("Conteúdo")).toBeInTheDocument();
      const [sidebar, bar] = screen.getAllByRole("navigation", { name: "Principal" });
      expect(texts(sidebar)).toContain("Imóveis");
      expect(texts(bar)).toEqual(["Início", "Clientes", "Negócios", "Imóveis"]);
      await userEvent.click(within(bar).getByRole("button", { name: "Mais" }));
      expect(texts(await screen.findByRole("dialog"))).toContain("Financeiro");
    });

    it("moves the count of Financeiro to Mais with it", async () => {
      open("/", broker, { "/financeiro": <MenuCount count={4} /> }, true);
      const bar = screen.getAllByRole("navigation", { name: "Principal" })[1];
      const more = await within(bar).findByRole("button", { name: "Mais, 4 para ver" });
      await userEvent.click(more);
      const item = within(await screen.findByRole("dialog")).getByRole("link", { name: "Financeiro, 4 para ver" });
      expect(item).toHaveAttribute("href", "/financeiro");
      cleanup();
      open("/", broker, { "/financeiro": <MenuCount count={4} /> });
      await waitFor(() => expect(screen.getAllByRole("link", { name: "Financeiro, 4 para ver" })).toHaveLength(2));
      expect(screen.getByRole("button", { name: "Mais" })).toBeInTheDocument();
    });

    it.each(["/imoveis", "/imoveis/removidos", "/imoveis/qualquer"])("does not exist while it is off: %s", async (pathname) => {
      open(pathname, broker);
      expect(await screen.findByRole("heading", { level: 1, name: "Página não encontrada" })).toBeInTheDocument();
      expect(screen.queryByText("Conteúdo")).not.toBeInTheDocument();
      expect(screen.queryByRole("link", { name: "Imóveis" })).not.toBeInTheDocument();
    });

    it("is refused without property:read, and off wins over the permission", async () => {
      open("/imoveis", ["finance:access"], undefined, true);
      expect(await screen.findByText("Você não tem permissão para ver esta página.")).toBeInTheDocument();
      expect(screen.queryByRole("link", { name: "Imóveis" })).not.toBeInTheDocument();
      cleanup();
      open("/imoveis", ["finance:access"]);
      expect(await screen.findByRole("heading", { level: 1, name: "Página não encontrada" })).toBeInTheDocument();
    });
  });
});
