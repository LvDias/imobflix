import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { toast } from "sonner";
import type { components } from "@/lib/api/schema";
import { drawFramesEarly, renderSignedIn } from "@/features/customers/shared/components/test-support";
import { expectFailureAfterDiscarding, heldRequest } from "@/test/late-failure";
import { server } from "@/test/server";
import { suggestedConsent } from "../schemas/lead-form";
import { LeadFormsPage } from "./lead-forms-page";

type Schemas = components["schemas"];

const notice = "Com o envio, também ficam guardados o endereço desta página e a campanha.";
const site: Schemas["ListedLeadFormDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000f0",
  version: 2,
  key: "0193e0a0-0000-7000-8000-0000000000f1",
  name: "Página inicial",
  intent: "buy",
  sites: ["https://www.exemplo.com.br"],
  is_active: true,
  consent_text: "Autorizo o contato.",
  consent_version: 1,
  notice,
  is_notice_current: true,
  policy_url: null,
  policy_name: null,
  has_old_code: false,
};
const refuse = (status: number, code: string, message = "Erro", field: string | null = null) =>
  HttpResponse.json({ error: { code, message, field } }, { status });

let forms: Schemas["ListedLeadFormDto"][];
let sent: unknown[];

beforeEach(() => {
  vi.restoreAllMocks();
  forms = [site];
  sent = [];
  server.use(
    http.get("*/api/lead-forms", () =>
      HttpResponse.json({ data: forms, meta: { page: 1, per_page: 20, total: forms.length } }),
    ),
    http.post("*/api/lead-forms", async ({ request }) => {
      const body = (await request.json()) as Schemas["CreateLeadFormBody"];
      sent.push(body);
      const data = { ...site, ...body, id: "novo", version: 1 };
      forms = [data, ...forms];
      return HttpResponse.json({ data }, { status: 201 });
    }),
    http.patch("*/api/lead-forms/:id", async ({ request }) => {
      const body = (await request.json()) as Partial<Schemas["LeadFormDto"]> & { update_notice?: boolean };
      sent.push(body);
      const { update_notice, ...changes } = body;
      const [form] = forms;
      const after = { ...form, ...changes, version: form.version + 1 };
      if (update_notice || after.consent_text !== form.consent_text || after.policy_url !== form.policy_url) {
        Object.assign(after, { consent_version: form.consent_version + 1, notice, is_notice_current: true });
      }
      forms = [after];
      return HttpResponse.json({ data: forms[0] });
    }),
    http.put("*/api/lead-forms/:id/key", async ({ request }) => {
      sent.push(await request.json());
      forms = [{ ...forms[0], key: "0193e0a0-0000-7000-8000-0000000000f9", version: 3 }];
      return HttpResponse.json({ data: forms[0] });
    }),
  );
});

const open = () => renderSignedIn(<LeadFormsPage />, ["workspace:write"]);
const button = (name: string) => screen.findByRole("button", { name });
const openMore = async (name: string) => {
  const more = await button(`Mais ações ${name}`);
  if (more.getAttribute("aria-expanded") === "false") await userEvent.click(more);
};
const code = () => screen.findByRole<HTMLTextAreaElement>("textbox", { name: "Código do formulário" });

it("creates a form with the suggested consent and opens its code", async () => {
  forms = [];
  open();
  expect(await screen.findByText("Nenhum formulário ainda")).toBeInTheDocument();
  await userEvent.click(await button("Novo formulário"));
  const dialog = within(await screen.findByRole("dialog", { name: "Novo formulário" }));
  expect(dialog.getByLabelText("Texto de autorização")).toHaveValue(suggestedConsent);
  await userEvent.type(dialog.getByLabelText("Nome"), "Vendas");
  await userEvent.click(dialog.getByRole("radio", { name: "Quero vender" }));
  const sites = dialog.getByLabelText("Endereços do site", { selector: "input" });
  await userEvent.type(sites, "www.exemplo.com.br{Enter}");
  expect(await dialog.findByText("Use um endereço que comece com https://")).toBeInTheDocument();
  await userEvent.clear(sites);
  await userEvent.type(sites, "https://exemplo.com.br/contato{Enter}");
  expect(await dialog.findByRole("button", { name: "Remover https://exemplo.com.br" })).toBeInTheDocument();
  await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
  expect(await dialog.findByText("Troque [seu nome ou imobiliária] e [seu contato] pelos seus dados.")).toBeInTheDocument();
  await userEvent.clear(dialog.getByLabelText("Texto de autorização"));
  await userEvent.type(dialog.getByLabelText("Texto de autorização"), "Autorizo a Imobiliária Exemplo.");
  await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByRole("dialog", { name: "Código de Vendas" })).toBeInTheDocument();
  expect(screen.getByText("Formulário criado. Agora copie o código e cole no seu site.")).toHaveFocus();
  expect((await code()).value).toContain("Imóvel que quer vender");
  expect(sent).toEqual([
    { name: "Vendas", intent: "sell", sites: ["https://exemplo.com.br"], consent_text: "Autorizo a Imobiliária Exemplo.", policy_url: null },
  ]);
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.getByRole("heading", { name: "Seus formulários" })).toHaveFocus());
});

