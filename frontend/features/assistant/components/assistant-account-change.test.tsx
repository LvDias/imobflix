import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";

vi.mock("next/navigation", () => ({ usePathname: () => "/", notFound: vi.fn() }));

const accounts = [
  { id: "conta-a", name: "Conta A", kind: "agency", role: "owner" },
  { id: "conta-b", name: "Conta B", kind: "agency", role: "owner" },
];
let active: string;
let status: "off" | "on";
let sent: string[];

beforeEach(() => {
  // The account of the page is kept by the module that sends the requests.
  vi.resetModules();
  active = "conta-a";
  sent = [];
  const write = ({ request }: { request: Request }) => {
    sent.push(request.method);
    return new HttpResponse(null, { status: 500 });
  };
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({
        data: { id: "ana", name: "Ana Exemplo", workspace: { id: active, role: "owner", permissions: [] }, workspaces: accounts },
      }),
    ),
    http.get("*/api/assistant", () =>
      HttpResponse.json({ data: { status, text_version: 1, accepted: false, can_manage: true } }),
    ),
    http.put("*/api/assistant", write),
    http.post("*/api/assistant/acceptances", write),
  );
});

async function openPage() {
  const { PersonWatch } = await import("@/components/shared/person-watch");
  const { AssistantEntry, AssistantProvider } = await import("./assistant-entry");
  const { AssistantPage } = await import("./assistant-page");
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <PersonWatch>
        <AssistantProvider>
          <AssistantEntry place="bar" />
          <AssistantPage />
        </AssistantProvider>
      </PersonWatch>
    </QueryClientProvider>,
  );
}

async function switchInAnotherTab() {
  active = "conta-b";
  const otherTab = new BroadcastChannel("session");
  otherTab.postMessage("account");
  await screen.findByText(/^A conta ativa mudou em outra aba\./);
  otherTab.close();
  return document.querySelector<HTMLElement>("[data-account-changed]")!;
}

it("does not turn the chat on for the account chosen in another tab", async () => {
  status = "off";
  await openPage();
  await userEvent.click(await screen.findByRole("checkbox", { name: "Li e aceito, em nome da conta Conta A." }));
  const stopped = await switchInAnotherTab();
  const button = within(stopped).getByText("Ligar para a conta");
  button.click();
  button.closest("form")?.requestSubmit();
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(sent).toEqual([]);
});

it("does not record the notice of a person for the account chosen in another tab", async () => {
  status = "on";
  await openPage();
  await userEvent.click(await screen.findByRole("button", { name: "Ajuda com IA" }));
  const before = await screen.findByText("Continuar");
  const stopped = await switchInAnotherTab();
  expect(within(stopped).queryByText("Continuar")).not.toBeInTheDocument();
  before.click();
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(sent).toEqual([]);
});
