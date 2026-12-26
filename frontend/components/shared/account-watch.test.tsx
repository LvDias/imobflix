import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { useEffect, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { FormSheet, FormSheetFooter } from "./form-sheet";
import { FormSteps, useFormSteps } from "./form-steps";
import { useLateSubmit } from "./late-submit";
import { PasswordField } from "./password-field";

vi.mock("./freeze-page", async (original) => {
  const real = await original<typeof import("./freeze-page")>();
  return { freezePage: vi.fn(real.freezePage) };
});

const accounts = [
  { id: "conta-a", name: "Conta A" },
  { id: "conta-b", name: "Conta B" },
];
const at = (id: string | null, workspaces = accounts, person = "ana") => ({
  id: person,
  name: "Ana Exemplo",
  workspace: id && { id, role: "owner", permissions: [] },
  workspaces,
});
const replaceDocument = vi.fn();
const refuse = (status: number, code: string) =>
  HttpResponse.json({ error: { code, message: "Erro", field: null } }, { status });

let current: ReturnType<typeof at> | null;
let asked: { method: string; path: string; shown: string | null }[];

beforeEach(() => {
  vi.resetModules();
  sessionStorage.clear();
  replaceDocument.mockReset();
  current = at("conta-a");
  asked = [];
  const business = ({ request }: { request: Request }) => {
    const shown = request.headers.get("X-Workspace-Id");
    asked.push({ method: request.method, path: new URL(request.url).pathname, shown });
    if (!current?.workspace) return refuse(403, "workspace_choice_required");
    if (shown !== current.workspace.id) return refuse(409, "workspace_changed");
    return HttpResponse.json({ data: { name: `Dado de ${shown}` } });
  };
  server.use(
    http.get("*/api/me", () => (current ? HttpResponse.json({ data: current }) : new HttpResponse(null, { status: 401 }))),
    http.post("*/api/sessions/refresh", () => new HttpResponse(null, { status: 401 })),
    http.get("*/api/subscription", business),
    http.patch("*/api/contacts/:id", business),
  );
});

async function openPage(sheet?: React.ReactNode, account = "conta-a") {
  vi.doMock("@/lib/session", async (original) => ({
    ...(await original<typeof import("@/lib/session")>()),
    replaceDocument,
  }));
  const { useCurrentUser, takeLostAccount } = await import("@/lib/session");
  const { PersonWatch } = await import("./person-watch");
  const { api } = await import("@/lib/api/client");
  const read = () => api.GET("/api/subscription");
  const write = () =>
    api.PATCH("/api/contacts/{id}", { params: { path: { id: "x" } }, body: { version: 1 } as never });
  function Data() {
    const { data } = useQuery({ queryKey: ["dado"], queryFn: async () => (await read()).data ?? null });
    return <p>{JSON.stringify(data)}</p>;
  }
  function Page() {
    const { data } = useCurrentUser();
    if (!data) return null;
    return (
      <main>
        <form>
          <label>
            Anotação <textarea defaultValue="" />
          </label>
          <label>
            Nome <input defaultValue="Antes" />
          </label>
          <a href="https://exemplo.com">Clientes</a>
          <p data-revealed>529.982.247-25</p>
          <button type="submit">Salvar</button>
          <Data />
        </form>
      </main>
    );
  }
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <PersonWatch>
        <Page />
        {sheet}
      </PersonWatch>
    </QueryClientProvider>,
  );
  await screen.findByText(new RegExp(`Dado de ${account}`));
  await userEvent.type(screen.getByLabelText("Anotação"), "Ligar amanhã");
  return { read, write, client, takeLostAccount };
}

const notice = () => screen.findByRole("alert");
async function expectDropped() {
  await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
  expect(screen.queryByLabelText("Anotação")).not.toBeInTheDocument();
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
}

it.each([true, false])("keeps an open sheet only when something was changed in it: %s", async (dirty) => {
  function EditDeal() {
    const [open, setOpen] = useState(false);
    return (
      <FormSheet trigger={<button>Editar</button>} title="Editar negócio" open={open} onOpenChange={setOpen}>
        <input aria-label="Valor" defaultValue="350.000" />
        <FormSheetFooter dirty={dirty} pending={false} />
      </FormSheet>
    );
  }
  await openPage(<EditDeal />);
  await userEvent.click(screen.getByRole("button", { name: "Editar" }));
  await screen.findByRole("dialog");
  current = at("conta-b");
  announce("account");
  await notice();
  const copy = document.querySelector("[data-account-changed]")!;
  expect(copy.querySelectorAll("[role=dialog]")).toHaveLength(dirty ? 1 : 0);
  expect(copy.querySelectorAll("[data-slot=sheet-overlay]")).toHaveLength(dirty ? 1 : 0);
  expect(screen.getByLabelText("Anotação").closest("[inert]") !== null).toBe(dirty);
});

