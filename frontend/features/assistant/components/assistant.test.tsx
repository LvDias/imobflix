import { onlineManager, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AppShell } from "@/components/shared/app-shell";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import { server } from "@/test/server";
import type { Assistant } from "../api/use-assistant";
import { AssistantEntry, AssistantProvider, AssistantSettingsRow } from "./assistant-entry";
import { AssistantPage } from "./assistant-page";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));
vi.mock("next/navigation", () => ({
  usePathname: () => "/",
  notFound: () => {
    throw new Error("NOT_FOUND");
  },
}));

const off: Assistant = {
  status: "off",
  text_version: 1,
  accepted: false,
  can_manage: true,
  has_conversations: false,
  enabled_at: null,
  enabled_by_name: null,
  personal_books: null,
  used_percent: null,
};
const accounts = [{ id: "conta", name: "Conta Exemplo", kind: "individual", role: "owner" }];
let workspaces: typeof accounts;
let assistant: Assistant | null;
let asked: number;
let sent: unknown[];
const fail = (status: number) => HttpResponse.json({ error: { code: "conflict", message: "Erro" } }, { status });
const answer = () => {
  asked += 1;
  return assistant ? HttpResponse.json({ data: assistant }) : fail(404);
};

beforeEach(() => {
  workspaces = accounts;
  assistant = off;
  asked = 0;
  sent = [];
  server.use(
    http.get("*/api/me", () =>
      HttpResponse.json({
        data: {
          id: "ana",
          name: "Ana Exemplo",
          email: "ana@exemplo.com",
          phone: "+5511912345678",
          agency_creation_enabled: false,
          workspaces,
          workspace: { id: "conta", role: "owner", permissions: [] },
        },
      }),
    ),
    http.get("*/api/assistant", answer),
    http.put("*/api/assistant", async ({ request }) => {
      const body = (await request.json()) as { enabled: boolean };
      sent.push(body);
      assistant = { ...off, status: body.enabled ? "on" : "off" };
      return answer();
    }),
    http.post("*/api/assistant/acceptances", async ({ request }) => {
      sent.push(await request.json());
      assistant = assistant && { ...assistant, accepted: true };
      return new HttpResponse(null, { status: 204 });
    }),
  );
});
afterEach(() => {
  toast.dismiss();
  onlineManager.setOnline(true);
  vi.restoreAllMocks();
});

const show = (page: React.ReactNode) =>
  render(
    <QueryClientProvider client={createQueryClient()}>
      {page}
      <Toaster />
    </QueryClientProvider>,
  );
const showShell = (page?: React.ReactNode) =>
  show(
    <AssistantProvider>
      <AppShell
        help={{
          sidebar: <AssistantEntry place="sidebar" />,
          bar: <AssistantEntry place="bar" />,
          more: <AssistantEntry place="more" />,
        }}
      >
        {page}
        <ul>
          <AssistantSettingsRow />
        </ul>
      </AppShell>
    </AssistantProvider>,
  );
const lose = () => {
  onlineManager.setOnline(false);
  server.use(
    http.put("*/api/assistant", () => HttpResponse.error(), { once: true }),
    http.post("*/api/assistant/acceptances", () => HttpResponse.error(), { once: true }),
  );
};
const comeBack = async () => {
  const before = asked;
  onlineManager.setOnline(true);
  await waitFor(() => expect(asked).toBeGreaterThan(before));
};
const button = (name: string) => screen.findByRole("button", { name });
const name = /^Ajuda com IA/;

