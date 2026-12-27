import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import type { CreciCase } from "../api/use-checks";
import { CasePage } from "./case-page";
import { ana, closed, enter, entered, entryEnded, fail, notOfTheTeam, press, readsEntry, renderArea, signedIn } from "./test-support";

const router = vi.hoisted(() => ({ push: vi.fn(), replace: vi.fn(), back: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => router, usePathname: () => "/equipe/creci/ana" }));
vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const path = `*/api/platform/creci-checks/${ana.user_id}`;
const webp = () => new HttpResponse(new Uint8Array([1, 2, 3]), { headers: { "Content-Type": "image/webp" } });
const release = vi.fn();
let check: CreciCase;
let isInside: boolean;
let sent: Record<string, unknown>[];
let looks: number;
let photos: number;

// What the API answers to a decision, and what it receives.
const decides = (route: "approval" | "refusal" | "suspension", answer: () => Response) =>
  http.post(`${path}/${route}`, async ({ request }) => {
    sent.push((await request.json()) as Record<string, unknown>);
    return answer();
  });
const saved = () => new HttpResponse(null, { status: 204 });

beforeEach(() => {
  Object.values(router).forEach((move) => move.mockReset());
  release.mockReset();
  check = { ...ana };
  isInside = true;
  sent = [];
  looks = 0;
  photos = 0;
  Object.assign(URL, { createObjectURL: () => `blob:foto-${++photos}`, revokeObjectURL: release });
  server.use(
    signedIn(),
    readsEntry(() => HttpResponse.json({ data: isInside ? entered() : closed })),
    http.post("*/api/platform/entries", () => {
      isInside = true;
      return HttpResponse.json({ data: entered() });
    }),
    http.get(path, () => HttpResponse.json({ data: check })),
    http.post(`${path}/card-views`, () => {
      looks++;
      return isInside ? webp() : entryEnded();
    }),
  );
});

afterEach(() => void vi.useRealTimers());

const open = () => renderArea(<CasePage id={ana.user_id} />);
const card = () => screen.queryByRole("img", { name: "Carteira enviada por Ana Exemplo" });
const sheet = async (name: string) => within(await screen.findByRole("dialog", { name }));

async function openCard() {
  await press("Abrir a foto da carteira");
  await waitFor(() => expect(card()).toBeVisible());
  fireEvent.load(card()!);
}

async function fillApproval() {
  const form = await sheet("Aprovar");
  await userEvent.click(form.getByRole("radio", { name: "Consulta no site do conselho" }));
  for (const box of form.getAllByRole("checkbox")) await userEvent.click(box);
  return form;
}

