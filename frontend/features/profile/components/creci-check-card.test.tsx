import { File as NodeFile } from "node:buffer";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { describe, expect, it, vi } from "vitest";
import { holdLeavingSheets } from "@/test/leaving-sheet";
import { server } from "@/test/server";
import type { Profile } from "../api/use-profile";
import type { CreciCheck } from "./creci-check";
import { findStep, profileUrl, renderPage, save, serve } from "./test-harness";
import { newProfile, savedProfile } from "./test-support";

// The page would keep the person that one case reads, and in the next ones every write would ask who is signed in first.
vi.mock("@/lib/api/send", async (original) => ({ ...(await original<object>()), confirmPerson: vi.fn() }));
vi.mock("next/link", async () => ({ default: (await import("./test-link")).TestLink }));

const requestUrl = `${profileUrl}/creci-check-requests`;
const cardUrl = `${profileUrl}/creci-card`;
const since = "2026-12-26T13:00:00Z";

const withCheck = (check: Partial<CreciCheck>, profile: Profile = savedProfile): Profile => ({
  ...profile,
  creci_check: { state: "not_asked", is_barred: false, since: null, reason: null, message: null, missing: [], history: [], ...check },
});
const waiting = withCheck({ state: "waiting", since });
const checked = withCheck({ state: "checked", since });

const failWith = (status: number, code: string, field: string | null = null, message = "Erro") =>
  HttpResponse.json({ error: { code, field, message } }, { status });

function open(profile: Profile, siteEnabled = false, step = "creci") {
  const api = serve(profile);
  const user = { site_enabled: siteEnabled, workspace: { id: "conta" }, workspaces: [] };
  server.use(http.get("*/api/me", () => HttpResponse.json({ data: user })));
  return { api, ...renderPage(`?etapa=${step}`) };
}
const findCard = async () =>
  (await screen.findByRole("heading", { level: 3, name: "Conferência do CRECI" })).closest<HTMLElement>("[data-slot=card]")!;
const cardHeading = () => screen.getByRole("heading", { level: 3, name: "Conferência do CRECI" });
const notices = () => toast.getToasts().flatMap((shown) => ("title" in shown ? [shown.title] : []));
const jpg = (name = "carteira.jpg") => new NodeFile(["foto"], name, { type: "image/jpeg" }) as unknown as File;
const choosePhoto = async (file = jpg()) =>
  userEvent.upload(await screen.findByLabelText("Foto da carteira", { selector: "input" }), file);

async function ask(button = "Pedir conferência") {
  await userEvent.click(await screen.findByRole("button", { name: button }));
  const question = screen.getByRole("alertdialog", { name: "Pedir a conferência do CRECI?" });
  await userEvent.click(within(question).getByRole("button", { name: "Pedir conferência" }));
}

describe("switched off", () => {
  it("leaves the step, the summary and the texts as they were", async () => {
    serve(savedProfile);
    const { container } = renderPage("?etapa=creci");
    await findStep(/CRECI/);
    expect(screen.queryByText("Conferência do CRECI")).not.toBeInTheDocument();
    expect(container).toHaveTextContent("Informado por você. Ainda não conferimos com o CRECI. Necessário para publicar.");
    expect(container).toHaveTextContent("Comprova o CRECI informado. Não aparece para o público. JPG, PNG ou WebP, até 10 MB.");
    expect(container).not.toHaveTextContent(/conferência|nossa equipe|só a frente/i);
  });

  it("saves changed data and removes the photo without a question", async () => {
    const api = serve(savedProfile);
    let removed = 0;
    server.use(
      http.delete(cardUrl, () => {
        removed += 1;
        return HttpResponse.json({ data: api.profile });
      }),
    );
    renderPage("?etapa=creci");
    await userEvent.click(await screen.findByRole("button", { name: "Remover Foto da carteira" }));
    await waitFor(() => expect(removed).toBe(1));
    await userEvent.type(screen.getByLabelText("Número do CRECI"), "4");
    await save();
    await waitFor(() => expect(api.bodies).toHaveLength(1));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });
});

