import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { confirmPerson } from "@/lib/api/send";
import { currentUserKey, switchAccount } from "@/lib/session";
import { server } from "@/test/server";
import type { DeparturePreview } from "../api/use-departure";
import { LeaveBeforeTerms } from "./leave-before-terms";
import { LeavePage } from "./leave-page";

const { leavePage } = vi.hoisted(() => ({ leavePage: vi.fn() }));
vi.mock("@/lib/session", async (original) => ({ ...(await original<object>()), switchAccount: vi.fn() }));
vi.mock("@/lib/api/send", async (original) => ({ ...(await original<object>()), leavePage, tellAccountChange: vi.fn(), confirmPerson: vi.fn() }));

const agency = { id: "conta", name: "Imobiliária Exemplo" };
const other = { id: "outra", name: "Outra Imobiliária" };
const none = { data: [], total: 0 };
const preview: DeparturePreview = {
  properties: { goes: none, held: none, stays: none, removed: 0, leaves_private_notes: false },
  version: "v1",
  goes: { customers: 12, deals: 8 },
  held: { customers: 0, deals: 0 },
  stays: { customers: 0, deals: 0 },
  held_until: null,
  hold_days: 90,
  documents_kept_until: null,
  is_delivery_paused: false,
  attended_by_colleagues: 0,
  removed_customers: 0,
  held_deals: [],
  held_customers: [],
  held_customers_total: 0,
  contestable_deals: [],
  contestable_total: 0,
  member: null,
  ownership_reviews: null,
};

let asked: string[];
let sent: unknown[];
let answer: () => Response;

beforeEach(() => {
  leavePage.mockReset();
  vi.mocked(switchAccount).mockReset();
  asked = [];
  sent = [];
  answer = () => HttpResponse.json({ data: { id: "saida" } }, { status: 201 });
  server.use(
    http.get("*/api/me", () => new HttpResponse(null, { status: 500 })),
    http.get("*/api/departure-preview", ({ request }) => {
      asked.push(new URL(request.url).search);
      return HttpResponse.json({ data: preview });
    }),
    http.get("*/api/departure-preview/customers", () =>
      HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 0 } }),
    ),
    http.post("*/api/member-departures/start", async ({ request }) => {
      sent.push(await request.json());
      return answer();
    }),
  );
});

// As the API answers: without the accounts.
function open(ui: React.ReactNode, terms: object = { agencies_to_leave: [agency] }) {
  const pending_terms = { version: "1.1", effective_on: "2027-01-15", outdated: true, active_workspace_id: "conta", owns_an_account: false, ...terms };
  const shown = renderSignedIn(null);
  shown.client.setQueryData(currentUserKey, (user: object | undefined) => ({ ...user, workspace: null, workspaces: undefined, pending_terms }));
  shown.rerender(ui);
  return shown;
}
const leaving = "Sair da imobiliária";
const confirm = async () => {
  await userEvent.click(await screen.findByRole("button", { name: leaving }));
  await userEvent.type(await screen.findByLabelText("Senha atual"), "certa");
  await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: leaving }));
};

describe("the way in, in the page of the new terms", () => {
  it("shows nothing without an agency to leave", () => {
    open(<LeaveBeforeTerms />, {});
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.queryByText(/sem aceitar/)).not.toBeInTheDocument();
  });

  it("opens each agency in its own account", async () => {
    open(<LeaveBeforeTerms />, { agencies_to_leave: [agency, other], active_workspace_id: null });
    expect(screen.getByRole("button", { name: "Ver a saída de Imobiliária Exemplo" })).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Ver a saída de Outra Imobiliária" }));
    expect(switchAccount).toHaveBeenCalledExactlyOnceWith("outra", "/novos-termos/sair");
  });

  it("says when the account did not change, and may be tried again", async () => {
    vi.mocked(switchAccount).mockRejectedValue(new Error("rede"));
    open(<LeaveBeforeTerms />);
    const button = screen.getByRole("button", { name: "Ver a saída de Imobiliária Exemplo" });
    await userEvent.click(button);
    expect(await screen.findByText(/^Não deu para confirmar se a conta foi trocada\./)).toBeVisible();
    expect(button).toHaveAttribute("aria-disabled", "false");
  });
});

