import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClientProvider } from "@tanstack/react-query";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { AppShell } from "./app-shell";
import { createQueryClient } from "./providers";

const link = vi.hoisted(() => ({ pending: false }));
vi.mock("next/navigation", () => ({ usePathname: () => "/" }));
vi.mock("next/link", () => ({
  default: ({ prefetch, ...props }: React.ComponentProps<"a"> & { prefetch?: boolean }) => (
    <a {...props} data-ahead={prefetch !== false} />
  ),
  useLinkStatus: () => link,
}));

function open(propertiesEnabled = false) {
  const permissions = ["customer:read", "finance:access", "property:read"];
  const workspace = { id: "conta", role: "owner", permissions };
  server.use(
    http.get("*/api/me", () => HttpResponse.json({ data: { id: "ana", properties_enabled: propertiesEnabled, workspace } })),
  );
  render(
    <QueryClientProvider client={createQueryClient()}>
      <AppShell>Conteúdo</AppShell>
    </QueryClientProvider>,
  );
}
const notAhead = (menu: HTMLElement) =>
  within(menu).getAllByRole("link").filter((each) => each.dataset.ahead === "false").map((each) => each.textContent);

beforeEach(() => {
  link.pending = false;
});

it("loads every page of the menu ahead but Financeiro", async () => {
  open();
  await screen.findAllByRole("link", { name: "Financeiro" });
  const menus = screen.getAllByRole("navigation", { name: "Principal" });
  expect(menus.map(notAhead)).toEqual([["Financeiro"], ["Financeiro"]]);
});

it("loads Financeiro ahead in Mais, which closes on the tap", async () => {
  open(true);
  await screen.findAllByRole("link", { name: "Imóveis" });
  await userEvent.click(screen.getByRole("button", { name: "Mais" }));
  const sheet = await screen.findByRole("dialog");
  expect(within(sheet).getByRole("link", { name: "Financeiro" })).toHaveAttribute("data-ahead", "true");
});

it("says in the item that its page is loading", async () => {
  link.pending = true;
  open();
  expect(await screen.findAllByRole("link", { name: "Financeiro, carregando" })).toHaveLength(2);
});
