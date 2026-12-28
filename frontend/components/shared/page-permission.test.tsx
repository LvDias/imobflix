import { QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { FormSheet, FormSheetFooter } from "./form-sheet";
import { ContractTemplatesOnly, PagePermission, PhotoLogoOnly, RentalFeesOnly, RentalMonthsOnly, SiteOnly } from "./page-permission";
import { PageHeader } from "./page-header";
import { createQueryClient } from "./providers";

type User = components["schemas"]["CurrentUserDto"];

const route = vi.hoisted(() => ({ pathname: "/financeiro/avisos" }));
vi.mock("next/navigation", () => ({ usePathname: () => route.pathname }));

const lost = "O que você digitou não foi salvo.";
const as = (...permissions: string[]) => ({ id: "ana", workspace: { id: "conta", role: "admin", permissions } }) as unknown as User;

function open(page: React.ReactNode, user = as("finance:access")) {
  const client = createQueryClient();
  client.setQueryDefaults(currentUserKey, { staleTime: Infinity });
  client.setQueryData(currentUserKey, user);
  render(
    <QueryClientProvider client={client}>
      <main><PagePermission>{page}</PagePermission></main>
      <Toaster />
    </QueryClientProvider>,
  );
  return async () => {
    act(() => void client.setQueryData(currentUserKey, as("customer:read")));
    expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
  };
}

const sheet = (state: { dirty: boolean; pending: boolean }) => (
  <FormSheet trigger={<button>Abrir</button>} title="Cobrança" open onOpenChange={() => {}}>
    <form><FormSheetFooter {...state} /></form>
  </FormSheet>
);

afterEach(() => {
  toast.dismiss();
  route.pathname = "/financeiro/avisos";
});

it.each([
  ["a member who only reads", true, ["property:read"], "Página não encontrada"],
  ["an account without the site", undefined, ["workspace:write"], "Página não encontrada"],
  ["the owner", true, ["workspace:write"], "Meu site"],
])("Meu site, for %s", async (_who, site_enabled, permissions, title) => {
  route.pathname = "/meu-site";
  open(<PageHeader title="Meu site" />, { ...as(...permissions), site_enabled } as User);
  expect(await screen.findByRole("heading", { level: 1 })).toHaveTextContent(title);
});

it("takes the focus to the title also with nothing typed", async () => {
  // The title that opens the app does not take it, only the next ones.
  const lose = open(<><PageHeader title="Avisos" />{sheet({ dirty: false, pending: false })}</>);
  await act(() => new Promise((resolve) => setTimeout(resolve)));
  await lose();
  await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Financeiro" })).toHaveFocus());
});

it.each([
  ["of another page, left behind and still there", false, 0],
  ["of its own", true, 1],
])("in the page of a single part, looks at the sheet %s", async (_which, isShown, notices) => {
  const client = createQueryClient();
  const reader = (...permissions: string[]) => ({ ...as("finance:access", ...permissions), rental_months_enabled: true }) as User;
  client.setQueryDefaults(currentUserKey, { staleTime: Infinity });
  client.setQueryData(currentUserKey, reader("customer:document"));
  const typed = sheet({ dirty: true, pending: false });
  render(
    <QueryClientProvider client={client}>
      <main>
        {!isShown && typed}
        <RentalMonthsOnly>{isShown ? typed : <p>Aluguéis</p>}</RentalMonthsOnly>
      </main>
      <Toaster />
    </QueryClientProvider>,
  );
  const footer = document.querySelector<HTMLElement>("[data-slot=form-sheet-footer]")!;
  footer.checkVisibility = () => isShown;
  act(() => void client.setQueryData(currentUserKey, reader()));
  expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
  await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
  expect(screen.queryAllByText(lost)).toHaveLength(notices);
});

it("opens the fees of the rentals only while their reviews are on", async () => {
  const client = createQueryClient();
  client.setQueryDefaults(currentUserKey, { staleTime: Infinity });
  client.setQueryData(currentUserKey, { ...as("finance:access"), rental_fees_enabled: true });
  render(
    <QueryClientProvider client={client}>
      <main>
        <RentalFeesOnly>
          <p>Taxas</p>
        </RentalFeesOnly>
      </main>
    </QueryClientProvider>,
  );
  expect(screen.getByText("Taxas")).toBeInTheDocument();
  act(() => void client.setQueryData(currentUserKey, as("finance:access")));
  expect(await screen.findByRole("heading", { level: 1, name: "Página não encontrada" })).toBeInTheDocument();
  expect(screen.queryByText("Taxas")).not.toBeInTheDocument();
});

it.each([
  ["to who may edit them", true, ["customer:manage"], "Modelos"],
  ["not to who only uses them", true, ["customer:read"], "Acesso não permitido"],
  ["to nobody while they are turned off", false, ["customer:manage"], "Página não encontrada"],
])("shows the templates of contracts %s", async (_who, contract_templates_enabled, permissions, shown) => {
  const client = createQueryClient();
  client.setQueryDefaults(currentUserKey, { staleTime: Infinity });
  client.setQueryData(currentUserKey, { ...as(...permissions), contract_templates_enabled });
  render(
    <QueryClientProvider client={client}>
      <ContractTemplatesOnly><p>Modelos</p></ContractTemplatesOnly>
    </QueryClientProvider>,
  );
  expect(await screen.findAllByText(shown)).not.toHaveLength(0);
  expect(screen.queryAllByText("Modelos")).toHaveLength(shown === "Modelos" ? 1 : 0);
});

it.each([
  ["to who sees the properties", true, ["property:read"], "Exemplo"],
  ["not to who does not see them", true, ["finance:access"], "Acesso não permitido"],
  ["to nobody while they are turned off", false, ["property:read"], "Página não encontrada"],
])("shows the logo of the photos %s", async (_who, properties_enabled, permissions, shown) => {
  open(<PhotoLogoOnly><p>Exemplo</p></PhotoLogoOnly>, { ...as("finance:access", ...permissions), properties_enabled });
  expect(await screen.findAllByText(shown)).not.toHaveLength(0);
  expect(screen.queryAllByText("Exemplo")).toHaveLength(shown === "Exemplo" ? 1 : 0);
});

it("says that the text of a sheet is gone with the page, once, and takes the focus to the title", async () => {
  const lose = open(sheet({ dirty: true, pending: false }));
  await lose();
  expect(screen.getAllByText(lost)).toHaveLength(1);
  await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Financeiro" })).toHaveFocus());
});

it("says it of a form of the page itself", async () => {
  const lose = open(<form><input aria-label="Nome" /></form>);
  await userEvent.type(screen.getByLabelText("Nome"), "Texto digitado");
  await lose();
  expect(screen.getByText(lost)).toBeInTheDocument();
});

it("says both what may have been saved and what was only typed, in two sheets", async () => {
  const sent = "O envio de “Cobrança” pode ter sido salvo. Confira antes de repetir.";
  const lose = open(<>{sheet({ dirty: true, pending: false })}{sheet({ dirty: true, pending: false })}</>);
  document.querySelector("[data-slot=form-sheet-footer]")!.setAttribute("data-unconfirmed", sent);
  await lose();
  expect(screen.getByText(`${sent} O que você digitou depois não foi salvo.`)).toBeInTheDocument();
});

it.each([
  ["nothing was typed", sheet({ dirty: false, pending: false })],
  ["the sheet is being sent", sheet({ dirty: true, pending: true })],
])("says nothing of a text when %s", async (_when, page) => {
  await open(page)();
  expect(screen.queryByText(lost)).not.toBeInTheDocument();
});

it("says nothing when the page was never open", () => {
  open(sheet({ dirty: true, pending: false }), as("customer:read"));
  expect(screen.getByText("Acesso não permitido")).toBeInTheDocument();
  expect(screen.queryByText(lost)).not.toBeInTheDocument();
});

it.each([
  ["without a site", false, ["workspace:write"], "Página não encontrada"],
  ["without the permission", true, ["finance:access"], "Acesso não permitido"],
  ["with both", true, ["workspace:write"], "Escolha"],
])("opens a page of “Meu site” %s", async (_name, site_enabled, permissions, text) => {
  open(<SiteOnly title="Modelos"><p>Escolha</p></SiteOnly>, { ...as("finance:access", ...permissions), site_enabled });
  expect((await screen.findAllByText(text))[0]).toBeInTheDocument();
  expect(screen.queryAllByText("Escolha")).toHaveLength(text === "Escolha" ? 1 : 0);
});
