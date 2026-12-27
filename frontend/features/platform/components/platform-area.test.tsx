import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { delay, http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { closed, enter, entered, fail, inHours, notOfTheTeam, press, readsEntry, renderArea, signedIn } from "./test-support";

vi.mock("next/navigation", () => ({
  useRouter: () => ({ push: vi.fn() }),
  usePathname: () => window.location.pathname,
}));
vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));
vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const page = <h1>Dados de Ana Exemplo</h1>;
const shown = () => screen.queryByRole("heading", { name: "Dados de Ana Exemplo" });
const ok = (data: unknown) => HttpResponse.json({ data });
const enters = (answer: (request: Request) => Response | Promise<Response>) =>
  http.post("*/api/platform/entries", ({ request }) => answer(request));

beforeEach(() => {
  window.history.replaceState(null, "", "/equipe/creci");
  server.use(signedIn(), readsEntry(() => ok(closed)));
});
afterEach(() => {
  vi.useRealTimers();
  vi.mocked(replaceDocument).mockReset();
});

it("asks for the password and the code, and only then draws the page", async () => {
  let sent: unknown;
  let account: string | null = "";
  server.use(
    enters(async (request) => {
      sent = await request.json();
      account = request.headers.get("X-Workspace-Id");
      return ok(entered());
    }),
  );
  renderArea(page);
  expect(await screen.findByText("Confirme que é você. A entrada vale por 4 horas nesta sessão.")).toBeVisible();
  expect(shown()).not.toBeInTheDocument();
  expect(screen.queryByText(/Sua entrada terminou/)).not.toBeInTheDocument();
  await enter();
  await waitFor(() => expect(shown()).toBeVisible());
  expect(sent).toEqual({ password: "senhalonga1!", code: "123456" });
  expect(account).toBeNull();
});

it.each([
  ["password", "Senha", "Senha incorreta."],
  ["code", "Código do aplicativo", "Código incorreto ou já usado. Espere o próximo código do aplicativo."],
])("says a wrong %s on its field", async (field, label, text) => {
  server.use(enters(() => fail(422, "validation_error", field)));
  renderArea(page);
  await enter();
  await waitFor(() => expect(screen.getByLabelText(label)).toHaveAccessibleDescription(text));
  expect(screen.getByLabelText(label)).toHaveFocus();
  expect(shown()).not.toBeInTheDocument();
});

it("says how long to wait after many attempts", async () => {
  server.use(enters(() => fail(429, "rate_limited", null, "Erro", 125)));
  renderArea(page);
  await enter();
  expect(await screen.findByText("Muitas tentativas. Tente de novo em 3 minutos.")).toBeVisible();
});

it("finds the door open when the answer that opened it was lost", async () => {
  let isOpen = false;
  server.use(
    readsEntry(() => ok(isOpen ? entered() : closed)),
    enters(() => {
      isOpen = true;
      return HttpResponse.error();
    }),
  );
  renderArea(page);
  await enter();
  await waitFor(() => expect(shown()).toBeVisible());
});

it("has no form without the two steps, or with another enrolment", async () => {
  server.use(readsEntry(() => ok({ has_two_factor: false, entered_until: null })));
  renderArea(page);
  expect(await screen.findByText("Sua verificação em duas etapas mudou ou está desligada. Fale com quem cuida da equipe.")).toBeVisible();
  expect(screen.queryByLabelText("Senha")).not.toBeInTheDocument();
});

it("goes to the new terms, and back here", async () => {
  server.use(readsEntry(() => fail(403, "terms_outdated")));
  renderArea(page);
  await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/novos-termos?voltar=%2Fequipe%2Fcreci"));
  expect(shown()).not.toBeInTheDocument();
});

it("renews the session on a 404, and asks once more", async () => {
  let reads = 0;
  server.use(readsEntry(() => (++reads === 1 ? notOfTheTeam() : ok(entered()))));
  renderArea(page);
  await waitFor(() => expect(shown()).toBeVisible());
  expect(reads).toBe(2);
});

