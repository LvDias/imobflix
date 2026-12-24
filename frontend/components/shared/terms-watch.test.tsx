import { focusManager, QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { Activity, useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";

vi.mock("next/navigation", () => ({ usePathname: () => window.location.pathname }));

const workspace = { id: "conta-a", permissions: [] };
const account = { id: "ana", name: "Ana Exemplo", workspace, workspaces: [{ id: "conta-a", name: "Conta A" }] };
const asking = {
  id: "ana",
  name: "Ana Exemplo",
  workspace: null,
  pending_terms: { version: "1.0", effective_on: "2027-01-15", outdated: true, active_workspace_id: "conta-a" },
};
const replaceDocument = vi.fn();
let isDue: boolean;
let current: unknown;
let reads: number;
let writes: { account: string | null; body: unknown }[];

beforeEach(() => {
  vi.resetModules();
  replaceDocument.mockReset();
  window.history.replaceState(null, "", "/clientes?pagina=2");
  isDue = false;
  current = account;
  reads = 0;
  writes = [];
  const refuse = () => HttpResponse.json({ error: { code: "terms_outdated", message: "Erro", field: null } }, { status: 403 });
  server.use(
    http.get("*/api/me", () => HttpResponse.json({ data: isDue ? asking : current })),
    http.get("*/api/subscription", () => {
      reads++;
      return isDue ? refuse() : HttpResponse.json({ data: { name: "Plano de exemplo" } });
    }),
    http.patch("*/api/contacts/:id", async ({ request }) => {
      if (isDue) return refuse();
      writes.push({ account: request.headers.get("X-Workspace-Id"), body: await request.json() });
      return HttpResponse.json({ data: {} });
    }),
  );
});
afterEach(() => focusManager.setFocused(undefined));

// `Text`: a page with a field and no sheet, which may be hidden as Next does on a change of page.
async function openPage(text = false) {
  vi.doMock("@/lib/session", async (original) => ({
    ...(await original<typeof import("@/lib/session")>()),
    replaceDocument,
  }));
  const { useCurrentUser } = await import("@/lib/session");
  const { api, ApiError } = await import("@/lib/api/client");
  const { PersonWatch } = await import("./person-watch");
  const { TermsChanged, TermsPageNotice, TermsWatch } = await import("./terms-watch");
  const { SaveFailure } = await import("./save-failure");
  const { FormSheet, FormSheetFooter } = await import("./form-sheet");
  function Edit() {
    const [text, setText] = useState("");
    const [failure, setFailure] = useState<Error>();
    return (
      <form
        onSubmit={async (event) => {
          event.preventDefault();
          setFailure(undefined);
          try {
            const { error, response } = await api.PATCH("/api/contacts/{id}", {
              params: { path: { id: "x" } },
              body: { version: 7, name: text } as never,
            });
            if (!response.ok) setFailure(new ApiError(response, error));
          } catch {}
        }}
      >
        {failure && <SaveFailure error={failure} />}
        <input aria-label="Nome" value={text} onChange={(event) => setText(event.target.value)} />
        <FormSheetFooter dirty={text !== ""} pending={false} />
      </form>
    );
  }
  function Page() {
    const { data: user } = useCurrentUser();
    const plan = useQuery({
      queryKey: ["plano"],
      enabled: Boolean(user),
      queryFn: async () => {
        const { data, error, response } = await api.GET("/api/subscription");
        if (!data) throw new ApiError(response, error);
        return data.data as unknown as { name: string };
      },
    });
    if (plan.error instanceof ApiError && plan.error.status === 403) return <p>Acesso não permitido</p>;
    return (
      <>
        <p>{plan.data?.name}</p>
        <FormSheet title="Editar cliente" open={Boolean(plan.data)} onOpenChange={() => {}}>
          <Edit />
        </FormSheet>
      </>
    );
  }
  function Text() {
    const { data: user } = useCurrentUser();
    const [hidden, setHidden] = useState(false);
    const [comment, setComment] = useState("");
    if (!user) return null;
    return (
      <main>
        <button onClick={() => setHidden(true)}>Clientes</button>
        <Activity mode={hidden ? "hidden" : "visible"}>
          <form>
            <input aria-label="Já salvo" />
          </form>
          <form>
            <input aria-label="Comentário" value={comment} onChange={(event) => setComment(event.target.value)} />
            <TermsChanged dirty={comment !== ""} />
          </form>
        </Activity>
      </main>
    );
  }
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <PersonWatch>
        <TermsWatch>
          <TermsPageNotice />
          {text ? <Text /> : <Page />}
        </TermsWatch>
      </PersonWatch>
    </QueryClientProvider>,
  );
  await (text ? screen.findByLabelText("Já salvo") : screen.findByRole("dialog"));
  return client;
}

const comeBack = () => act(() => void window.dispatchEvent(new Event("focus")));
const typeName = () => userEvent.type(screen.getByLabelText("Nome"), "Bruno Exemplo");
const save = () => userEvent.click(screen.getByRole("button", { name: "Salvar" }));
const pause = () => act(() => new Promise((resolve) => setTimeout(resolve, 200)));

it("with nothing typed, a reading that is refused goes to the new terms and comes back later", async () => {
  const client = await openPage();
  isDue = true;
  await act(() => client.refetchQueries({ queryKey: ["plano"] }));
  await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/novos-termos?voltar=%2Fclientes%3Fpagina%3D2"));
});

it("keeps what was typed when the save is refused, and sends it only at the click after the acceptance", async () => {
  await openPage();
  await typeName();
  isDue = true;
  await save();
  const alert = await screen.findByText("Nada foi salvo.");
  expect(alert.closest("[data-terms-refusal]")).toHaveFocus();
  expect(screen.getAllByRole("link", { name: /Ver e aceitar/ })[0]).toHaveAttribute("target", "_blank");
  await pause();
  expect(screen.getByLabelText("Nome")).toHaveValue("Bruno Exemplo");
  expect(replaceDocument).not.toHaveBeenCalled();

  await save();
  await waitFor(() => expect(screen.getByText("Nada foi salvo.").closest("[data-terms-refusal]")).toHaveFocus());
  await pause();

  screen.getByLabelText("Nome").focus();
  isDue = false;
  comeBack();
  expect(await screen.findByText("Aceite registrado.")).toBeInTheDocument();
  expect(screen.queryByText("Nada foi salvo.")).not.toBeInTheDocument();
  expect(screen.getByLabelText("Nome")).toHaveFocus();
  expect(writes).toEqual([]);

  await save();
  await waitFor(() => expect(writes).toEqual([{ account: "conta-a", body: { version: 7, name: "Bruno Exemplo" } }]));
});

it("with something typed, coming back to the tab only says it, and the page stops reading by itself", async () => {
  const client = await openPage();
  await typeName();
  isDue = true;
  await act(() => client.refetchQueries({ queryKey: ["plano"] }));
  expect(await screen.findByText("Os Termos de uso mudaram.")).toBeInTheDocument();
  expect(screen.queryByText("Nada foi salvo.")).not.toBeInTheDocument();
  expect(screen.getByLabelText("Nome")).toHaveFocus();
  expect(screen.getByLabelText("Nome")).toHaveValue("Bruno Exemplo");
  expect(screen.getByText("Plano de exemplo")).toBeInTheDocument();
  expect(replaceDocument).not.toHaveBeenCalled();

  await pause();
  const before = reads;
  comeBack();
  document.dispatchEvent(new Event("visibilitychange"));
  await pause();
  expect(reads).toBe(before);

  isDue = false;
  comeBack();
  await waitFor(() => expect(screen.queryByText("Os Termos de uso mudaram.")).not.toBeInTheDocument());
  expect(writes).toEqual([]);
});

it("goes to the new terms when what was typed is gone", async () => {
  const client = await openPage();
  await typeName();
  isDue = true;
  await act(() => client.refetchQueries({ queryKey: ["plano"] }));
  await screen.findByText("Os Termos de uso mudaram.");
  await userEvent.clear(screen.getByLabelText("Nome"));
  comeBack();
  await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/novos-termos?voltar=%2Fclientes%3Fpagina%3D2"));
});

it("stops the page as always when the account changed before the click", async () => {
  await openPage();
  await typeName();
  isDue = true;
  await save();
  await screen.findByText("Nada foi salvo.");
  await pause();
  isDue = false;
  const other = { id: "conta-b", name: "Conta B" };
  current = { ...account, workspace: { ...workspace, id: other.id }, workspaces: [...account.workspaces, other] };
  await save();
  expect(await screen.findByText(/A conta ativa mudou em outra aba/)).toBeInTheDocument();
  expect(writes).toEqual([]);
});

const waiting = "Os Termos de uso mudaram. Aceite a versão nova para continuar.";
const pageNotice = () => screen.queryByText((_, node) => node?.tagName === "P" && node.textContent === waiting);

it("says it on top of a page that stays because of a field already saved", async () => {
  await openPage(true);
  await userEvent.type(screen.getByLabelText("Já salvo"), "Corretora Exemplo");
  isDue = true;
  comeBack();
  await waitFor(() => expect(pageNotice()).toBeInTheDocument());
  expect(screen.getByRole("link", { name: /Ver e aceitar/ })).toHaveAttribute("target", "_blank");
  expect(replaceDocument).not.toHaveBeenCalled();
  isDue = false;
  comeBack();
  await waitFor(() => expect(pageNotice()).not.toBeInTheDocument());
});

it("says it on top only when the form that says it is in a page that got hidden", async () => {
  await openPage(true);
  await userEvent.type(screen.getByLabelText("Comentário"), "Visita marcada");
  isDue = true;
  comeBack();
  expect(await screen.findByText(/para salvar\.$/)).toBeInTheDocument();
  expect(pageNotice()).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Clientes" }));
  await waitFor(() => expect(pageNotice()).toBeInTheDocument());
  expect(screen.getByLabelText("Comentário")).toHaveValue("Visita marcada");
  expect(replaceDocument).not.toHaveBeenCalled();
});

it("says nothing on Segurança, which still saves", async () => {
  window.history.replaceState(null, "", "/configuracoes/seguranca");
  await openPage(true);
  await userEvent.type(screen.getByLabelText("Comentário"), "texto");
  isDue = true;
  comeBack();
  await pause();
  expect(screen.queryByText("Os Termos de uso mudaram.")).not.toBeInTheDocument();
  expect(replaceDocument).not.toHaveBeenCalled();
});