describe("what is shown", () => {
  it("has the data to compare, the document masked, and the council without the number", async () => {
    open();
    expect(await screen.findByRole("heading", { level: 1, name: "Ana Exemplo" })).toBeVisible();
    expect(screen.getByText("Pediu em 26/12/2026 14:05")).toBeVisible();
    expect(screen.getByText("•••.•••.•••-12")).toBeVisible();
    expect(screen.getByText("Sem foto de perfil")).toBeVisible();
    expect(screen.getAllByRole("heading", { level: 2 }).map((title) => title.textContent)).toEqual([
      "1. Dados do perfil",
      "2. Carteira",
      "3. Conselho",
      "4. Decisão",
      "Histórico",
    ]);
    const council = screen.getByRole("link", { name: "Abrir a consulta do CRECI-GO (abre em nova aba)" });
    expect(council).toHaveAttribute("rel", "noopener noreferrer");
    expect(council.getAttribute("href")).not.toContain(ana.creci_number);
  });

  it("has no address for a council that nobody of ours confirmed", async () => {
    check.creci_state = "AC";
    open();
    expect(await screen.findByText(/Ainda não temos o endereço da consulta do CRECI-AC/)).toBeVisible();
    expect(screen.queryByRole("link", { name: /Abrir a consulta/ })).not.toBeInTheDocument();
  });

  it.each([
    ["was_refused_or_suspended", "Já recusamos ou suspendemos esta pessoa antes. Veja o histórico."],
    ["same_document_refused", "Outro login com este CPF ou CNPJ já foi recusado ou suspenso. Pode ser de outra pessoa."],
  ] as const)("says what %s means, and nothing else", async (sign, text) => {
    check[sign] = true;
    open();
    expect(await screen.findByText(text)).toBeVisible();
    expect(screen.queryAllByText(/^(Já recusamos|Outro login)/)).toHaveLength(1);
  });

  it("says how long to wait after many profile photos", async () => {
    check.has_photo = true;
    server.use(http.get(`${path}/photo`, () => fail(429, "rate_limited", null, "Erro", 600)));
    open();
    expect(await screen.findByText("Muitas fotos abertas em pouco tempo. Tente de novo em 10 minutos.")).toBeVisible();
    server.use(http.get(`${path}/photo`, webp));
    await press("Tentar novamente");
    expect(await screen.findByRole("img", { name: "Foto do perfil de Ana Exemplo" })).toBeVisible();
  });

  it("does not let anybody decide on their own", async () => {
    check.is_own = true;
    open();
    expect(await screen.findByText("É o seu CRECI. Outra pessoa da equipe precisa conferir.")).toBeVisible();
    for (const name of ["Aprovar", "Recusar", "Suspender", "Abrir a foto da carteira"]) {
      expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    }
  });

  it.each([
    ["waiting", false, ["Aprovar", "Recusar"]],
    ["waiting", true, ["Aprovar", "Recusar", "Suspender"]],
    ["request_changed", true, ["Suspender"]],
    ["checked", true, ["Aprovar de novo", "Suspender"]],
    ["data_changed", true, ["Suspender"]],
    ["refused", false, []],
    ["suspended", false, []],
  ])("offers in %s, approved before: %s, only what the API takes", async (state, can_be_suspended, names) => {
    check = { ...check, state, can_be_suspended, decided_at: "2026-12-20T15:00:00Z", check_again_on: "2027-06-18" };
    open();
    const part = (await screen.findByRole("heading", { name: /Decisão$/ })).closest("section")!;
    expect(within(part).queryAllByRole("button").map((button) => button.textContent)).toEqual(names);
    expect(within(part).queryByText("O corretor precisa pedir de novo.") !== null).toBe(names.length === 0);
    expect(screen.queryByRole("heading", { name: /Carteira$/ }) !== null).toBe(state === "waiting");
  });

  it("says that a case is not there, without leaving the area", async () => {
    server.use(http.get(path, notOfTheTeam));
    open();
    expect(await screen.findByText("Este pedido não existe mais.")).toBeVisible();
    expect(screen.getByText(/Área da equipe/)).toBeVisible();
  });

  it("says that too many cases were opened", async () => {
    server.use(http.get(path, () => fail(429, "rate_limited", null, "Erro", 600)));
    open();
    expect(await screen.findByText("Muitos pedidos abertos em pouco tempo. Tente de novo em 10 minutos.")).toBeVisible();
  });
});

