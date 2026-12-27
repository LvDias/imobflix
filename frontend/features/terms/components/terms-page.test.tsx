import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { legalVersions } from "@/lib/legal";
import { currentUserKey, replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { TermsPage } from "./terms-page";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const outdated = { version: "1.1", effective_on: "2027-01-15", outdated: true };
const label = "Li e aceito os Termos de uso e a Política de privacidade.";
const refuse = (status: number, message: string) =>
  HttpResponse.json({ error: { code: "refused", message, field: null } }, { status });

let me: Record<string, unknown>;
let accepted: string[];
let sent: unknown[];
let respond: () => Response;

beforeEach(() => {
  vi.mocked(replaceDocument).mockReset();
  window.history.replaceState(null, "", "/novos-termos?voltar=%2Fclientes%3Fpagina%3D2");
  legalVersions.splice(
    0,
    Infinity,
    { number: "1.1", effectiveOn: "2027-01-15", changes: ["Mudança mais nova"] },
    { number: "1.0", effectiveOn: "2026-12-30", changes: ["Mudança do meio"] },
    { number: "0.1", effectiveOn: "2026-12-21", changes: [] },
  );
  me = { pending_terms: outdated };
  accepted = ["0.1"];
  sent = [];
  respond = () => HttpResponse.json({ data: { version: "1.1", accepted_at: "2027-01-15T12:00:00Z" } });
  server.use(
    http.get("*/api/me", () => HttpResponse.json({ data: { id: "ana", name: "Ana Exemplo", workspace: null, ...me } })),
    http.get("*/api/me/terms-acceptances", () =>
      HttpResponse.json({
        data: accepted.map((version) => ({ version, accepted_at: "2026-12-21T12:00:00Z" })),
        meta: { page: 1, per_page: 1, total: accepted.length },
      }),
    ),
    http.post("*/api/me/terms-acceptances", async ({ request }) => {
      sent.push(await request.json());
      return respond();
    }),
  );
});

function open() {
  const client = createQueryClient();
  client.setDefaultOptions({ queries: { retry: false } });
  render(
    <QueryClientProvider client={client}>
      <TermsPage />
    </QueryClientProvider>,
  );
  return client;
}
const box = () => screen.findByRole("checkbox", { name: label });
const save = () => userEvent.click(screen.getByRole("button", { name: "Aceitar e continuar" }));

it("accepts the version on the screen and goes back to the page the person wanted", async () => {
  open();
  expect(await box()).not.toBeChecked();
  expect(screen.getByText("Valem desde 15/01/2027. Para continuar usando o Imobflix, leia e aceite.")).toBeVisible();
  expect(screen.queryByRole("link", { name: "Voltar" })).not.toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Abrir Segurança" })).toHaveAttribute("href", "/configuracoes/seguranca");
  await userEvent.click(await box());
  await save();
  await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/clientes?pagina=2", "Aceite registrado."));
  expect(sent).toEqual([{ version: "1.1", accepted: true }]);
});

it("says what refusing does, tells only an owner that the others go on and how to close the account, and shows the way to the conversations", async () => {
  me = { pending_terms: { ...outdated, owns_an_account: true } };
  const client = createQueryClient();
  const { unmount } = render(
    <QueryClientProvider client={client}>
      <TermsPage
        conversations={<button type="button">Suas conversas</button>}
        leaving={<button type="button">Ver a saída</button>}
      />
    </QueryClientProvider>,
  );
  await box();
  expect(screen.getByText(/^Suas contas ficam fechadas para você\. Não aceitar não apaga nada\. Quem participa das suas contas continua usando\.$/)).toBeVisible();
  expect(screen.getByText("Em Segurança, você cuida do seu acesso e baixa os seus dados.")).toBeVisible();
  expect(screen.getByText(/^Quer excluir a conta\? Fale com o/)).toBeVisible();
  expect(screen.getByRole("button", { name: "Suas conversas" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Ver a saída" })).toBeVisible();
  unmount();
  me = { pending_terms: { ...outdated, owns_an_account: false } };
  open();
  await box();
  expect(screen.getByText("Suas contas ficam fechadas para você. Não aceitar não apaga nada.")).toBeVisible();
  expect(screen.queryByText(/Quem participa das suas contas|excluir a conta/)).not.toBeInTheDocument();
});

it("sends nothing while the box is not ticked", async () => {
  open();
  await box();
  await save();
  expect(screen.getByText("Para continuar, aceite os termos.")).toBeVisible();
  expect(await box()).toHaveFocus();
  expect(sent).toEqual([]);
});

it("shows what changed in every version since the last one accepted, newest first", async () => {
  open();
  await box();
  expect(screen.getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent)).toEqual([
    "Versão 1.1, de 15/01/2027",
    "Versão 1.0, de 30/12/2026",
  ]);
  // The texts it asks to accept, also before the day: /termos still shows the ones in force.
  expect(screen.getByRole("link", { name: /^Ler os Termos de uso/ })).toHaveAttribute("href", "/termos/1.1");
  expect(screen.getByRole("link", { name: /^Ler a Política de privacidade/ })).toHaveAttribute("href", "/privacidade/1.1");
});

it("leaves out the versions already accepted", async () => {
  accepted = ["1.0"];
  open();
  await box();
  expect(screen.getByText("Mudança mais nova")).toBeVisible();
  expect(screen.queryByText("Mudança do meio")).not.toBeInTheDocument();
});

it("before the date, offers the way back and no way out of the account", async () => {
  me = { pending_terms: { ...outdated, outdated: false } };
  open();
  await box();
  expect(screen.getByText("Valem a partir de 15/01/2027.")).toBeVisible();
  expect(screen.getByRole("link", { name: "Voltar" })).toHaveAttribute("href", "/clientes?pagina=2");
  expect(screen.queryByRole("heading", { name: "Se você não quiser aceitar" })).not.toBeInTheDocument();
});

it("unticks the box when a newer version comes while accepting, and asks to read again", async () => {
  legalVersions.unshift({ number: "1.2", effectiveOn: "2027-02-01", changes: ["Mudança que acabou de chegar"] });
  open();
  await userEvent.click(await box());
  respond = () => {
    me = { pending_terms: { ...outdated, version: "1.2" } };
    return refuse(409, "Esta não é a última versão.");
  };
  await save();
  expect(await screen.findByRole("alert")).toHaveTextContent("Os textos mudaram de novo. Leia antes de aceitar.");
  expect(await box()).not.toBeChecked();
  expect(await box()).toHaveFocus();
  expect(screen.getByText("Mudança que acabou de chegar")).toBeVisible();
  expect(replaceDocument).not.toHaveBeenCalled();
  respond = () => HttpResponse.json({ data: {} });
  await userEvent.click(await box());
  await save();
  await waitFor(() => expect(sent.at(-1)).toEqual({ version: "1.2", accepted: true }));
});

it("never offers to accept a version whose text this page does not have", async () => {
  me = { pending_terms: { ...outdated, version: "2.0" } };
  open();
  const failure = await screen.findByRole("alert");
  expect(failure).toHaveTextContent("Não foi possível carregar os textos.");
  expect(within(failure).getByRole("button", { name: "Tentar novamente" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Sair" })).toBeVisible();
  expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
});

it("keeps the acceptance on the screen when it fails, and sends nothing later", async () => {
  respond = () => new HttpResponse(null, { status: 500 });
  open();
  await userEvent.click(await box());
  await save();
  expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar se o aceite foi registrado.");
  expect(await box()).toBeChecked();
  expect(sent).toHaveLength(1);
});

it("only tells about a version that asks for nothing", async () => {
  me = { terms_notice: { version: "1.1", effective_on: "2027-01-15" } };
  open();
  expect(await screen.findByText("Mudança mais nova")).toBeVisible();
  expect(screen.getByText("Valem desde 15/01/2027.")).toBeVisible();
  expect(screen.queryByText("Mudança do meio")).not.toBeInTheDocument();
  expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
});

it("leaves when there is nothing new, also when another tab accepted", async () => {
  const client = open();
  await box();
  me = {};
  await client.refetchQueries({ queryKey: currentUserKey });
  await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/clientes?pagina=2"));
});