it("shows the new code only when the text or the intent changes", async () => {
  open();
  await userEvent.click(await button("Editar Página inicial"));
  await userEvent.type(await screen.findByLabelText("Nome"), " nova{Enter}");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await waitFor(async () => expect(await button("Editar Página inicial nova")).toHaveFocus());
  await userEvent.click(await button("Editar Página inicial nova"));
  await userEvent.type(await screen.findByLabelText("Texto de autorização"), " Sempre.");
  await userEvent.click(await button("Salvar"));
  expect(
    await screen.findByText(
      "O código do site mudou. Copie e cole de novo. Enquanto isso, o formulário antigo continua funcionando.",
    ),
  ).toBeInTheDocument();
  expect((await code()).value).toContain("Autorizo o contato. Sempre.");
  expect(sent).toMatchObject([{ version: 2 }, { version: 3 }]);
});

it.each([
  ["buy", "Quero vender", "vender"],
  ["sell", "Quero comprar", "comprar"],
] as const)("warns that the old code already follows the new intent, from %s", async (intent, option, verb) => {
  forms = [{ ...site, intent }];
  open();
  await userEvent.click(await button("Editar Página inicial"));
  await userEvent.click(await screen.findByRole("radio", { name: option }));
  await userEvent.click(await button("Salvar"));
  expect(
    await screen.findByText(
      `A partir de agora, quem enviar entra como quem quer ${verb}, mesmo pelo código antigo. Copie e cole o novo agora.`,
    ),
  ).toHaveFocus();
});

it("asks for the address of the policy and shows the new code with it", async () => {
  open();
  await userEvent.click(await button("Editar Página inicial"));
  const policy = await screen.findByLabelText("Link da sua política de privacidade (opcional)");
  expect(policy).toHaveAccessibleDescription("Aparece no formulário, para quem for preencher.");
  await userEvent.type(policy, "http://exemplo.com.br{Enter}");
  expect(await screen.findByText("Use um endereço que comece com https://.")).toBeInTheDocument();
  await userEvent.clear(policy);
  await userEvent.type(policy, "https://exemplo.com.br/privacidade{Enter}");
  expect(await screen.findByText(/^O código do site mudou\. Copie e cole de novo\./)).toHaveFocus();
  expect((await code()).value).toContain('href="https://exemplo.com.br/privacidade"');
  expect(sent).toMatchObject([{ policy_url: "https://exemplo.com.br/privacidade" }]);
});

it("suggests the text of today and only changes it when asked", async () => {
  open();
  await userEvent.click(await button("Editar Página inicial"));
  const consent = await screen.findByLabelText("Texto de autorização");
  const see = await button("Texto sugerido");
  expect(see).toHaveAttribute("aria-expanded", "false");
  await userEvent.click(see);
  expect(see).toHaveAttribute("aria-expanded", "true");
  expect(consent).toHaveValue("Autorizo o contato.");
  await userEvent.click(await button("Usar este texto"));
  expect(consent).toHaveValue(suggestedConsent);
  expect(consent).toHaveFocus();
  expect(screen.queryByRole("button", { name: "Texto sugerido" })).not.toBeInTheDocument();
});

const addNotice = async () => {
  await userEvent.click(await button("Incluir o aviso de privacidade Página inicial"));
  const dialog = await screen.findByRole("alertdialog", { name: "Incluir o aviso no formulário?" });
  await userEvent.click(within(dialog).getByRole("button", { name: "Incluir aviso" }));
};