it("shows every step of a form in the still copy, with what was typed in them", async () => {
  function Register() {
    const [open, setOpen] = useState(false);
    const form = useForm({ defaultValues: { start: "", district: "", rent: "" } });
    const control = useFormSteps(form, [["start"], ["district"], ["rent"]]);
    const field = (name: "start" | "district" | "rent", label: string) => ({
      title: `Etapa de ${label}`,
      content: <input aria-label={label} {...form.register(name)} />,
    });
    return (
      <FormSheet trigger={<button>Registrar</button>} title="Registrar locação" open={open} onOpenChange={setOpen}>
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void control.submit(() => {});
          }}
        >
          <FormSteps
            control={control}
            steps={[field("start", "Início"), field("district", "Bairro"), field("rent", "Aluguel")]}
            dirty={form.formState.isDirty}
            pending={false}
            onSave={() => {}}
          />
        </form>
        <p hidden>Nunca à vista</p>
      </FormSheet>
    );
  }
  await openPage(<Register />);
  await userEvent.click(screen.getByRole("button", { name: "Registrar" }));
  await userEvent.type(await screen.findByLabelText("Início"), "01/02/2027");
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await waitFor(() => expect(screen.getByLabelText("Bairro")).toBeVisible());
  await userEvent.type(screen.getByLabelText("Bairro"), "Setor Inventado");
  await waitFor(() => expect(screen.getByRole("button", { name: "Continuar" })).toBeEnabled());
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await waitFor(() => expect(screen.getByLabelText("Aluguel")).toBeVisible());
  expect(screen.getByLabelText("Início")).not.toBeVisible();
  current = at("conta-b");
  announce("account");
  await notice();
  for (const [label, typed] of [
    ["Início", "01/02/2027"],
    ["Bairro", "Setor Inventado"],
  ]) {
    expect(screen.getByLabelText(label)).toBeVisible();
    expect(screen.getByLabelText(label)).toHaveValue(typed);
  }
  expect(screen.getByText("Nunca à vista")).not.toBeVisible();
});

it("sends the account of the page in reads and writes", async () => {
  const { write } = await openPage();
  await write();
  expect(asked).toEqual([
    { method: "GET", path: "/api/subscription", shown: "conta-a" },
    { method: "PATCH", path: "/api/contacts/x", shown: "conta-a" },
  ]);
});

it("repeats a write after renewing the session with the same account and body", async () => {
  const { write } = await openPage();
  const calls: unknown[] = [];
  server.use(
    http.post("*/api/sessions/refresh", () => {
      calls.push("refresh");
      return new HttpResponse(null, { status: 204 });
    }),
    http.patch("*/api/contacts/:id", async ({ request }) => {
      calls.push([request.headers.get("X-Workspace-Id"), await request.json()]);
      return calls.length === 1 ? new HttpResponse(null, { status: 401 }) : HttpResponse.json({ data: {} });
    }),
  );
  expect((await write()).response.status).toBe(200);
  expect(calls).toEqual([["conta-a", { version: 1 }], "refresh", ["conta-a", { version: 1 }]]);
  expect(replaceDocument).not.toHaveBeenCalled();
});