describe("what each state says, and what to do next", () => {
  const again = "Pedir de novo";
  const support = "Se achar que erramos, fale com o suporte.";
  it.each<[string, Partial<CreciCheck>, string, string[], string | undefined]>([
    [
      "not asked",
      {},
      "CRECI ainda não conferido",
      ["Nossa equipe compara o seu perfil e a foto da carteira com a consulta do conselho do seu estado."],
      "Pedir conferência",
    ],
    [
      "waiting",
      { state: "waiting", since },
      "Conferência pedida em 26/12/2026",
      ["Você recebe um e-mail quando terminar.", "o pedido sai da fila."],
      undefined,
    ],
    ["request changed", { state: "request_changed", since }, "O pedido saiu da fila", ["Você mudou os dados ou a foto depois de pedir."], again],
    [
      "checked",
      { state: "checked", since },
      "CRECI conferido em 26/12/2026",
      ["comparou os seus dados com a consulta do conselho nesse dia. Não substitui a certidão do conselho.", "Você pode remover."],
      "Remover a foto",
    ],
    [
      "data changed",
      { state: "data_changed", since },
      "A conferência não vale mais",
      ["Você mudou os dados que conferimos em 26/12/2026. O que depende da conferência está fora do ar. Se foi engano, volte aos dados de antes e a conferência volta a valer."],
      again,
    ],
    [
      "refused",
      { state: "refused", since, reason: "not_found" },
      "Não conseguimos conferir",
      [
        "Não encontramos esta inscrição na consulta do conselho.",
        "Corrija e peça de novo.",
        support,
        "O que depende da conferência fica fora do ar até uma nova.",
      ],
      again,
    ],
    [
      "refused with a text of the team",
      { state: "refused", since, reason: "other", message: "A foto é de outra pessoa." },
      "Não conseguimos conferir",
      ["A foto é de outra pessoa."],
      again,
    ],
    [
      "suspended",
      { state: "suspended", since, reason: "reported" },
      "Conferência suspensa em 26/12/2026",
      [
        "Recebemos um aviso e precisamos conferir a sua inscrição.",
        "O que depende dela fica fora do ar até uma nova conferência aprovada. O resto do sistema continua igual.",
        support,
      ],
      again,
    ],
  ])("%s", async (_, check, title, texts, action) => {
    open(withCheck(check));
    const card = await findCard();
    expect(within(card).getByRole("status")).toHaveTextContent(title);
    for (const text of texts) expect(card).toHaveTextContent(text);
    expect(within(card).queryAllByRole("button").map((button) => button.textContent)).toEqual(action ? [action] : []);
    // A person compared, on a day. Nothing says that the council spoke, nor when the answer comes.
    expect(card).not.toHaveTextContent(/verificad|garanti|o conselho (confirmou|aprovou)|em até|prazo/i);
  });

  it("keeps the site out of an unreadable photo, and names it only for who may have one", async () => {
    const { unmount } = open(withCheck({ state: "refused", since, reason: "card_unreadable" }), true);
    const card = await findCard();
    expect(card).toHaveTextContent("Não conseguimos ler a foto da carteira. Envie outra, sem cortes nem reflexo.");
    expect(card).not.toHaveTextContent("fora do ar");
    unmount();
    open(withCheck({ state: "refused", since, reason: "not_active" }), true);
    await waitFor(async () =>
      expect(await findCard()).toHaveTextContent("O que depende da conferência, como o seu site, fica fora do ar até uma nova."),
    );
  });

  it.each<[string, Partial<CreciCheck>]>([
    ["a new request waits", { state: "waiting" }],
    ["the new request left the queue", { state: "request_changed" }],
    ["the new photo cannot be read", { state: "refused", reason: "card_unreadable" }],
  ])("says that the site is still off while %s, only for who is barred", async (_, check) => {
    const { unmount } = open(withCheck({ since, ...check }), true);
    expect(await findCard()).not.toHaveTextContent("fora do ar");
    unmount();
    open(withCheck({ since, ...check, is_barred: true }), true);
    await waitFor(async () =>
      expect(await findCard()).toHaveTextContent(
        "O que depende da conferência, como o seu site, está fora do ar até uma nova conferência aprovada.",
      ),
    );
  });

  it("says that a checked CRECI with another situation publishes nothing", async () => {
    const creci = { ...savedProfile.public.creci, status: "suspended" };
    open({ ...checked, public: { ...checked.public, creci } });
    expect(await findCard()).toHaveTextContent("No seu perfil a situação está como Suspenso, então nada é publicado.");
  });

  it("changes the help of the step and of the photo, by the type", async () => {
    const { container } = open(withCheck({}));
    await findCard();
    expect(container).toHaveTextContent("Informado por você. Necessário para publicar.");
    expect(container).toHaveTextContent("Nossa equipe só abre quando você pede a conferência.");
    expect(container).toHaveTextContent("Só a frente. O verso pode ter CPF, RG e o nome dos seus pais.");
    await userEvent.selectOptions(screen.getByLabelText("Tipo"), "Pessoa jurídica");
    expect(container).toHaveTextContent("Envie o certificado de inscrição da empresa.");
    expect(container).not.toHaveTextContent("Só a frente.");
  });

  it("says in the summary that the check is missing, only until it is done", async () => {
    const { unmount } = open(withCheck({}), false, "identificacao");
    expect(await screen.findByText(/Falta a conferência do CRECI\./)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("link", { name: "Ver a conferência do CRECI" }));
    expect(await findStep(/CRECI/)).toHaveFocus();
    unmount();
    open(checked);
    await findCard();
    expect(screen.queryByText(/Falta a conferência do CRECI\./)).not.toBeInTheDocument();
  });
});