describe("the card", () => {
  it("opens only when asked, and is dropped when closed", async () => {
    const client = open();
    await screen.findByRole("heading", { level: 1, name: "Ana Exemplo" });
    expect(looks).toBe(0);
    await openCard();
    expect(looks).toBe(1);
    expect(card()).toHaveFocus();
    const cached = client.getQueryCache().getAll().map(({ state }) => state.data);
    expect(cached.some((data) => data instanceof Blob)).toBe(false);
    expect(JSON.stringify(cached)).not.toContain("blob:");
    expect(client.getMutationCache().getAll()).toEqual([]);
    await press("Fechar a foto");
    expect(card()).not.toBeInTheDocument();
    expect(release).toHaveBeenCalledWith("blob:foto-1");
    await waitFor(() => expect(screen.getByRole("button", { name: "Abrir a foto da carteira" })).toHaveFocus());
    await openCard();
    expect(looks).toBe(2);
  });

  it.each([
    [() => fail(502), "A foto não abriu, e a tentativa ficou registrada. Tente de novo."],
    [() => fail(422, "validation_error", "card"), "Esta foto não abre. Você pode recusar com “Não conseguimos ler a foto da carteira”."],
    [() => fail(429, "rate_limited", null, "Erro", 60), "Muitas fotos abertas em pouco tempo. Tente de novo em 1 minuto."],
    [() => fail(409, "conflict"), "Este pedido mudou enquanto você conferia. Recarregue para ver como está."],
    [
      () => HttpResponse.error(),
      "A foto não abriu, e a tentativa pode ter ficado registrada. Verifique sua conexão e tente de novo.",
    ],
  ])("says what happened when it does not open (%#)", async (answer, text) => {
    server.use(http.post(`${path}/card-views`, answer));
    open();
    await press("Abrir a foto da carteira");
    expect(await screen.findByText(text)).toBeVisible();
    await press("Aprovar");
    expect((await sheet("Aprovar")).getByText("Abra a foto da carteira antes de aprovar.")).toBeVisible();
  });

  it("leaves the screen and the memory when the entry ends", async () => {
    check.has_photo = true;
    server.use(http.get(`${path}/photo`, () => (isInside ? webp() : entryEnded())));
    open();
    const profilePhoto = await screen.findByRole("img", { name: "Foto do perfil de Ana Exemplo" });
    expect(profilePhoto).toBeVisible();
    await openCard();
    for (const photo of [profilePhoto, card()]) expect(photo).toHaveClass("print:hidden");
    isInside = false;
    server.use(decides("refusal", entryEnded));
    await press("Recusar");
    const form = await sheet("Recusar");
    await userEvent.click(form.getByRole("radio", { name: "Outro motivo" }));
    await userEvent.type(form.getByLabelText("Explique para o corretor"), "Falta a frente da carteira.");
    await userEvent.click(form.getByRole("button", { name: "Recusar pedido" }));

    expect(await screen.findByText("Sua entrada terminou. Confirme que é você para continuar.")).toBeVisible();
    expect(screen.queryByRole("img")).not.toBeInTheDocument();
    expect(document.body).not.toHaveTextContent("Ana Exemplo");
    expect(release.mock.calls.flat().sort()).toEqual(["blob:foto-1", "blob:foto-2"]);

    // Once inside again, what was being written is there, and the photo is not.
    await enter();
    const again = await sheet("Recusar");
    expect(again.getByRole("radio", { name: "Outro motivo" })).toBeChecked();
    expect(again.getByLabelText("Explique para o corretor")).toHaveValue("Falta a frente da carteira.");
    expect(card()).not.toBeInTheDocument();
    server.use(decides("refusal", saved));
    await userEvent.click(again.getByRole("button", { name: "Recusar pedido" }));
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/equipe/creci"));
    expect(sent.at(-1)).toEqual({ reason: "other", message: "Falta a frente da carteira.", version: 7 });
  });
});