it.each(["the list", "the code"])("gives the notice to an old form only when asked, from %s", async (place) => {
  forms = [{ ...site, notice: null, is_notice_current: false }];
  open();
  if (place === "the code") {
    await userEvent.click(await button("Ver código Página inicial"));
    expect((await code()).value).not.toContain("Como o Imobflix trata os dados");
  }
  await addNotice();
  await waitFor(() => expect(screen.getByText(/^O código do site mudou\. Copie e cole de novo\./)).toHaveFocus());
  expect((await code()).value).toContain(notice);
  expect(sent).toEqual([{ update_notice: true, version: 2 }]);
  await userEvent.keyboard("{Escape}");
  await waitFor(async () => expect(await button("Ver código Página inicial")).toHaveFocus());
  expect(screen.queryByRole("button", { name: /^Incluir o aviso/ })).not.toBeInTheDocument();
});

it("still says that the old code stopped after a new key and then the notice", async () => {
  forms = [{ ...site, notice: null, is_notice_current: false }];
  open();
  await openMore("Página inicial");
  await userEvent.click(await button("Trocar chave Página inicial"));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Trocar chave" }));
  const stopped = /^A chave foi trocada e o código antigo parou de funcionar\./;
  await waitFor(() => expect(screen.getByText(stopped)).toHaveFocus());
  await addNotice();
  await waitFor(async () => expect((await code()).value).toContain(notice));
  await waitFor(() => expect(screen.getByText(stopped)).toHaveFocus());
  expect(screen.queryByText(/continua funcionando/)).not.toBeInTheDocument();
});

it("shows the current code after a conflict, and then adds the notice to it", async () => {
  const error = vi.spyOn(toast, "error");
  forms = [{ ...site, notice: null, is_notice_current: false }];
  open();
  await userEvent.click(await button("Ver código Página inicial"));
  await code();
  server.use(
    http.patch("*/api/lead-forms/:id", () => refuse(409, "conflict"), { once: true }),
  );
  forms = [{ ...forms[0], consent_text: "Outro texto.", consent_version: 5, version: 7 }];
  await addNotice();
  await waitFor(async () => expect((await code()).value).toContain("Outro texto."));
  expect(error).toHaveBeenCalledWith(expect.stringMatching(/^Estes dados foram alterados em outro lugar\./));
  await waitFor(() => expect(screen.getByText(/^O código do site mudou\./)).toHaveFocus());
  await addNotice();
  await waitFor(async () => expect((await code()).value).toContain(notice));
  expect(sent).toEqual([{ update_notice: true, version: 7 }]);
});

it("closes the code of a form that is gone", async () => {
  const error = vi.spyOn(toast, "error");
  forms = [{ ...site, notice: null, is_notice_current: false }];
  open();
  await userEvent.click(await button("Ver código Página inicial"));
  await code();
  server.use(http.patch("*/api/lead-forms/:id", () => refuse(404, "not_found")));
  forms = [];
  await addNotice();
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(error).toHaveBeenCalledWith("Não encontramos este formulário na lista atual.");
  await waitFor(() => expect(screen.getByRole("heading", { name: "Seus formulários" })).toHaveFocus());
});

it("keeps the form as it was when the notice is not saved", async () => {
  const error = vi.spyOn(toast, "error");
  forms = [{ ...site, notice: null, is_notice_current: false }];
  server.use(http.patch("*/api/lead-forms/:id", () => refuse(500, "error")));
  open();
  await addNotice();
  await waitFor(() => expect(error).toHaveBeenCalledWith(expect.stringMatching(/^Não deu para confirmar se o aviso foi incluído\./), expect.anything()));
  expect(await button("Incluir o aviso de privacidade Página inicial")).toBeInTheDocument();
});

it("says that a site still sends an old code, and opens the new one", async () => {
  forms = [{ ...site, has_old_code: true }];
  open();
  const warning = await screen.findByText(
    "Nos últimos 30 dias, podem ter chegado envios de um código antigo. Copie e cole o novo no seu site. O formulário continua recebendo.",
  );
  await userEvent.click(within(warning.parentElement!).getByRole("button", { name: "Ver código Página inicial" }));
  expect((await code()).value).toContain('data-version="1"');
});