describe("what is missing", () => {
  const names = ["Nome completo", "Nome profissional", "CPF ou CNPJ", "Número do CRECI", "Estado (UF)", "Tipo", "Situação", "Foto da carteira"];
  const all = ["full_name", "professional_name", "document", "creci_number", "creci_state", "creci_type", "creci_status", "creci_card"];

  it("links to each field, in this step and in the other, and offers no request", async () => {
    open(withCheck({ missing: all }, newProfile));
    const card = await findCard();
    expect(within(card).getAllByRole("link").map((link) => link.textContent)).toEqual(names);
    expect(within(card).queryByRole("button")).not.toBeInTheDocument();
    await userEvent.click(within(card).getByRole("link", { name: "Número do CRECI" }));
    expect(screen.getByLabelText("Número do CRECI")).toHaveFocus();
    await userEvent.click(within(card).getByRole("link", { name: "Foto da carteira" }));
    expect(within(screen.getByRole("group", { name: "Foto da carteira" })).getByRole("button", { name: "Escolher foto" })).toHaveFocus();
    await userEvent.click(within(card).getByRole("link", { name: "Nome profissional" }));
    await findStep(/Identificação/);
    await waitFor(() => expect(screen.getByLabelText("Nome profissional")).toHaveFocus());
  });

  it.each([
    ["intern", "active", ["creci_type"], "O CRECI de estagiário não permite anunciar em nome próprio, então não é conferido.", 0],
    ["individual", "cancelled", ["creci_status"], "Só conferimos um CRECI ativo.", 1],
  ])("explains why a CRECI %s %s is not checked", async (type, status, missing, text, links) => {
    const creci = { ...savedProfile.public.creci, type, status };
    open(withCheck({ missing }, { ...savedProfile, public: { ...savedProfile.public, creci } }));
    const card = await findCard();
    expect(card).toHaveTextContent(text);
    expect(within(card).queryAllByRole("link")).toHaveLength(links);
    expect(within(card).queryByRole("button")).not.toBeInTheDocument();
  });

  it("asks to save first when something was typed", async () => {
    open(withCheck({}));
    const card = await findCard();
    await userEvent.type(screen.getByLabelText("Cargo"), " chefe");
    expect(card).toHaveTextContent("Salve esta etapa para pedir a conferência.");
    expect(within(card).queryByRole("button")).not.toBeInTheDocument();
  });
});