describe("approving", () => {
  it("only after opening the card, with everything confirmed and the repeated number seen", async () => {
    check.same_number = true;
    server.use(decides("approval", saved));
    open();
    expect(await screen.findByText(/Outra pessoa já foi conferida com este número\. Pode ser normal/)).toBeVisible();
    await press("Aprovar");
    let form = await sheet("Aprovar");
    expect(form.getByText("Abra a foto da carteira antes de aprovar.")).toBeVisible();
    expect(form.queryByRole("button", { name: "Aprovar conferência" })).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await openCard();
    await press("Aprovar");
    form = await sheet("Aprovar");
    expect(form.getByText("Atenção: outra pessoa já foi conferida com este número.")).toBeVisible();
    expect(form.getByText("Vamos conferir de novo em 25/06/2027.")).toBeVisible();
    expect(form.getAllByRole("checkbox")).toHaveLength(4);
    await userEvent.click(form.getByRole("button", { name: "Aprovar conferência" }));
    expect(await form.findByText("Escolha uma opção.")).toBeVisible();
    expect(form.getAllByText("Marque se você viu isto. Se não viu, não aprove.")).toHaveLength(4);
    expect(sent).toEqual([]);

    await fillApproval();
    await userEvent.click(form.getByRole("button", { name: "Aprovar conferência" }));
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/equipe/creci"));
    expect(await screen.findByText("Conferência aprovada.")).toBeVisible();
    expect(sent).toEqual([
      {
        source: "council_search",
        confirms_registration: true,
        confirms_name: true,
        confirms_active: true,
        confirms_card: true,
        version: 7,
        same_number: true,
      },
    ]);
  });

  it("does not take a card opened before for one that was seen here", async () => {
    check.is_card_opened = true;
    open();
    await press("Aprovar");
    const form = await sheet("Aprovar");
    expect(form.getByText("Abra a foto da carteira antes de aprovar.")).toBeVisible();
    expect(form.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("does not ask for the card when checking again", async () => {
    check = { ...check, state: "checked", can_be_suspended: true, decided_at: "2026-06-29T15:00:00Z", check_again_on: "2026-12-26" };
    server.use(decides("approval", saved));
    open();
    await press("Aprovar de novo");
    const form = await fillApproval();
    expect(form.getAllByRole("checkbox")).toHaveLength(3);
    await userEvent.click(form.getByRole("button", { name: "Aprovar conferência" }));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).not.toHaveProperty("confirms_card");
  });

  it("stops when somebody else decided first, and shows how the case is", async () => {
    server.use(
      decides("approval", () => {
        check = { ...check, version: 8, state: "refused", decided_at: "2026-12-27T15:00:00Z" };
        return fail(409, "conflict");
      }),
    );
    open();
    await openCard();
    await press("Aprovar");
    const form = await fillApproval();
    await userEvent.click(form.getByRole("button", { name: "Aprovar conferência" }));
    expect(await form.findByText("Este pedido mudou enquanto você conferia. Recarregue para ver como está.")).toBeVisible();
    expect(form.getByRole("button", { name: "Aprovar conferência" })).toBeDisabled();
    expect(form.getAllByRole("checkbox", { checked: true })).toHaveLength(4);
    await userEvent.click(form.getByRole("button", { name: "Recarregar" }));
    expect(await screen.findByText("Recusado em 27/12/2026")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Aprovar" })).not.toBeInTheDocument();
    expect(sent).toHaveLength(1);
  });

  it("does not send twice after a lost answer", async () => {
    server.use(decides("approval", () => HttpResponse.error()));
    open();
    await openCard();
    await press("Aprovar");
    const form = await fillApproval();
    await userEvent.click(form.getByRole("button", { name: "Aprovar conferência" }));
    expect(await form.findByText("Não deu para confirmar se a decisão foi salva. Recarregue antes de repetir.")).toBeVisible();
    expect(form.getByRole("button", { name: "Aprovar conferência" })).toBeDisabled();

    // Closed and opened again, in this sheet or in the other, it still waits for the reading.
    await userEvent.keyboard("{Escape}");
    await press("Descartar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Recusar");
    expect((await sheet("Recusar")).getByRole("button", { name: "Recusar pedido" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Aprovar");
    const again = await sheet("Aprovar");
    expect(again.getByText("Não deu para confirmar se a decisão foi salva. Recarregue antes de repetir.")).toBeVisible();
    expect(again.getByRole("button", { name: "Aprovar conferência" })).toBeDisabled();
    await userEvent.click(again.getByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Aprovar");
    // The confirmations are of what was seen before.
    expect((await sheet("Aprovar")).queryAllByRole("checkbox", { checked: true })).toEqual([]);
    await waitFor(() => expect(screen.getByRole("button", { name: "Aprovar conferência" })).toBeEnabled());
    expect(sent).toHaveLength(1);
  });

  it("keeps what was filled after many decisions", async () => {
    server.use(decides("approval", () => fail(429, "rate_limited", null, "Erro", 120)));
    open();
    await openCard();
    await press("Aprovar");
    const form = await fillApproval();
    await userEvent.click(form.getByRole("button", { name: "Aprovar conferência" }));
    expect(await form.findByText("Muitas decisões em pouco tempo. Tente de novo em 2 minutos.")).toBeVisible();
    expect(form.getAllByRole("checkbox", { checked: true })).toHaveLength(4);
    expect(form.getByRole("button", { name: "Aprovar conferência" })).toBeEnabled();
  });
});

describe("refusing and suspending", () => {
  const both = [
    "O número, o estado ou o tipo não são os que aparecem na carteira ou no conselho.",
    "O nome do perfil não é o que aparece na carteira ou no conselho.",
    "Não encontramos esta inscrição na consulta do conselho.",
    "O conselho não mostra esta inscrição como ativa.",
  ];

  it("shows the reasons of a refusal as the broker reads them", async () => {
    server.use(decides("refusal", saved));
    open();
    await press("Recusar");
    const form = await sheet("Recusar");
    expect(form.getAllByRole("radio").map((radio) => (radio as HTMLButtonElement).labels?.[0]?.textContent)).toEqual([
      "Não conseguimos ler a foto da carteira. Envie outra, sem cortes nem reflexo.",
      ...both,
      "Outro motivo",
    ]);
    expect(form.getByText("Ana Exemplo recebe um e-mail e lê o motivo no perfil.")).toBeVisible();
    expect(
      form.getByText("Se o motivo não for a foto da carteira, o que depende da conferência, como o site, também sai do ar."),
    ).toBeVisible();
    await userEvent.click(form.getByRole("button", { name: "Recusar pedido" }));
    expect(await form.findByText("Escolha um motivo.")).toBeVisible();
    await userEvent.click(form.getByRole("radio", { name: both[2] }));
    await userEvent.click(form.getByRole("button", { name: "Recusar pedido" }));
    await waitFor(() => expect(sent).toEqual([{ reason: "not_found", version: 7 }]));
    expect(await screen.findByText("Pedido recusado.")).toBeVisible();
  });

  it("suspends without a version, with a text of 10 to 300 characters", async () => {
    check = { ...check, state: "data_changed", can_be_suspended: true };
    server.use(decides("suspension", saved));
    open();
    await press("Suspender");
    const form = await sheet("Suspender");
    expect(form.getAllByRole("radio").map((radio) => (radio as HTMLButtonElement).labels?.[0]?.textContent)).toEqual([
      ...both,
      "Recebemos um aviso e precisamos conferir a sua inscrição.",
      "Outro motivo",
    ]);
    await userEvent.click(form.getByRole("radio", { name: "Outro motivo" }));
    const text = form.getByLabelText("Explique para o corretor");
    expect(text).toHaveAttribute("autocomplete", "off");
    await userEvent.type(text, "Curto");
    await userEvent.click(form.getByRole("button", { name: "Suspender conferência" }));
    expect(await form.findByText("Escreva de 10 a 300 caracteres.")).toBeVisible();
    fireEvent.change(text, { target: { value: "é".repeat(301) } });
    await waitFor(() => expect(form.getByText("Escreva de 10 a 300 caracteres.")).toBeVisible());
    fireEvent.change(text, { target: { value: "  A inscrição é de outra pessoa.  " } });
    await userEvent.click(form.getByRole("button", { name: "Suspender conferência" }));
    await waitFor(() => expect(sent).toEqual([{ reason: "other", message: "A inscrição é de outra pessoa." }]));
    expect(await screen.findByText("Conferência suspensa.")).toBeVisible();
  });

  it("brings back the text that was being written when the clock ended the entry", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    open();
    await press("Recusar");
    let form = await sheet("Recusar");
    await userEvent.click(form.getByRole("radio", { name: "Outro motivo" }));
    await userEvent.type(form.getByLabelText("Explique para o corretor"), "Falta a frente da carteira.");
    isInside = false;
    vi.setSystemTime(Date.now() + 4 * 3_600_000 + 1_000);
    fireEvent(document, new Event("visibilitychange"));
    expect(await screen.findByText("Sua entrada terminou. Confirme que é você para continuar.")).toBeVisible();
    expect(document.body).not.toHaveTextContent("Ana Exemplo");
    await enter();
    form = await sheet("Recusar");
    expect(form.getByLabelText("Explique para o corretor")).toHaveValue("Falta a frente da carteira.");
    expect(sent).toEqual([]);
  });

  it("brings the text back after a case that changed", async () => {
    server.use(
      decides("refusal", () => {
        check = { ...check, version: 8 };
        return fail(409, "conflict");
      }),
    );
    open();
    await press("Recusar");
    let form = await sheet("Recusar");
    await userEvent.click(form.getByRole("radio", { name: "Outro motivo" }));
    await userEvent.type(form.getByLabelText("Explique para o corretor"), "Falta a frente da carteira.");
    await userEvent.click(form.getByRole("button", { name: "Recusar pedido" }));
    await userEvent.click(await form.findByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Recusar");
    form = await sheet("Recusar");
    expect(form.getByLabelText("Explique para o corretor")).toHaveValue("Falta a frente da carteira.");
    server.use(decides("refusal", saved));
    await userEvent.click(form.getByRole("button", { name: "Recusar pedido" }));
    await waitFor(() => expect(sent.at(-1)).toMatchObject({ version: 8 }));
  });
});