it("shows the current key even when someone else changed it", async () => {
  open();
  const show = await button("Ver código Página inicial");
  forms = [{ ...site, key: "0193e0a0-0000-7000-8000-0000000000fa", version: 3 }];
  await userEvent.click(show);
  expect((await code()).value).toContain("0000000000fa");
});

it("reads the list again when the answer of a new key is lost", async () => {
  server.use(
    http.put("*/api/lead-forms/:id/key", () => {
      forms = [{ ...site, name: "Nome atual", version: 3 }];
      return HttpResponse.error();
    }),
  );
  open();
  await openMore("Página inicial");
  await userEvent.click(await button("Trocar chave Página inicial"));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Trocar chave" }));
  expect(await screen.findByRole("heading", { name: "Nome atual" })).toBeInTheDocument();
});

const changeKey = async () => {
  await openMore("Página inicial");
  await userEvent.click(await button("Trocar chave Página inicial"));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Trocar chave" }));
};

it("opens the code of now when the answer of a new key is lost and the key is another", async () => {
  const error = vi.spyOn(toast, "error");
  const keys = vi.fn();
  server.use(
    http.put("*/api/lead-forms/:id/key", () => {
      keys();
      forms = [{ ...site, key: "0193e0a0-0000-7000-8000-0000000000fa", version: 3 }];
      return HttpResponse.error();
    }),
  );
  open();
  await changeKey();
  expect(await screen.findByText("A chave deste formulário mudou. Cole o código novo no seu site: o antigo parou de funcionar.")).toBeInTheDocument();
  expect((await code()).value).toContain("0000000000fa");
  expect(error).not.toHaveBeenCalled();
  expect(keys).toHaveBeenCalledTimes(1);
});

it.each([
  ["the key is the same", false, /^Não deu para confirmar se a chave de Página inicial foi trocada\. No momento, ela é a mesma\./],
  ["nothing can be read", true, /foi trocada\. Se foi, o código do seu site parou de funcionar\./],
])("says that nobody knows when the answer of a new key is lost and %s", async (_, isDown, text) => {
  const error = vi.spyOn(toast, "error");
  const keys = vi.fn();
  open();
  await openMore("Página inicial");
  server.use(
    http.put("*/api/lead-forms/:id/key", () => {
      keys();
      return refuse(500, "error");
    }),
  );
  if (isDown) server.use(http.get("*/api/lead-forms", () => refuse(500, "error")));
  await changeKey();
  await waitFor(() => expect(error).toHaveBeenCalledWith(expect.stringMatching(text), expect.objectContaining({ duration: Infinity })));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(keys).toHaveBeenCalledTimes(1);
});

it.each([true, false])("reads a form again when the answer of turning it off is lost, done: %s", async (isDone) => {
  const error = vi.spyOn(toast, "error");
  const success = vi.spyOn(toast, "success");
  server.use(
    http.patch("*/api/lead-forms/:id", () => {
      if (isDone) forms = [{ ...site, is_active: false, version: 3 }];
      return HttpResponse.error();
    }),
  );
  open();
  await openMore("Página inicial");
  await userEvent.click(await button("Desligar Página inicial"));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desligar" }));
  if (isDone) await waitFor(() => expect(success).toHaveBeenCalledWith("Formulário desligado."));
  else {
    const text = /^Não deu para confirmar se o formulário foi desligado\./;
    await waitFor(() => expect(error).toHaveBeenCalledWith(expect.stringMatching(text), expect.anything()));
    expect(success).not.toHaveBeenCalled();
  }
});

it("opens the new code when the answer of adding the notice is lost and it was added", async () => {
  forms = [{ ...site, notice: null, is_notice_current: false }];
  server.use(
    http.patch("*/api/lead-forms/:id", () => {
      forms = [{ ...site, consent_version: 2, version: 3 }];
      return HttpResponse.error();
    }),
  );
  open();
  await addNotice();
  expect((await code()).value).toContain(notice);
});