it("stops the page when the account changed, and keeps the typed text to be copied", async () => {
  const { read, write, client } = await openPage();
  current = at("conta-b");
  await expect(read()).rejects.toThrow();
  expect(await notice()).toHaveTextContent("Esta página é da conta Conta A e não salva mais nada.");

  const note = screen.getByLabelText<HTMLTextAreaElement>("Anotação");
  expect(note).toHaveValue("Ligar amanhã");
  expect(note).toHaveFocus();
  expect(note.readOnly).toBe(true);
  expect(note).toBeEnabled();
  expect(screen.getByLabelText("Nome")).toHaveValue("Antes");
  expect(screen.queryByText("529.982.247-25")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
  expect(screen.queryByRole("link")).not.toBeInTheDocument();
  expect(client.getQueryCache().getAll()).toEqual([]);

  const before = asked.length;
  await expect(read()).rejects.toThrow();
  await expect(write()).rejects.toThrow();
  expect(asked).toHaveLength(before);
  expect(JSON.stringify({ ...localStorage, ...sessionStorage })).not.toContain("Ligar");
  expect(replaceDocument).not.toHaveBeenCalled();

  await userEvent.click(screen.getByRole("button", { name: "Recarregar" }));
  await expectDropped();
  expect(replaceDocument).toHaveBeenCalledWith("/");
});

it("never writes in the account that became active", async () => {
  const { write } = await openPage();
  current = at("conta-b");
  await expect(write()).rejects.toThrow();
  await notice();
  expect(asked.filter(({ method }) => method === "PATCH")).toEqual([]);
});

it("stops a page that finds the change when the person comes back to it", async () => {
  await openPage();
  current = at("conta-b");
  fireEvent.focus(window);
  await notice();
});

const announce = (message: string) => {
  const otherTab = new BroadcastChannel("session");
  otherTab.postMessage(message);
  setTimeout(() => otherTab.close(), 100);
};

it("stops at once when another tab switches", async () => {
  await openPage();
  const before = asked.length;
  current = at("conta-b");
  announce("account");
  await notice();
  expect(screen.getByLabelText("Anotação")).toHaveValue("Ligar amanhã");
  expect(asked).toHaveLength(before);
});

it("does not send, after the page stopped, a save that was waiting for a list", async () => {
  const send = vi.fn();
  let arrive = () => {};
  const list = new Promise<void>((resolve) => {
    arrive = resolve;
  });
  function Waiting() {
    const ref = useRef<HTMLFormElement>(null);
    const [arriving, setArriving] = useState(true);
    const { waiting, wait, giveUpProps } = useLateSubmit(ref, arriving);
    useEffect(() => void list.then(() => setArriving(false)), []);
    return (
      <form
        ref={ref}
        {...giveUpProps}
        onSubmit={(event) => {
          event.preventDefault();
          if (arriving) wait();
          else send();
        }}
      >
        <input aria-label="O que fazer?" defaultValue="Marcar visita" />
        <button type="submit">{waiting ? "Salvando…" : "Criar"}</button>
      </form>
    );
  }
  await openPage(<Waiting />);
  await userEvent.click(screen.getByRole("button", { name: "Criar" }));
  expect(await screen.findByRole("button", { name: "Salvando…" })).toBeEnabled();
  current = at("conta-b");
  fireEvent.focus(window);
  await notice();
  arrive();
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(send).not.toHaveBeenCalled();
  expect(screen.getByLabelText("O que fazer?")).toHaveValue("Marcar visita");
  expect(screen.getByRole("button", { name: "Salvando…" })).toBeDisabled();
});

it.each(["hidden", "shown"])("leaves no typed password in a stopped page, %s or not", async (state) => {
  function Reauthentication() {
    const [open, setOpen] = useState(false);
    const [password, setPassword] = useState("");
    return (
      <FormSheet title="Confirmar" trigger={<button>Abrir</button>} open={open} onOpenChange={setOpen}>
        <label htmlFor="motivo">Motivo</label>
        <textarea id="motivo" />
        <label htmlFor="senha">Senha atual</label>
        <PasswordField id="senha" value={password} onChange={(event) => setPassword(event.target.value)} />
        <FormSheetFooter dirty={password !== ""} pending={false} />
      </FormSheet>
    );
  }
  await openPage(<Reauthentication />);
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  await userEvent.type(screen.getByLabelText("Motivo"), "Pediu por e-mail");
  await userEvent.type(screen.getByLabelText("Senha atual"), "senha inventada");
  if (state === "shown") await userEvent.click(screen.getByRole("button", { name: "Mostrar senha" }));
  current = at("conta-b");
  fireEvent.focus(window);
  await notice();
  expect(screen.getByLabelText("Motivo")).toHaveValue("Pediu por e-mail");
  expect(screen.getByLabelText("Senha atual")).toHaveValue("");
  expect(document.documentElement.outerHTML).not.toContain("senha inventada");
});

it("drops a stopped page when a customer is erased in another tab", async () => {
  await openPage();
  current = at("conta-b");
  fireEvent.focus(window);
  await notice();
  const tab = new BroadcastChannel("customer-erasure");
  tab.postMessage({ id: "cliente", reason: "anonymized" });
  await expectDropped();
  tab.close();
});

// Runs in the same task that puts the still copy on the screen, before any effect of it.
function whenFrozen(act: () => void) {
  const observer = new MutationObserver(() => {
    if (!document.querySelector("[data-account-changed]")) return;
    observer.disconnect();
    act();
  });
  observer.observe(document.body, { childList: true, subtree: true });
}

it.each([
  ["a customer is erased", "customer-erasure", { id: "cliente", reason: "anonymized" }],
  ["another person signs in", "session", "person"],
])("drops the page when %s in the instant its copy appears", async (_, name, message) => {
  await openPage();
  const tab = new BroadcastChannel(name);
  whenFrozen(() => tab.postMessage(message));
  current = at("conta-b");
  fireEvent.focus(window);
  await expectDropped();
  tab.close();
});

it.each(["after", "before"])("drops the page when a customer is erased right %s it is told to stop", async (when) => {
  await openPage();
  const { checkPage } = await import("@/lib/api/send");
  const { freezePage } = await import("./freeze-page");
  const tab = new BroadcastChannel("customer-erasure");
  const heard = new BroadcastChannel("customer-erasure");
  const erase = () =>
    new Promise((resolve) => {
      heard.onmessage = resolve;
      tab.postMessage({ id: "cliente", reason: "anonymized" });
    });
  current = at("conta-b");
  if (when === "before") {
    await erase();
    await checkPage();
  } else {
    // Told to stop, with the copy taken but not on the screen yet.
    vi.mocked(freezePage).mockImplementationOnce(() => {
      tab.postMessage({ id: "cliente", reason: "anonymized" });
      return { copies: [document.createElement("p")], restore: () => {} };
    });
    await checkPage();
  }
  await expectDropped();
  tab.close();
  heard.close();
});

it("drops the page when another tab switches to an account of who left this one", async () => {
  await openPage();
  current = at("conta-b", [accounts[1]]);
  announce("account");
  await expectDropped();
});

describe("the account of the page was suspended, and another tab opened a second one", () => {
  const suspended = () => at("conta-b", accounts.map((own) => ({ ...own, is_suspended: own.id === "conta-a" })));
  const cases = [
    ["with nothing typed", false, "A conta Conta A está suspensa."],
    ["with typed text", true, "A conta Conta A está suspensa. O que você digitou não foi salvo."],
  ] as const;

  it.each(cases)("drops the page instead of keeping a still copy, %s", async (_, typed, warning) => {
    await openPage();
    if (!typed) await userEvent.clear(screen.getByLabelText("Anotação"));
    current = suspended();
    announce("account");
    await expectDropped();
    expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", { warning });
    expect(document.querySelector("[data-account-changed]")).not.toBeInTheDocument();
  });

  it.each(cases)("drops a copy that was still already when the person comes back to it, %s", async (_, typed, warning) => {
    await openPage();
    if (!typed) await userEvent.clear(screen.getByLabelText("Anotação"));
    current = at("conta-b");
    announce("account");
    await notice();
    current = suspended();
    fireEvent.focus(window);
    await expectDropped();
    expect(replaceDocument).toHaveBeenCalledExactlyOnceWith("/", { warning });
  });

  it("sends nothing to any account when a save finds it", async () => {
    const { write } = await openPage();
    current = suspended();
    await expect(write()).rejects.toThrow();
    await expectDropped();
    expect(asked.filter(({ method }) => method === "PATCH")).toEqual([]);
  });
});

it.each(["read", "write"] as const)("a %s repeated after a 401 keeps the account it was created with", async (kind) => {
  const page = await openPage();
  asked = [];
  let expired = true;
  server.use(
    http.get("*/api/me", () => (expired ? new HttpResponse(null, { status: 401 }) : HttpResponse.json({ data: current }))),
    http.get("*/api/subscription", ({ request }) => {
      asked.push({ method: "GET", path: "", shown: request.headers.get("X-Workspace-Id") });
      return expired ? new HttpResponse(null, { status: 401 }) : refuse(409, "workspace_changed");
    }),
    http.post("*/api/sessions/refresh", () => {
      expired = false;
      current = at("conta-b");
      return new HttpResponse(null, { status: 204 });
    }),
  );
  await expect(page[kind]()).rejects.toThrow();
  await notice();
  expect(asked.map(({ shown }) => shown)).toEqual(kind === "read" ? ["conta-a", "conta-a"] : []);
});

it("drops the page when the session cannot be renewed", async () => {
  const { read } = await openPage();
  current = null;
  server.use(http.get("*/api/subscription", () => new HttpResponse(null, { status: 401 })));
  await read();
  await expectDropped();
  expect(replaceDocument).toHaveBeenCalledWith("/entrar?aviso=sessao-encerrada", {
    warning: "O que você digitou não foi salvo.",
  });
});

it("drops the page when the person also left the old account", async () => {
  const { read } = await openPage();
  current = at("conta-b", [accounts[1]]);
  await expect(read()).rejects.toThrow();
  await expectDropped();
  expect(replaceDocument).toHaveBeenCalledWith("/", { warning: "Você não tem mais acesso à conta Conta A." });
});

it("drops the page when it cannot know whether the person still belongs to the account", async () => {
  const { read } = await openPage();
  current = at("conta-b");
  server.use(http.get("*/api/me", () => new HttpResponse(null, { status: 500 })));
  await expect(read()).rejects.toThrow();
  await expectDropped();
});

it("drops the page and remembers the name when no account is active any more", async () => {
  const { read, takeLostAccount } = await openPage();
  current = at(null, [accounts[1]]);
  await expect(read()).rejects.toThrow();
  await expectDropped();
  expect(replaceDocument).toHaveBeenCalledWith("/");
  expect(takeLostAccount("ana")).toBe("Conta A");
  expect(takeLostAccount("ana")).toBeNull();
});

it.each([
  ["the person left the old account", () => at("conta-b", [accounts[1]])],
  ["another person signed in", () => at("conta-b", accounts, "bia")],
  ["the session ended", () => null],
])("drops a stopped page on focus when %s", async (_, next) => {
  const { read } = await openPage();
  current = at("conta-b");
  await expect(read()).rejects.toThrow();
  await notice();
  current = next();
  fireEvent.focus(window);
  await expectDropped();
});

it("does not tell another person which account was lost", async () => {
  const { read, takeLostAccount } = await openPage();
  current = at(null, [accounts[1]]);
  await expect(read()).rejects.toThrow();
  await expectDropped();
  expect(takeLostAccount("bia")).toBeNull();
  expect(sessionStorage).toHaveLength(0);
});

it("switches after renewing an expired session, warns the other tabs and drops the page", async () => {
  await openPage();
  const heard = vi.fn();
  const otherTab = new BroadcastChannel("session");
  otherTab.onmessage = heard;
  const bodies: unknown[] = [];
  server.use(
    http.post("*/api/sessions/refresh", () => new HttpResponse(null, { status: 204 })),
    http.put("*/api/active-workspace", async ({ request }) => {
      bodies.push(await request.json());
      return bodies.length === 1
        ? new HttpResponse(null, { status: 401 })
        : HttpResponse.json({ data: { id: "conta-b", role: "owner", permissions: [] } });
    }),
  );
  const { switchAccount } = await import("@/lib/session");
  await switchAccount("conta-b", "/financeiro/avisos");
  await expectDropped();
  expect(replaceDocument).toHaveBeenCalledWith("/financeiro/avisos");
  expect(bodies).toEqual([{ workspace_id: "conta-b" }, { workspace_id: "conta-b" }]);
  await waitFor(() => expect(heard).toHaveBeenCalledOnce());
  expect(heard.mock.calls[0][0].data).toBe("account");
  otherTab.close();
});

// Answers each read with what was true when it started; the first one waits to be released.
function holdFirstRead() {
  const held = { reads: 0, release: () => {} };
  server.use(
    http.get("*/api/me", async () => {
      held.reads += 1;
      const data = current;
      if (held.reads === 1) await new Promise<void>((resolve) => (held.release = resolve));
      return HttpResponse.json({ data });
    }),
  );
  return held;
}
const settle = () => new Promise((resolve) => setTimeout(resolve, 150));

it("decides with a read that starts after the person came back, not with one already on its way", async () => {
  const { client } = await openPage();
  const held = holdFirstRead();
  void client.refetchQueries({ queryKey: ["current-user"] });
  await waitFor(() => expect(held.reads).toBe(1));
  current = at("conta-b");
  fireEvent.focus(window);
  await settle();
  held.release();
  expect(await notice()).toHaveTextContent("Esta página é da conta Conta A");
  expect(screen.getByLabelText("Anotação")).toHaveValue("Ligar amanhã");
});

it("opens in the new account when it changed before the first answer", async () => {
  const held = holdFirstRead();
  const opened = openPage(undefined, "conta-b");
  await waitFor(() => expect(held.reads).toBe(1));
  current = at("conta-b");
  fireEvent.focus(window);
  await settle();
  held.release();
  await opened;
  await settle();
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  expect(asked.every(({ shown }) => shown === "conta-b")).toBe(true);
});

it.each([false, true])("reads once for the events of one return, stopped or not: %s", async (stopFirst) => {
  await openPage();
  if (stopFirst) {
    current = at("conta-b");
    fireEvent.focus(window);
    await notice();
  }
  let reads = 0;
  server.use(
    http.get("*/api/me", () => {
      reads += 1;
      return HttpResponse.json({ data: current });
    }),
  );
  fireEvent(document, new Event("visibilitychange", { bubbles: true }));
  fireEvent.focus(window);
  fireEvent(window, new Event("pageshow"));
  await settle();
  expect(reads).toBe(1);
});