describe("leaving before the new terms", () => {
  it("shows the departure of the active agency, leaves, and goes back to the terms", async () => {
    open(<LeavePage />);
    expect(await screen.findByText("12 clientes e 8 negócios que você vê")).toBeVisible();
    expect(screen.getByRole("heading", { level: 1, name: "Sair de Imobiliária Exemplo" })).toBeVisible();
    expect(screen.getByText(/^Você pode sair antes de aceitar os novos Termos\./)).toBeVisible();
    expect(screen.getByRole("link", { name: "Voltar" })).toHaveAttribute("href", "/novos-termos");
    expect(screen.getByText(/Para criar, é preciso aceitar os novos Termos\./)).toBeVisible();
    expect(screen.queryByRole("link", { name: "Criar conta individual" })).not.toBeInTheDocument();
    // The API refuses the preview with any query.
    expect(asked).toEqual([""]);

    await confirm();
    await waitFor(() => expect(leavePage).toHaveBeenCalledOnce());
    const [path, notice] = leavePage.mock.calls[0];
    expect(notice).toBe("Você saiu de Imobiliária Exemplo. Para ver a sua saída, aceite os novos Termos.");
    const url = new URL(path, "http://site");
    expect(url.pathname).toBe("/novos-termos");
    expect(url.searchParams.get("voltar")).toBe("/configuracoes/seguranca/saidas/saida");
    expect(sent).toEqual([{ member_id: null, version: "v1", current_password: "certa" }]);
  });

  it("says where the customers go when there is an individual account", async () => {
    open(<LeavePage />, { agencies_to_leave: [agency], own_account_name: "Conta da Ana" });
    expect(await screen.findByText(/^Os seus clientes vão para Conta da Ana\./)).toBeVisible();
    expect(screen.queryByText(/Você ainda não tem conta individual/)).not.toBeInTheDocument();
  });

  it("points to the terms when the answer is lost", async () => {
    answer = () => HttpResponse.error();
    open(<LeavePage />);
    await confirm();
    expect(await screen.findByText(/Se a imobiliária ainda aparecer nos novos Termos, você não saiu\.$/)).toBeVisible();
    expect(screen.getByRole("link", { name: "Ver os novos Termos" })).toHaveAttribute("href", "/novos-termos");
    expect(leavePage).not.toHaveBeenCalled();
  });

  it("asks for nothing when the active account is not one to leave", async () => {
    open(<LeavePage />, { agencies_to_leave: [other] });
    expect(await screen.findByRole("heading", { level: 1, name: "Sair da imobiliária" })).toBeVisible();
    expect(screen.queryByRole("button", { name: leaving })).not.toBeInTheDocument();
    expect(asked).toEqual([]);
  });
});

// The last one: from here on the page belongs to this person, as in the browser.
it("tells who left that the account is gone, when the answer is lost", async () => {
  const real = await vi.importActual<typeof import("@/lib/api/send")>("@/lib/api/send");
  vi.mocked(confirmPerson).mockImplementation(real.confirmPerson);
  const leave = vi.fn();
  const stopWatching = real.watchPage({ leave, stop: vi.fn(), recheck: vi.fn() });
  const { client } = open(<LeavePage />);
  const me = client.getQueryData<Parameters<typeof confirmPerson>[0]>(currentUserKey)!;
  real.confirmPerson(me);
  const gone = { ...me, pending_terms: { ...me.pending_terms!, active_workspace_id: null, agencies_to_leave: undefined } };
  server.use(http.get("*/api/me", () => HttpResponse.json({ data: sent.length > 0 ? gone : me })));
  answer = () => HttpResponse.error();
  await confirm();
  await waitFor(() => expect(leave).toHaveBeenCalled());
  expect(leave).toHaveBeenCalledWith({
    lostAccount: { personId: me.id, name: "Imobiliária Exemplo", choosing: false },
  });
  stopWatching();
});