it("shows no code and closes the editor when the form left the list", async () => {
  const error = vi.spyOn(toast, "error");
  server.use(http.patch("*/api/lead-forms/:id", () => refuse(409, "conflict")));
  open();
  await userEvent.click(await button("Editar Página inicial"));
  await userEvent.type(await screen.findByLabelText("Nome"), "x{Enter}");
  const again = await button("Recarregar");
  forms = [{ ...site, id: "outro", name: "Outro" }];
  await userEvent.click(again);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(error).toHaveBeenCalledWith("Não encontramos este formulário na lista atual.");
  const show = await button("Ver código Outro");
  forms = [];
  await userEvent.click(show);
  await waitFor(() => expect(error).toHaveBeenCalledTimes(2));
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("does not say that a form that is off keeps working", async () => {
  forms = [{ ...site, is_active: false }];
  open();
  await userEvent.click(await button("Editar Página inicial"));
  await userEvent.type(await screen.findByLabelText("Texto de autorização"), " Obrigado.");
  await userEvent.click(await button("Salvar"));
  expect(
    await screen.findByText(
      "O código do site mudou. Copie e cole de novo. O formulário está desligado: ligue para voltar a receber.",
    ),
  ).toHaveFocus();
});

it("warns about the new intent before a form that is off is turned on", async () => {
  forms = [{ ...site, is_active: false }];
  open();
  await userEvent.click(await button("Editar Página inicial"));
  await userEvent.click(await screen.findByRole("radio", { name: "Quero vender" }));
  await userEvent.click(await button("Salvar"));
  expect(
    await screen.findByText(
      "O formulário está desligado. Quando você ligar, quem enviar entra como quem quer vender, mesmo pelo código antigo. Copie e cole o novo antes de ligar.",
    ),
  ).toHaveFocus();
});

const gate = () => {
  let release = () => {};
  const opened = new Promise<void>((resolve) => (release = resolve));
  return { opened, release };
};
const typeNewForm = async () => {
  await userEvent.click(await button("Novo formulário"));
  await userEvent.type(await screen.findByLabelText("Nome"), "Digitado");
};
const expectTyped = () => {
  expect(screen.getByRole("dialog", { name: "Novo formulário" })).toBeInTheDocument();
  expect(screen.getByLabelText("Nome")).toHaveValue("Digitado");
};

it("keeps what is being typed when the code asked before arrives late", async () => {
  open();
  const show = await button("Ver código Página inicial");
  const { opened, release } = gate();
  let answered = false;
  server.use(
    http.get("*/api/lead-forms", async () => {
      await opened;
      answered = true;
      return HttpResponse.json({ data: forms, meta: { page: 1, per_page: 20, total: 1 } });
    }),
  );
  await userEvent.click(show);
  await typeNewForm();
  release();
  await waitFor(() => expect(answered).toBe(true));
  await waitFor(() => expect(show).toHaveAttribute("aria-disabled", "false"));
  expectTyped();
});

it("does not cover the confirmation of another form when the code asked before arrives late", async () => {
  forms = [site, { ...site, id: "outro", name: "Vendas" }];
  open();
  const show = await button("Ver código Página inicial");
  const { opened, release } = gate();
  server.use(
    http.get("*/api/lead-forms", async () => {
      await opened;
      return HttpResponse.json({ data: forms, meta: { page: 1, per_page: 20, total: 2 } });
    }),
  );
  await userEvent.click(show);
  await openMore("Vendas");
  await userEvent.click(await button("Trocar chave Vendas"));
  const confirmation = await screen.findByRole("alertdialog");
  release();
  await waitFor(() => expect(show).toHaveAttribute("aria-disabled", "false"));
  expect(screen.queryByText("Código de Página inicial")).not.toBeInTheDocument();
  expect(confirmation).toBeInTheDocument();
});

it("keeps what is being typed and warns when a new key arrives late", async () => {
  const warning = vi.spyOn(toast, "warning");
  const { opened, release } = gate();
  server.use(
    http.put("*/api/lead-forms/:id/key", async () => {
      await opened;
      return HttpResponse.json({ data: { ...site, version: 3 } });
    }),
  );
  open();
  await openMore("Página inicial");
  await userEvent.click(await button("Trocar chave Página inicial"));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Trocar chave" }));
  await typeNewForm();
  release();
  await waitFor(() =>
    expect(warning).toHaveBeenCalledWith(
      'A chave de Página inicial foi trocada e o código antigo parou de funcionar. Abra "Ver código" e cole o novo no seu site.',
      expect.anything(),
    ),
  );
  expectTyped();
});

it("keeps what is being typed when a save left behind arrives late", async () => {
  const success = vi.spyOn(toast, "success");
  const { opened, release } = gate();
  server.use(
    http.patch("*/api/lead-forms/:id", async () => {
      await opened;
      return HttpResponse.json({ data: { ...site, intent: "sell", version: 3 } });
    }),
  );
  open();
  await userEvent.click(await button("Editar Página inicial"));
  await userEvent.click(await screen.findByRole("radio", { name: "Quero vender" }));
  await userEvent.click(await button("Salvar"));
  await userEvent.keyboard("{Escape}");
  await userEvent.click(await button("Descartar"));
  await typeNewForm();
  release();
  await waitFor(() => expect(success).toHaveBeenCalled());
  expectTyped();
});

it("says that it failed after being discarded", async () => {
  const { release, fail } = heldRequest();
  server.use(http.patch("*/api/lead-forms/:id", fail));
  open();
  await userEvent.click(await button("Editar Página inicial"));
  await userEvent.click(await screen.findByRole("radio", { name: "Quero vender" }));
  await expectFailureAfterDiscarding(screen.getByRole("dialog"), { title: "Editar formulário", release });
});

it("offers the current version after a conflict", async () => {
  server.use(http.patch("*/api/lead-forms/:id", () => refuse(409, "conflict"), { once: true }));
  open();
  await userEvent.click(await button("Editar Página inicial"));
  await userEvent.type(await screen.findByLabelText("Nome"), " minha{Enter}");
  forms = [{ ...site, version: 7, name: "Nome de outra pessoa" }];
  await userEvent.click(await button("Recarregar"));
  await waitFor(() => expect(screen.getByLabelText("Nome")).toHaveValue("Nome de outra pessoa"));
  await userEvent.type(screen.getByLabelText("Nome"), "!{Enter}");
  await waitFor(() => expect(sent).toMatchObject([{ version: 7, name: "Nome de outra pessoa!" }]));
});

it("turns a form off and on, keeping the focus", async () => {
  drawFramesEarly();
  open();
  await openMore("Página inicial");
  await userEvent.click(await button("Desligar Página inicial"));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desligar" }));
  expect(await screen.findByText("Desligado")).toBeInTheDocument();
  await waitFor(async () => expect(await button("Ligar Página inicial")).toHaveFocus());
  await userEvent.click(await button("Ligar Página inicial"));
  expect(await screen.findByText("Ativo")).toBeInTheDocument();
  expect(sent).toEqual([
    { is_active: false, version: 2 },
    { is_active: true, version: 3 },
  ]);
});

it("keeps what stops the site from sending behind one more tap, and lands on it after turning on", async () => {
  forms = [{ ...site, is_active: false }];
  open();
  await button("Ligar Página inicial");
  expect(screen.queryByRole("button", { name: /^(Desligar|Trocar chave)/ })).not.toBeInTheDocument();
  await userEvent.click(await button("Ligar Página inicial"));
  expect(await screen.findByText("Ativo")).toBeInTheDocument();
  await waitFor(async () => expect(await button("Mais ações Página inicial")).toHaveFocus());
  await userEvent.keyboard("{Enter}");
  expect(await button("Desligar Página inicial")).toBeVisible();
  expect(await button("Trocar chave Página inicial")).toBeVisible();
});

it("leaves the focus where the person went while the form was turned off", async () => {
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  server.use(http.patch("*/api/lead-forms/:id", () => held.then(() => undefined)));
  open();
  await openMore("Página inicial");
  await userEvent.click(await button("Desligar Página inicial"));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desligar" }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  const edit = await button("Editar Página inicial");
  act(() => edit.focus());
  release();
  expect(await screen.findByText("Desligado")).toBeInTheDocument();
  await button("Ligar Página inicial");
  expect(edit).toHaveFocus();
});

it("keeps the focus on the switch when someone else had already turned the form off", async () => {
  server.use(
    http.patch("*/api/lead-forms/:id", () => {
      forms = [{ ...site, is_active: false, version: 3 }];
      return refuse(409, "conflict");
    }),
  );
  open();
  await openMore("Página inicial");
  await userEvent.click(await button("Desligar Página inicial"));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desligar" }));
  await waitFor(async () => expect(await button("Ligar Página inicial")).toHaveFocus());
});

it("goes to the title when someone else had already removed the form", async () => {
  server.use(
    http.patch("*/api/lead-forms/:id", () => {
      forms = [];
      return refuse(404, "not_found");
    }),
  );
  open();
  await openMore("Página inicial");
  await userEvent.click(await button("Desligar Página inicial"));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desligar" }));
  expect(await screen.findByText("Nenhum formulário ainda")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("heading", { name: "Seus formulários" })).toHaveFocus());
});

it("changes the key and opens the new code", async () => {
  open();
  await openMore("Página inicial");
  await userEvent.click(await button("Trocar chave Página inicial"));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Trocar chave" }));
  expect(await screen.findByText(/^A chave foi trocada/)).toBeInTheDocument();
  expect((await code()).value).toContain("0000000000f9");
  expect(sent).toEqual([{ version: 2 }]);
});

it("copies the code, and says what to do when it cannot", async () => {
  const user = userEvent.setup();
  open();
  await user.click(await button("Ver código Página inicial"));
  const field = await code();
  await user.click(await button("Copiar código"));
  expect(await button("Copiado")).toBeInTheDocument();
  expect(await navigator.clipboard.readText()).toBe(field.value);
  await user.click(field);
  expect(field.selectionEnd).toBe(field.value.length);
  vi.spyOn(navigator.clipboard, "writeText").mockRejectedValueOnce(new Error("denied"));
  await user.click(await button("Copiado"));
  expect(await screen.findByText("Não foi possível copiar. Selecione o texto e copie.")).toBeInTheDocument();
});

it("shows errors of the API where they belong", async () => {
  const error = vi.spyOn(toast, "error");
  server.use(
    http.patch("*/api/lead-forms/:id", () => refuse(422, "validation_error", "Endereço recusado.", "sites"), { once: true }),
  );
  open();
  await userEvent.click(await button("Editar Página inicial"));
  await userEvent.type(await screen.findByLabelText("Nome"), "x{Enter}");
  expect(await screen.findByText("Endereço recusado.")).toBeInTheDocument();
  await userEvent.click(await button("Cancelar"));
  await userEvent.click(await button("Descartar"));
  server.use(http.put("*/api/lead-forms/:id/key", () => refuse(409, "conflict")));
  await openMore("Página inicial");
  await userEvent.click(await button("Trocar chave Página inicial"));
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Trocar chave" }));
  await waitFor(() =>
    expect(error).toHaveBeenCalledWith("Estes dados foram alterados em outro lugar. A lista já mostra a versão atual."),
  );
});

it("fails with a way to try again, and is closed to who cannot manage", async () => {
  server.use(http.get("*/api/lead-forms", () => refuse(404, "not_found"), { once: true }));
  const { unmount } = open();
  expect(await screen.findByText("Não foi possível carregar seus formulários.")).toBeInTheDocument();
  await userEvent.click(await button("Tentar novamente"));
  expect(await screen.findByRole("heading", { name: "Página inicial" })).toBeInTheDocument();
  unmount();
  renderSignedIn(<LeadFormsPage />, ["customer:read", "customer:write"]);
  expect(screen.getByText("Você não tem permissão para ver esta página.")).toBeInTheDocument();
});

it.each([
  ["was saved", true],
  ["was not saved", false],
])("asks to check the list when the answer of a new form was lost and it %s", async (_what, isSaved) => {
  server.use(
    http.post("*/api/lead-forms", async ({ request }) => {
      const body = (await request.json()) as Schemas["CreateLeadFormBody"];
      if (isSaved) forms = [{ ...site, ...body, id: "novo", version: 1 }, ...forms];
      return HttpResponse.error();
    }),
  );
  open();
  await typeNewForm();
  const sites = screen.getByLabelText("Endereços do site", { selector: "input" });
  await userEvent.type(sites, "https://exemplo.com.br{Enter}");
  await userEvent.clear(screen.getByLabelText("Texto de autorização"));
  await userEvent.type(screen.getByLabelText("Texto de autorização"), "Autorizo.");
  await userEvent.click(await button("Salvar"));
  const unsure = "Não deu para confirmar se o formulário foi salvo. Verifique sua conexão e confira a lista antes de repetir.";
  expect(await screen.findByText(unsure)).toBeInTheDocument();
  expectTyped();
  await userEvent.click(await button("Cancelar"));
  await userEvent.click(await button("Descartar"));
  if (isSaved) expect(await button("Editar Digitado")).toBeInTheDocument();
  else {
    expect(await button("Editar Página inicial")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Editar Digitado" })).not.toBeInTheDocument();
  }
});