it("is the page that does not exist for who left the team", async () => {
  document.head.innerHTML = "<title>CRECI · Área da equipe</title>";
  server.use(readsEntry(notOfTheTeam));
  renderArea(page);
  expect(await screen.findByRole("heading", { level: 1, name: "Página não encontrada" })).toBeVisible();
  expect(document.title).toBe("Página não encontrada · Imobflix");
  expect(document.body).not.toHaveTextContent(/equipe/i);
  expect(shown()).not.toBeInTheDocument();
});

it("forgets what was read when the person leaves the team with the area open", async () => {
  let isInTheTeam = true;
  server.use(readsEntry(() => (isInTheTeam ? ok(entered()) : notOfTheTeam())));
  const client = renderArea(page);
  await waitFor(() => expect(shown()).toBeVisible());
  client.setQueryData(["creci-checks", "list"], "Ana Exemplo");
  isInTheTeam = false;
  await act(() => client.refetchQueries({ queryKey: ["platform-entry"] }));
  expect(await screen.findByRole("heading", { level: 1, name: "Página não encontrada" })).toBeVisible();
  await waitFor(() => expect(client.getQueryCache().findAll({ queryKey: ["creci-checks"] })).toEqual([]));
});

it("goes to the sign-in when the session is over, and back here", async () => {
  server.use(readsEntry(notOfTheTeam), http.get("*/api/me", () => fail(401)));
  renderArea(page);
  await waitFor(() =>
    expect(replaceDocument).toHaveBeenCalledWith("/entrar?aviso=sessao-encerrada&voltar=%2Fequipe%2Fcreci"),
  );
});

it("does not take a failure of the system for a stranger", async () => {
  let isDown = true;
  server.use(
    readsEntry(() => (isDown ? notOfTheTeam() : ok(entered()))),
    http.get("*/api/me", () => (isDown ? fail(500) : ok({ id: "bruno", workspace: null }))),
  );
  renderArea(page);
  expect(await screen.findByText("Não foi possível abrir a área da equipe.")).toBeVisible();
  isDown = false;
  await press("Tentar novamente");
  await waitFor(() => expect(shown()).toBeVisible());
});

it.each([
  ["the API says that it is over", () => ok(closed)],
  ["nobody answers", () => fail(500)],
])("takes the page off the screen after 4 hours, by itself, when %s", async (_name, after) => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const until = inHours(4);
  let isOver = false;
  server.use(readsEntry(() => (isOver ? after() : ok({ has_two_factor: true, entered_until: until }))));
  const client = renderArea(page);
  await waitFor(() => expect(shown()).toBeVisible());
  client.setQueryData(["creci-checks", "list"], "Ana Exemplo");
  isOver = true;
  await act(() => vi.advanceTimersByTimeAsync(4 * 3_600_000 + 1_000));
  expect(await screen.findByText("Sua entrada terminou. Confirme que é você para continuar.")).toBeVisible();
  expect(shown()).not.toBeInTheDocument();
  await waitFor(() => expect(client.getQueryCache().findAll({ queryKey: ["creci-checks"] })).toEqual([]));
});