describe("the entry", () => {
  it.each<[string, Assistant | null]>([
    ["the server has no chat for the account", null],
    ["it is off, for who does not manage it", { ...off, can_manage: false }],
    ["a new text waits for the owner", { ...off, status: "new_text", can_manage: false }],
  ])("is nowhere when %s", async (_name, given) => {
    assistant = given;
    showShell();
    await waitFor(() => expect(asked).toBe(1));
    await screen.findAllByText("Conta Exemplo");
    await userEvent.click(await button("Mais"));
    await screen.findByRole("dialog", { name: "Mais opções" });
    expect(screen.queryByText(name)).not.toBeInTheDocument();
    expect(asked).toBe(1);
  });

  it("takes the owner to the page while it is off", async () => {
    showShell();
    const links = await screen.findAllByRole("link", { name });
    // Sidebar, top bar and the row of Configurações.
    expect(links.map((link) => link.getAttribute("href"))).toEqual(Array(3).fill("/configuracoes/ajuda-com-ia"));
    expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
  });

  it.each([
    [true, "Ligue ou desligue."],
    [false, "Veja o que é enviado e o que fica guardado."],
  ])("says in Configurações what the person can do there, with can_manage %s", async (can_manage, text) => {
    assistant = { ...off, status: "on", can_manage };
    showShell();
    expect((await screen.findByText(text)).closest("a")).toHaveAttribute("href", "/configuracoes/ajuda-com-ia");
  });

  it("shows the notice of each person once, and gives the focus back", async () => {
    assistant = { ...off, status: "on", can_manage: false };
    showShell();
    const [entry] = await screen.findAllByRole("button", { name });
    await userEvent.click(entry);
    expect(await screen.findByRole("heading", { name: "Antes de começar" })).toHaveFocus();
    await userEvent.click(await button("Agora não"));
    await waitFor(() => expect(entry).toHaveFocus());
    expect(sent).toEqual([]);

    await userEvent.click(entry);
    await userEvent.click(await button("Continuar"));
    expect(await screen.findByText("Como posso ajudar?")).toBeInTheDocument();
    expect(sent).toEqual([{ text_version: 1 }]);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(entry).toHaveFocus());
    await userEvent.click(entry);
    expect(await screen.findByText("Como posso ajudar?")).toBeInTheDocument();
    expect(screen.queryByText("Antes de começar")).not.toBeInTheDocument();
  });

  it("opens from Mais and gives the focus to the button of the top bar", async () => {
    assistant = { ...off, status: "on" };
    showShell();
    const [, bar] = await screen.findAllByRole("button", { name });
    await userEvent.click(await button("Mais"));
    const more = await screen.findByRole("dialog", { name: "Mais opções" });
    await userEvent.click(within(more).getByRole("button", { name }));
    const heading = await screen.findByRole("heading", { name: "Antes de começar" });
    await waitFor(() => expect(more).not.toBeInTheDocument());
    expect(heading).toHaveFocus();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(bar).toHaveFocus());
  });

  it("asks to reload when the text changed before the answer", async () => {
    assistant = { ...off, status: "on" };
    server.use(
      http.post("*/api/assistant/acceptances", () => {
        assistant = { ...off, status: "on", text_version: 2 };
        return fail(409);
      }),
    );
    showShell();
    await userEvent.click((await screen.findAllByRole("button", { name }))[0]);
    await userEvent.click(await button("Continuar"));
    expect(await button("Recarregar")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Continuar" })).not.toBeInTheDocument();
  });

  it("keeps the notice when the answer was not saved", async () => {
    assistant = { ...off, status: "on" };
    server.use(http.post("*/api/assistant/acceptances", () => fail(500)));
    showShell();
    await userEvent.click((await screen.findAllByRole("button", { name }))[0]);
    await userEvent.click(await button("Continuar"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se o aceite foi registrado.");
    expect(await button("Continuar")).toBeInTheDocument();
  });

  it.each<[string, boolean, Partial<Assistant>]>([
    ["A Ajuda com IA está desligada nesta conta.", false, {}],
    ["A Ajuda com IA está parada até o titular aceitar o texto novo.", false, { status: "new_text" }],
    ["A Ajuda com IA está parada até você aceitar o texto novo.", true, { status: "new_text" }],
  ])("says why the notice left, and puts the focus back: %s", async (text, can_manage, stopped) => {
    assistant = { ...off, status: "on", can_manage };
    server.use(
      http.post("*/api/assistant/acceptances", () => {
        assistant = { ...off, can_manage, ...stopped };
        return fail(409);
      }),
    );
    showShell(<h1 tabIndex={-1}>Início</h1>);
    await userEvent.click((await screen.findAllByRole("button", { name }))[0]);
    await userEvent.click(await button("Continuar"));
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    if (!can_manage) await waitFor(() => expect(screen.getByRole("heading", { name: "Início" })).toHaveFocus());
    else await waitFor(() => expect(document.body).not.toHaveFocus());
  });

  it("sends no acceptance later, when the connection comes back after the person gave up", async () => {
    assistant = { ...off, status: "on" };
    showShell();
    await userEvent.click((await screen.findAllByRole("button", { name }))[0]);
    lose();
    await userEvent.click(await button("Continuar"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se o aceite foi registrado.");
    await userEvent.click(await button("Agora não"));
    await comeBack();
    expect(sent).toEqual([]);
  });
});

describe("the page", () => {
  const box = () => screen.findByRole("checkbox", { name: "Li e aceito, em nome da conta Conta Exemplo." });

  it.each<[string, Assistant | null]>([
    ["without a chat", null],
    ["off, for who does not manage it", { ...off, can_manage: false }],
  ])("does not exist %s", async (_name, given) => {
    assistant = given;
    vi.spyOn(console, "error").mockImplementation(() => {});
    const ignore = (event: ErrorEvent) => event.preventDefault();
    window.addEventListener("error", ignore);
    const seen: unknown[] = [];
    const { Component } = await import("react");
    class Boundary extends Component<{ children: React.ReactNode }> {
      state = { failed: false };
      static getDerivedStateFromError() {
        return { failed: true };
      }
      componentDidCatch(error: Error) {
        seen.push(error.message);
      }
      render() {
        return this.state.failed ? null : this.props.children;
      }
    }
    show(
      <Boundary>
        <AssistantPage />
      </Boundary>,
    );
    await waitFor(() => expect(seen).toEqual(["NOT_FOUND"]));
    expect(screen.queryByText(name)).not.toBeInTheDocument();
    window.removeEventListener("error", ignore);
  });

  it("is turned on only with the box, and then off", async () => {
    show(<AssistantPage />);
    await userEvent.click(await button("Ligar para a conta"));
    expect(await box()).toHaveFocus();
    expect(await box()).toHaveAccessibleDescription("Marque para ligar a Ajuda com IA.");
    expect(sent).toEqual([]);

    await userEvent.click(await box());
    await userEvent.click(await button("Ligar para a conta"));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Situação" })).toHaveFocus());
    expect(await screen.findByText("Ajuda com IA ligada.")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();

    await userEvent.click(await button("Desligar"));
    const dialog = await screen.findByRole("alertdialog", { name: "Desligar a Ajuda com IA?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Desligar" }));
    expect(await screen.findByText("Ajuda com IA desligada.")).toBeInTheDocument();
    expect(await box()).not.toBeChecked();
    await waitFor(() => expect(screen.getByRole("heading", { name: "O que você precisa saber" })).toHaveFocus());
    expect(sent).toEqual([
      { enabled: true, text_version: 1 },
      { enabled: false, text_version: 1 },
    ]);
  });

  it("does not ask for an acceptance without the name of the account", async () => {
    workspaces = [];
    show(<AssistantPage />);
    expect(await screen.findByText("Versão 1")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it.each([
    ["Bia Exemplo", "Ligada em 23/12/2026 14:05 por Bia Exemplo."],
    [null, "Ligada em 23/12/2026 14:05."],
  ])("says since when, also when who turned it on left: %s", async (enabled_by_name, text) => {
    assistant = { ...off, status: "on", enabled_at: "2026-12-23T17:05:00Z", enabled_by_name };
    show(<AssistantPage />);
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("saves the personal book at once, and puts it back when it fails", async () => {
    assistant = { ...off, status: "on", personal_books: { exists: true, enabled: false } };
    let works = true;
    server.use(
      http.put("*/api/assistant/personal-books", async ({ request }) => {
        const body = (await request.json()) as { enabled: boolean };
        sent.push(body);
        if (!works) return fail(500);
        assistant = { ...off, status: "on", personal_books: { exists: true, ...body } };
        return answer();
      }),
    );
    show(<AssistantPage />);
    const book = await screen.findByRole("checkbox", { name: "Deixar a Ajuda com IA ler o meu financeiro pessoal" });
    expect(book).not.toBeChecked();
    await userEvent.click(book);
    await waitFor(() => expect(book).toHaveAttribute("aria-disabled", "false"));
    expect(book).toBeChecked();
    works = false;
    await userEvent.click(book);
    const doubt =
      "Não deu para confirmar se a Ajuda com IA deixou de ler o seu financeiro pessoal. Confira em Ajuda com IA antes de repetir.";
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    expect(book).toBeChecked();
    expect(sent).toEqual([{ enabled: true }, { enabled: false }]);
    works = true;
    await userEvent.click(book);
    await waitFor(() => expect(book).not.toBeChecked());
    await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
  });

  it("takes the personal book out when only the answer was lost, without a doubt", async () => {
    assistant = { ...off, status: "on", personal_books: { exists: true, enabled: true } };
    server.use(
      http.put("*/api/assistant/personal-books", () => {
        assistant = { ...off, status: "on", personal_books: { exists: true, enabled: false } };
        return HttpResponse.error();
      }),
    );
    show(<AssistantPage />);
    const book = await screen.findByRole("checkbox", { name: "Deixar a Ajuda com IA ler o meu financeiro pessoal" });
    await userEvent.click(book);
    await waitFor(() => expect(book).toHaveAttribute("aria-disabled", "false"));
    expect(book).not.toBeChecked();
    expect(screen.queryByText(/^Não (deu|foi)/)).not.toBeInTheDocument();
  });

  it("is turned off when only the answer was lost", async () => {
    assistant = { ...off, status: "on" };
    server.use(
      http.put("*/api/assistant", () => {
        assistant = { ...off };
        return HttpResponse.error();
      }),
    );
    show(<AssistantPage />);
    await userEvent.click(await button("Desligar"));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desligar" }));
    expect(await screen.findByText("Ajuda com IA desligada.")).toBeInTheDocument();
    expect(await box()).not.toBeChecked();
  });

  it.each<[string, Partial<Assistant>]>([
    ["off", { personal_books: { exists: true, enabled: true } }],
    ["without a personal book", { status: "on", personal_books: { exists: false, enabled: false } }],
    ["for who does not manage it", { status: "on", can_manage: false }],
  ])("does not offer the personal book %s", async (_name, given) => {
    assistant = { ...off, ...given };
    show(<AssistantPage />);
    expect(await screen.findByText("Versão 1")).toBeInTheDocument();
    expect(screen.queryByText("Seu financeiro pessoal")).not.toBeInTheDocument();
  });

  it("only shows the text to who does not manage it", async () => {
    assistant = { ...off, status: "on", can_manage: false };
    show(<AssistantPage />);
    expect(await screen.findByRole("heading", { name: "Situação" })).toBeInTheDocument();
    expect(screen.getByText("Versão 1")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it.each<[string, Partial<Assistant>, string]>([
    ["the owner", { enabled_at: "2026-12-23T17:05:00Z" }, "Aceito para a conta em 23/12/2026 14:05 · Versão 1"],
    ["who does not manage it", { can_manage: false }, "Aceito para a conta pelo titular · Versão 1"],
  ])("folds the text already accepted, by the account and by the person: %s", async (_name, given, summary) => {
    assistant = { ...off, status: "on", accepted: true, ...given };
    show(<AssistantPage />);
    const line = await button(`O que você precisa saber ${summary}`);
    expect(line).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByText(/A Ajuda com IA usa o Claude/)).not.toBeVisible();
    await userEvent.click(line);
    expect(screen.getByText(/A Ajuda com IA usa o Claude/)).toBeVisible();
  });

  it.each<[string, Partial<Assistant>]>([
    ["off", { accepted: true }],
    ["with a new text", { status: "new_text", accepted: false }],
    ["on, for who did not accept it yet", { status: "on", can_manage: false, accepted: false }],
  ])("keeps the whole text on sight while it is %s", async (_name, given) => {
    assistant = { ...off, ...given };
    show(<AssistantPage />);
    expect(await screen.findByText(/A Ajuda com IA usa o Claude/)).toBeVisible();
    expect(screen.getByRole("heading", { name: "O que você precisa saber" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^O que você precisa saber/ })).not.toBeInTheDocument();
  });

  it("asks the owner to accept a new text", async () => {
    assistant = { ...off, status: "new_text" };
    show(<AssistantPage />);
    expect(await screen.findByText("O texto mudou. Leia e aceite para continuar usando.")).toBeInTheDocument();
    expect(await box()).not.toBeChecked();
  });

  it("asks to reload when the version changed, and accepts nothing", async () => {
    server.use(
      http.put("*/api/assistant", async ({ request }) => {
        sent.push(await request.json());
        assistant = { ...off, text_version: 2 };
        return fail(409);
      }),
    );
    show(<AssistantPage />);
    await userEvent.click(await box());
    await userEvent.click(await button("Ligar para a conta"));
    expect(await button("Recarregar")).toBeInTheDocument();
    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("O texto mudou. Leia de novo antes de aceitar.");
    expect(alert.parentElement).toHaveFocus();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(sent).toEqual([{ enabled: true, text_version: 1 }]);
  });

  it("goes to the state also when the click leaves the focus on the page, as in Safari", async () => {
    show(
      <main tabIndex={-1}>
        <AssistantPage />
      </main>,
    );
    await userEvent.click(await box());
    screen.getByRole("main").focus();
    fireEvent.click(await button("Ligar para a conta"));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Situação" })).toHaveFocus());
  });

  it("says that turning on or off failed, and stays as it was", async () => {
    server.use(http.put("*/api/assistant", () => fail(500)));
    const { unmount } = show(<AssistantPage />);
    await userEvent.click(await box());
    await userEvent.click(await button("Ligar para a conta"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se a Ajuda com IA foi ligada.");
    expect(await box()).toBeChecked();
    unmount();

    assistant = { ...off, status: "on" };
    show(<AssistantPage />);
    await userEvent.click(await button("Desligar"));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desligar" }));
    expect(
      await screen.findByText(
        "Não deu para confirmar se a Ajuda com IA foi desligada. Confira em Ajuda com IA antes de repetir.",
      ),
    ).toBeInTheDocument();
    expect(await button("Desligar")).toBeInTheDocument();
  });

  it("does not turn on later, when the connection comes back after the owner gave up", async () => {
    show(<AssistantPage />);
    await userEvent.click(await box());
    lose();
    await userEvent.click(await button("Ligar para a conta"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se a Ajuda com IA foi ligada.");
    await userEvent.click(await box());
    await comeBack();
    expect(sent).toEqual([]);
    expect(await box()).not.toBeChecked();
  });

  it("moves to the new state when the answer was lost but the chat is on", async () => {
    show(<AssistantPage />);
    await userEvent.click(await box());
    server.use(
      http.put("*/api/assistant", () => {
        assistant = { ...off, status: "on" };
        return HttpResponse.error();
      }),
      http.get("*/api/assistant", () => fail(422), { once: true }),
    );
    await userEvent.click(await button("Ligar para a conta"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se a Ajuda com IA foi ligada.");
    onlineManager.setOnline(false);
    onlineManager.setOnline(true);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Situação" })).toHaveFocus());
  });

  it("recovers from a failed read", async () => {
    server.use(http.get("*/api/assistant", () => fail(422), { once: true }));
    show(<AssistantPage />);
    await button("Tentar novamente");
    expect(screen.queryByText(name)).not.toBeInTheDocument();
    await userEvent.click(await button("Tentar novamente"));
    expect(await box()).toBeInTheDocument();
  });
});