describe("asking", () => {
  function answer(respond: (api: { profile: Profile }) => Response | Promise<Response>, profile = withCheck({})) {
    const { api } = open(profile);
    const bodies: unknown[] = [];
    server.use(
      http.post(requestUrl, async ({ request }) => {
        bodies.push(await request.json());
        return respond(api);
      }),
    );
    return { api, bodies };
  }

  it("says who opens the photo before anything is sent, and Cancelar sends nothing", async () => {
    const { bodies } = answer(() => failWith(500, "internal_error"));
    await userEvent.click(await screen.findByRole("button", { name: "Pedir conferência" }));
    expect(screen.getByRole("alertdialog")).toHaveAccessibleDescription(
      "Uma pessoa da nossa equipe vai abrir a foto da sua carteira e comparar nome, número, estado, tipo e situação com a consulta do conselho. Ela também vê a foto do seu perfil e parte do seu CPF ou CNPJ. Cada abertura da foto da carteira fica registrada, e você vê a data aqui.",
    );
    expect(screen.getByRole("button", { name: "Cancelar" })).toHaveFocus();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("sends the versions on the screen once, then waits, with the focus on the title", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    const { bodies } = answer(async (api) => {
      await held;
      api.profile = waiting;
      return HttpResponse.json({ data: waiting });
    });
    await ask();
    const pending = await screen.findByRole("button", { name: "Pedindo…" });
    await userEvent.click(pending);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    release();
    expect(await screen.findByText("Conferência pedida em 26/12/2026")).toBeInTheDocument();
    await waitFor(() => expect(cardHeading()).toHaveFocus());
    expect(notices()).toEqual(["Pedido enviado."]);
    expect(bodies).toEqual([{ identification_version: 1, creci_version: 2, consent_version: 1 }]);
  });

  it("holds the photo, the button and saving until the answer, also after leaving the step and coming back", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    const { api, bodies } = answer(async (api) => {
      await held;
      api.profile = waiting;
      return HttpResponse.json({ data: waiting });
    });
    const saving = () => screen.findByRole("button", { name: "Esperando o pedido…" });
    await ask();
    await userEvent.click(await saving());
    await userEvent.click(screen.getByRole("link", { name: "Voltar" }));
    await findStep(/Identificação/);
    await userEvent.click(await saving());
    await userEvent.click(screen.getByRole("link", { name: /^CRECI/ }));
    expect(await screen.findByRole("button", { name: "Pedindo…" })).toHaveAttribute("aria-disabled", "true");
    for (const name of ["Trocar foto", "Remover Foto da carteira"]) {
      expect(screen.getByRole("button", { name })).toHaveAttribute("aria-disabled", "true");
    }
    await userEvent.click(await saving());
    expect(api.bodies).toEqual([]);
    release();
    expect(await screen.findByText("Conferência pedida em 26/12/2026")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: /^Salvar e/ })).toHaveAttribute("aria-disabled", "false");
    expect(screen.getByRole("button", { name: "Trocar foto" })).toHaveAttribute("aria-disabled", "false");
    expect(bodies).toHaveLength(1);
  });

  it("leads to what the API says is missing", async () => {
    answer((api) => {
      api.profile = withCheck({ missing: ["creci_card"] });
      return failWith(422, "validation_error", "creci_card", "Preencha para pedir a conferência.");
    });
    await ask();
    await waitFor(() => expect(screen.getByRole("link", { name: "Foto da carteira" })).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Pedir conferência" })).not.toBeInTheDocument();
  });

  it("offers to reload when the profile was saved somewhere else, and then sends the new versions", async () => {
    const changed = withCheck({});
    changed.steps = changed.steps.map((step) => (step.step === "creci" ? { ...step, version: 7 } : step));
    let tries = 0;
    const { bodies } = answer((api) => {
      tries += 1;
      api.profile = tries === 1 ? changed : waiting;
      return tries === 1 ? failWith(409, "conflict") : HttpResponse.json({ data: waiting });
    });
    await ask();
    expect(await screen.findByRole("alert")).toHaveTextContent(/alterados em outro lugar/);
    await userEvent.click(screen.getByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
    await ask();
    await screen.findByText("Conferência pedida em 26/12/2026");
    expect(bodies).toEqual([
      { identification_version: 1, creci_version: 2, consent_version: 1 },
      { identification_version: 1, creci_version: 7, consent_version: 1 },
    ]);
  });

  it("asks to load the page again when the text of the question changed", async () => {
    const text = "O texto deste pedido mudou. Atualize a página e leia de novo antes de pedir.";
    answer(() => failWith(409, "refused", null, text));
    await ask();
    expect(await screen.findByRole("alert")).toHaveTextContent(text);
    expect(screen.queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument();
  });

  it("shows how it is when it was already asked", async () => {
    answer((api) => {
      api.profile = waiting;
      return failWith(409, "refused", null, "Você já pediu a conferência do CRECI.");
    });
    await ask();
    expect(await screen.findByText("Conferência pedida em 26/12/2026")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
  });

  it("says that the requests of the day are over", async () => {
    answer(() => failWith(429, "rate_limited"));
    await ask();
    expect(await screen.findByRole("alert")).toHaveTextContent("Você já pediu várias vezes hoje. Tente de novo amanhã.");
  });

  it.each([
    ["no answer", () => HttpResponse.error(), "Verifique sua conexão e confira aqui antes de repetir."],
    ["a 500", () => failWith(500, "internal_error"), "Confira aqui antes de repetir."],
  ])("after %s says that it may have been sent, and the button is still there", async (_, respond, advice) => {
    answer(respond);
    await ask();
    expect(await screen.findByRole("alert")).toHaveTextContent(`Não deu para confirmar se o pedido foi enviado. ${advice}`);
    expect(await screen.findByRole("button", { name: "Pedir conferência" })).toBeInTheDocument();
    expect(notices()).toEqual([]);
  });

  it("shows the request that arrived although its answer was lost, instead of the doubt", async () => {
    answer((api) => {
      api.profile = waiting;
      return HttpResponse.error();
    });
    await ask();
    expect(await screen.findByText("Conferência pedida em 26/12/2026")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Pedir conferência" })).not.toBeInTheDocument();
    await waitFor(() => expect(cardHeading()).toHaveFocus());
  });

  it("tells who already left the step", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    answer(async () => {
      await held;
      return HttpResponse.error();
    });
    await ask();
    await userEvent.click(screen.getByRole("link", { name: "Voltar" }));
    await findStep(/Identificação/);
    release();
    await waitFor(() =>
      expect(notices()).toEqual([
        "Não deu para confirmar se o pedido de conferência do CRECI foi enviado. Verifique sua conexão e confira em Perfil, etapa CRECI, antes de repetir.",
      ]),
    );
  });
});

describe("the photo of the card", () => {
  it("holds the request while a slow photo is on its way, also after leaving the step and coming back", async () => {
    const { api } = open(withCheck({ state: "refused", since, reason: "card_unreadable" }));
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.put(cardUrl, async () => {
        await held;
        return HttpResponse.json({ data: api.profile });
      }),
    );
    await choosePhoto();
    const text = "Espere a foto da carteira terminar de salvar para pedir.";
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Pedir de novo" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("link", { name: "Voltar" }));
    await findStep(/Identificação/);
    await userEvent.click(screen.getByRole("link", { name: /^CRECI/ }));
    expect(await screen.findByText(text)).toBeInTheDocument();
    release();
    expect(await screen.findByRole("button", { name: "Pedir de novo" })).toBeInTheDocument();
  });

  it.each([
    ["one that the API cannot read", () => jpg(), "Não foi possível ler esta foto."],
    [
      "one that is too big",
      () => new File([new Uint8Array(10 * 1024 * 1024 + 1)], "carteira.jpg", { type: "image/jpeg" }),
      "A foto passa de 10 MB. Envie uma versão menor ou um print dela.",
    ],
  ])("says why it did not take %s, and the check stays as it was", async (_, file, text) => {
    open(withCheck({ missing: ["creci_card"] }));
    server.use(http.put(cardUrl, () => failWith(422, "validation_error", "creci_card", "Não foi possível ler esta foto.")));
    await choosePhoto(file());
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(within(await findCard()).getByRole("link", { name: "Foto da carteira" })).toBeInTheDocument();
  });

  it("asks before another photo, or none, takes the request out of the queue", async () => {
    const { api } = open(waiting);
    const sent: string[] = [];
    const write = ({ request }: { request: Request }) => {
      sent.push(request.method);
      api.profile = withCheck({ state: "request_changed", since });
      return HttpResponse.json({ data: api.profile });
    };
    server.use(http.put(cardUrl, write), http.delete(cardUrl, write));
    await choosePhoto();
    const question = await screen.findByRole("alertdialog", { name: "Mudar os dados do pedido?" });
    expect(question).toHaveAccessibleDescription("O pedido sai da fila, e você precisa pedir de novo.");
    await userEvent.click(screen.getByRole("button", { name: "Continuar editando" }));
    await userEvent.click(screen.getByRole("button", { name: "Remover Foto da carteira" }));
    await userEvent.click(await screen.findByRole("button", { name: "Continuar editando" }));
    expect(sent).toEqual([]);
    await choosePhoto();
    await userEvent.click(await screen.findByRole("button", { name: "Mudar e salvar" }));
    expect(await screen.findByText("O pedido saiu da fila")).toBeInTheDocument();
    expect(sent).toEqual(["PUT"]);
  });

  it("is removed from the card once checked, without a question, and the check stays", async () => {
    const { api } = open(checked);
    server.use(
      http.delete(cardUrl, () => {
        api.profile = { ...checked, private: { ...checked.private, has_creci_card: false } };
        return HttpResponse.json({ data: api.profile });
      }),
    );
    await userEvent.click(await screen.findByRole("button", { name: "Remover a foto" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Remover a foto" })).not.toBeInTheDocument());
    expect(screen.getByText("CRECI conferido em 26/12/2026")).toBeInTheDocument();
    expect(await findCard()).not.toHaveTextContent("A foto da carteira não é mais necessária.");
    await waitFor(() => expect(cardHeading()).toHaveFocus());
  });

  it("says when it could not be removed", async () => {
    open(checked);
    server.use(http.delete(cardUrl, () => failWith(500, "internal_error")));
    await userEvent.click(await screen.findByRole("button", { name: "Remover a foto" }));
    expect(
      await screen.findByText("Não deu para confirmar se a foto foi removida. Veja se ela ainda aparece aqui antes de repetir."),
    ).toBeInTheDocument();
  });
});

describe("before losing the check", () => {
  it.each([
    ["checked", checked, "Mudar os dados conferidos?", "A conferência de 26/12/2026 deixa de valer agora, e o que depende dela sai do ar até uma nova."],
    ["waiting", waiting, "Mudar os dados do pedido?", "O pedido sai da fila, e você precisa pedir de novo."],
  ])("asks while %s, and saves only when told to", async (_, profile, title, description) => {
    const { api } = open(profile);
    await userEvent.type(await screen.findByLabelText("Número do CRECI"), "4");
    await save();
    expect(await screen.findByRole("alertdialog", { name: title })).toHaveAccessibleDescription(description);
    await userEvent.click(screen.getByRole("button", { name: "Continuar editando" }));
    expect(api.bodies).toEqual([]);
    expect(screen.getByLabelText("Número do CRECI")).toHaveValue("E-1234");
    await save();
    await userEvent.click(await screen.findByRole("button", { name: "Mudar e salvar" }));
    await findStep(/Contato/);
    expect(api.bodies).toEqual([{ path: "creci", body: expect.objectContaining({ version: 2, number: "E-1234" }) }]);
  });

  it("saves only when the question is gone, or it would take the focus from the answer", async () => {
    const { gone } = holdLeavingSheets();
    const { api } = open(waiting);
    await userEvent.type(await screen.findByLabelText("Número do CRECI"), "4");
    await save();
    const question = await screen.findByRole("alertdialog");
    await userEvent.click(within(question).getByRole("button", { name: "Mudar e salvar" }));
    expect(question).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvando…", hidden: true })).not.toBeInTheDocument();
    await gone(question);
    await findStep(/Contato/);
    expect(api.bodies).toHaveLength(1);
  });

  // Safari gives no focus to a button that is clicked.
  it("gives the focus to the save button when nothing had it", async () => {
    open(waiting);
    const number = await screen.findByLabelText("Número do CRECI");
    await userEvent.type(number, "4");
    act(() => number.blur());
    const button = screen.getByRole("button", { name: /^Salvar e/ });
    fireEvent.click(button);
    await userEvent.click(await screen.findByRole("button", { name: "Continuar editando" }));
    await waitFor(() => expect(button).toHaveFocus());
  });

  it.each(["Nome completo", "Nome profissional"])("asks also for the %s", async (label) => {
    const { api } = open(checked, false, "identificacao");
    await userEvent.type(await screen.findByLabelText(label), " Souza");
    await save();
    expect(await screen.findByRole("alertdialog", { name: "Mudar os dados conferidos?" })).toBeInTheDocument();
    expect(api.bodies).toEqual([]);
  });

  it("asks also for the document", async () => {
    const { api } = open(checked, false, "identificacao");
    await userEvent.click(await screen.findByRole("button", { name: "Alterar CPF" }));
    await userEvent.type(screen.getByLabelText("CPF"), "11144477735");
    await save();
    expect(await screen.findByRole("alertdialog", { name: "Mudar os dados conferidos?" })).toBeInTheDocument();
    expect(api.bodies).toEqual([]);
  });

  it("does not ask for what is not compared, nor when there is nothing to lose", async () => {
    const { api, unmount } = open(checked);
    await userEvent.type(await screen.findByLabelText("Cargo"), " chefe");
    await save();
    await findStep(/Contato/);
    expect(api.bodies).toHaveLength(1);
    unmount();
    const second = open(withCheck({ state: "data_changed", since }));
    await userEvent.type(await screen.findByLabelText("Número do CRECI"), "4");
    await save();
    await findStep(/Contato/);
    expect(second.api.bodies).toHaveLength(1);
  });
});

describe("history", () => {
  const event = (name: string, more: Partial<CreciCheck["history"][number]> = {}) => ({
    event: name,
    creci_number: "E-123",
    creci_state: "SP",
    occurred_at: since,
    // The API does not send it. If it ever does, it does not show.
    team_user_name: "Pessoa da Equipe",
    ...more,
  });

  it("is closed, tells each step with its day and hour, and never who", async () => {
    const history = [
      event("suspended", { reason: "other", message: "Motivo escrito." }),
      event("approved"),
      event("refused", { reason: "name_differs" }),
      event("card_opened"),
      event("asked"),
    ];
    open(withCheck({ state: "suspended", since, reason: "other", message: "Motivo escrito.", history }));
    const fold = await screen.findByRole("button", { name: /^Histórico da conferência/ });
    expect(fold).toHaveAttribute("aria-expanded", "false");
    expect(fold).toHaveTextContent("5 registros");
    await userEvent.click(fold);
    const items = within(await findCard()).getAllByRole("listitem");
    expect(items.map((item) => item.firstElementChild?.textContent)).toEqual([
      "Conferência suspensa: Motivo escrito.",
      "Conferido",
      "Não conferido: O nome do perfil não é o que aparece na carteira ou no conselho.",
      "A equipe do Imobflix abriu a foto da sua carteira",
      "Você pediu a conferência",
    ]);
    for (const item of items) expect(item).toHaveTextContent("26/12/2026 10:00 · CRECI E-123/SP");
    expect(await findCard()).not.toHaveTextContent("Pessoa da Equipe");
  });

  it("is not there before the first request", async () => {
    open(withCheck({}));
    await findCard();
    expect(screen.queryByText("Histórico da conferência")).not.toBeInTheDocument();
  });
});