it.each([
  ["the renewal of the session", true],
  ["the second question", false],
])("ends by the clock also when %s never answers", async (_name, isRenewal) => {
  // The clock of AbortSignal.timeout is not the one of the test.
  const start = AbortSignal.timeout.bind(AbortSignal);
  const timeout = vi.spyOn(AbortSignal, "timeout").mockImplementation((limit) => start(limit === 10_000 ? 300 : limit));
  onTestFinished(() => timeout.mockRestore());
  vi.useFakeTimers({ toFake: ["Date"] });
  const until = inHours(4);
  let isOver = false;
  let reads = 0;
  server.use(
    readsEntry(async () => {
      if (!isOver) return ok({ has_two_factor: true, entered_until: until });
      if (!isRenewal && ++reads > 2) await delay("infinite");
      return notOfTheTeam();
    }),
    http.get("*/api/me", async () => {
      if (isRenewal) await delay("infinite");
      return ok({ id: "bruno", workspace: null });
    }),
  );
  renderArea(page);
  await waitFor(() => expect(shown()).toBeVisible());
  isOver = true;
  vi.setSystemTime(Date.now() + 4 * 3_600_000 + 1_000);
  fireEvent(document, new Event("visibilitychange"));
  expect(await screen.findByText("Sua entrada terminou. Confirme que é você para continuar.", {}, { timeout: 3_000 })).toBeVisible();
  expect(shown()).not.toBeInTheDocument();
});

describe.each([
  ["the API says that it is over", () => ok(closed)],
  ["nobody answers", () => fail(500)],
])("after the device slept past the end, when %s", (_name, after) => {
  async function sleep() {
    const until = inHours(4);
    let isOver = false;
    server.use(readsEntry(() => (isOver ? after() : ok({ has_two_factor: true, entered_until: until }))));
    renderArea(page);
    await waitFor(() => expect(shown()).toBeVisible());
    isOver = true;
    // The clock moves, and no timer with it.
    vi.setSystemTime(Date.now() + 4 * 3_600_000 + 1_000);
  }
  const hasEnded = async () => {
    expect(await screen.findByText("Sua entrada terminou. Confirme que é você para continuar.")).toBeVisible();
    expect(shown()).not.toBeInTheDocument();
  };

  it("ends as soon as the person comes back to the tab", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    await sleep();
    fireEvent(document, new Event("visibilitychange"));
    await hasEnded();
  });

  it("ends in 30 seconds with the tab in sight", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await sleep();
    await act(() => vi.advanceTimersByTimeAsync(30_000));
    await hasEnded();
  });
});

it("leaves nothing in the document that the browser may keep to go back to", async () => {
  server.use(readsEntry(() => ok(entered())));
  renderArea(page);
  await waitFor(() => expect(shown()).toBeVisible());
  fireEvent(window, new Event("pagehide"));
  expect(document.body).not.toHaveTextContent("Ana Exemplo");
});

it("is read again when the browser brings back a page that it kept", async () => {
  server.use(readsEntry(() => ok(entered())));
  renderArea(page);
  await waitFor(() => expect(shown()).toBeVisible());
  fireEvent(window, new Event("pagehide"));
  fireEvent(window, Object.assign(new Event("pageshow"), { persisted: true }));
  expect(document.body).not.toHaveTextContent("Ana Exemplo");
  expect(replaceDocument).toHaveBeenCalledWith("/equipe/creci");
});

it("takes everything off the screen when another tab signs out, or signs somebody else in", async () => {
  window.history.replaceState(null, "", "/equipe/creci?lista=buscar");
  server.use(readsEntry(() => ok(entered())));
  renderArea(page);
  await waitFor(() => expect(shown()).toBeVisible());
  const otherTab = new BroadcastChannel("session");
  // Only another account of the same person, which the area does not use. The messages arrive in order.
  otherTab.postMessage("account");
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(shown()).toBeVisible();
  otherTab.postMessage("person");
  await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/equipe/creci?lista=buscar"));
  expect(document.body).not.toHaveTextContent("Ana Exemplo");
  otherTab.close();
});

it("goes to the sign-in, and not back here, when the person signs out in this tab", async () => {
  server.use(
    readsEntry(() => ok(entered())),
    http.post("*/api/sign-out", () => new HttpResponse(null, { status: 204 })),
  );
  renderArea(page);
  await waitFor(() => expect(shown()).toBeVisible());
  await press("Sair");
  await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(vi.mocked(replaceDocument).mock.calls).toEqual([["/entrar"]]);
});
