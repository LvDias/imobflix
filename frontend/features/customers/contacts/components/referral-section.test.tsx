import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import type { components } from "@/lib/api/schema";
import type { MadeReferral, Referral } from "../api/use-referral";
import { ContactPage } from "./contact-page";
import { bia, list, refuse, serveRecord, summary } from "./test-support";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn() }) }));

const caio = { id: "0193e0a0-0000-7000-8000-0000000000b7", name: "Caio Teste" };
const duda = { id: "0193e0a0-0000-7000-8000-0000000000b8", name: "Duda Exemplo" };
const recorded: Referral = {
  version: 4,
  state: "in_progress",
  referrer: caio,
  note: "Vizinho dela.",
  invalid_reason: null,
  recorded_at: "2026-12-10T13:30:00Z",
  recorded_by: "Ana Exemplo",
  registered_on: null,
  is_old: false,
};
const onlyForYou = "Só para o seu controle. O Imobflix não avisa quem indicou e não calcula pagamento.";

let referral: components["schemas"]["ReferralDto"] | null;
let made: { rows: Omit<MadeReferral, "id">[]; succeeded: number; total?: number };
let sent: [string, unknown][];
let created: unknown[];

const answer = async ({ request }: { request: Request }) => {
  sent.push([`${request.method} ${new URL(request.url).pathname.split("/").slice(4).join("/")}`, await request.json()]);
  return new HttpResponse(null, { status: 204 });
};

function open(has_referrals = true, readsProperties = false) {
  serveRecord(() => ({ ...bia, has_referrals }));
  openRowsWhenShown();
  return renderSignedIn(
    <>
      <ContactPage id={bia.id} />
      <Toaster />
    </>,
    ["customer:read", "customer:write", "customer:document", ...(readsProperties ? ["property:read"] : [])],
    "individual",
    readsProperties,
  );
}

const block = async (name = "Indicado por") => within(await screen.findByRole("region", { name }));
const press = async (name: string) => userEvent.click(await (await block()).findByRole("button", { name }));
const sheet = async (name: string) => within(await screen.findByRole("dialog", { name }));

async function pick(form: ReturnType<typeof within>, name: string) {
  await userEvent.type(form.getByRole("searchbox"), name);
  await userEvent.click(await form.findByRole("button", { name: new RegExp(name) }));
}

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  referral = { details: recorded };
  made = { rows: [], succeeded: 0 };
  sent = [];
  created = [];
  server.use(
    http.get("*/api/contacts", ({ request }) => {
      const text = new URL(request.url).searchParams.get("text") ?? "";
      return list(
        [bia, caio, duda].filter(({ name }) => name.includes(text)).map(({ id, name }) => summary(id, name)),
      );
    }),
    http.get("*/api/contacts/:id/referral", () => HttpResponse.json({ data: referral })),
    http.get("*/api/contacts/:id/referrals-made", () =>
      HttpResponse.json({
        data: made.rows,
        succeeded: made.succeeded,
        meta: { page: 1, per_page: 20, total: made.total ?? made.rows.length },
      }),
    ),
    http.put("*/api/contacts/:id/referral", answer),
    http.post("*/api/contacts/:id/referral/remove", answer),
    http.put("*/api/contacts/:id/referral/validity", answer),
    http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })),
    http.post("*/api/contacts", async ({ request }) => {
      created.push(await request.json());
      return HttpResponse.json({ data: { ...bia, id: duda.id, name: duda.name } }, { status: 201 });
    }),
  );
});

it("shows and asks nothing while the referrals are off", async () => {
  const asked = vi.fn();
  server.use(
    http.get("*/api/contacts/:id/referral", () => void asked()),
    http.get("*/api/contacts/:id/referrals-made", () => void asked()),
  );
  open(false);
  await screen.findByRole("region", { name: "Perfil e origem" });
  expect(screen.queryByRole("region", { name: "Indicado por" })).not.toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Indicações feitas" })).not.toBeInTheDocument();
  expect(within(screen.getByLabelText("Ir para")).queryByRole("option", { name: /ndica/ })).not.toBeInTheDocument();
  expect(asked).not.toHaveBeenCalled();
});

describe("Indicado por", () => {
  it("shows who referred, when, by whom, the state and the note", async () => {
    open();
    const shown = await block();
    expect(await shown.findByRole("link", { name: "Caio Teste" })).toHaveAttribute("href", `/clientes/${caio.id}`);
    expect(shown.getByText("Em andamento")).toBeInTheDocument();
    expect(shown.getByText("Vizinho dela.")).toBeInTheDocument();
    expect(shown.getByText(/^Registrada em/)).toHaveTextContent("Registrada em 10/12/2026, às 10:30, por Ana Exemplo.");
    expect(shown.getAllByText(onlyForYou)).toHaveLength(1);
    expect(shown.queryByText(/já estava cadastrado|12 meses/)).not.toBeInTheDocument();
    expect(within(screen.getByLabelText("Ir para")).getByRole("option", { name: "Indicado por" })).toBeInTheDocument();
  });

  it.each([
    ["received", "Recebida"],
    ["succeeded", "Deu certo"],
    ["not_advanced", "Não avançou"],
    ["invalid", "Não válida"],
  ] as const)("names the state %s", async (state, text) => {
    referral = { details: { ...recorded, state } };
    open();
    expect(await (await block()).findByText(text)).toBeInTheDocument();
  });

  it("says that the customer was already registered, and that the referral is old", async () => {
    referral = { details: { ...recorded, registered_on: "2026-11-02", is_old: true } };
    open();
    const shown = await block();
    expect(await shown.findByText("Este cliente já estava cadastrado em 02/11/2026.")).toBeInTheDocument();
    expect(shown.getByText("Indicação de mais de 12 meses. Confira se ainda vale.")).toBeInTheDocument();
  });

  it("tells who does not see the referrer only that there is one, with nothing to change", async () => {
    referral = { details: null };
    open();
    const shown = await block();
    expect(await shown.findByText("Indicação registrada", { selector: "p" })).toBeInTheDocument();
    // Only the button that opens and closes the row.
    expect(shown.getAllByRole("button")).toHaveLength(1);
    expect(shown.queryByText("Caio Teste")).not.toBeInTheDocument();
  });

  it("offers only another person when the record of the referrer does not open", async () => {
    referral = { details: { ...recorded, referrer: { id: null, name: "Cliente removido" } } };
    open();
    const shown = await block();
    expect(await shown.findByText("Cliente removido")).toBeInTheDocument();
    expect(shown.queryByRole("link", { name: "Cliente removido" })).not.toBeInTheDocument();
    await press("Trocar quem indicou");
    expect((await sheet("Indicado por")).getByRole("searchbox")).toBeInTheDocument();
  });

  it("registers an existing customer, never the customer of the page", async () => {
    referral = null;
    open();
    await press("Registrar quem indicou");
    const form = await sheet("Indicado por");
    await userEvent.type(form.getByRole("searchbox"), "Bia");
    expect(await form.findByText(/É este cliente/)).toBeInTheDocument();
    expect(form.queryByRole("button", { name: /Bia Inventada/ })).not.toBeInTheDocument();
    await userEvent.click(form.getByRole("button", { name: "Salvar" }));
    expect(await form.findByText("Escolha um cliente ou cadastre um novo.")).toBeInTheDocument();
    await userEvent.clear(form.getByRole("searchbox"));
    await pick(form, "Caio");
    await waitFor(() => expect(form.getByLabelText("Observação (opcional)")).toHaveFocus());
    await userEvent.keyboard("Vizinho dela.");
    expect(form.queryByLabelText("Motivo da troca")).not.toBeInTheDocument();
    referral = { details: recorded };
    await userEvent.click(form.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Indicação salva.")).toBeInTheDocument();
    expect(sent).toEqual([["PUT referral", { referrer_id: caio.id, note: "Vizinho dela.", reason: null }]]);
    expect(await (await block()).findByRole("link", { name: "Caio Teste" })).toBeInTheDocument();
  });

  it("registers a new customer once, also when the referral fails after it", async () => {
    referral = null;
    let fails = true;
    server.use(
      http.put("*/api/contacts/:id/referral", (info) => {
        if (!fails) return answer(info);
        fails = false;
        return refuse(500);
      }),
    );
    open();
    await press("Registrar quem indicou");
    const form = await sheet("Indicado por");
    await userEvent.type(form.getByRole("searchbox"), "Duda Nova");
    await userEvent.click(form.getByRole("button", { name: "Cadastrar novo cliente" }));
    expect(form.getByLabelText("Nome")).toHaveValue("Duda Nova");
    await userEvent.type(form.getByLabelText("WhatsApp"), "62988887777");
    await userEvent.click(form.getByRole("button", { name: "Salvar" }));
    expect(
      await form.findByText("Este cadastro já está em Clientes. Falta salvar a indicação."),
    ).toBeInTheDocument();
    await waitFor(() => expect(form.getByRole("button", { name: "Salvar" })).toBeEnabled());
    await userEvent.click(form.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Indicação salva.")).toBeInTheDocument();
    expect(created).toEqual([expect.objectContaining({ name: "Duda Nova", whatsapp: "+5562988887777" })]);
    expect(sent).toEqual([["PUT referral", { referrer_id: duda.id, note: null, reason: null }]]);
  });

  it("changes only the note without a reason, and the referrer only with one", async () => {
    open();
    await press("Editar indicação");
    const form = await sheet("Indicado por");
    expect(form.getByRole("button", { name: "Salvar" })).toBeInTheDocument();
    await userEvent.click(form.getByRole("button", { name: "Trocar quem indicou" }));
    await pick(form, "Duda");
    expect(form.getByText(/^Hoje quem indicou é Caio Teste\./)).toBeInTheDocument();
    const change = form.getAllByRole("button", { name: "Trocar quem indicou" }).at(-1)!;
    await userEvent.click(change);
    expect(await form.findByText("Conte o motivo da troca.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(form.getByLabelText("Motivo da troca"), "Era outra pessoa.");
    await userEvent.click(change);
    expect(await screen.findByText("Indicação salva.")).toBeInTheDocument();
    expect(sent).toEqual([
      ["PUT referral", { referrer_id: duda.id, note: "Vizinho dela.", version: 4, reason: "Era outra pessoa." }],
    ]);
  });

  it("removes with a reason", async () => {
    open();
    await press("Remover indicação");
    const form = await sheet("Remover indicação");
    const remove = form.getByRole("button", { name: "Remover indicação" });
    await userEvent.click(remove);
    expect(await form.findByText("Conte o motivo.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(form.getByLabelText("Motivo"), "Registrada por engano.");
    referral = null;
    await userEvent.click(remove);
    expect(await screen.findByText("Indicação removida.")).toBeInTheDocument();
    expect(sent).toEqual([["POST referral/remove", { version: 4, reason: "Registrada por engano." }]]);
    expect(await (await block()).findByRole("button", { name: "Registrar quem indicou" })).toBeInTheDocument();
  });

  it("marks as not valid with a reason, and takes it back without one", async () => {
    open();
    await press("Marcar como não válida");
    const form = await sheet("Marcar como não válida");
    await userEvent.type(form.getByLabelText("Motivo"), "Já era cliente.");
    referral = { details: { ...recorded, version: 5, state: "invalid", invalid_reason: "Já era cliente." } };
    await userEvent.click(form.getByRole("button", { name: "Marcar como não válida" }));
    expect(await (await block()).findByText("Já era cliente.")).toBeInTheDocument();
    await press("Voltar a valer");
    await userEvent.click((await sheet("Voltar a valer")).getByRole("button", { name: "Voltar a valer" }));
    expect(await screen.findByText("A indicação voltou a valer.")).toBeInTheDocument();
    expect(sent).toEqual([
      ["PUT referral/validity", { version: 4, is_valid: false, reason: "Já era cliente." }],
      ["PUT referral/validity", { version: 5, is_valid: true, reason: null }],
    ]);
  });

  it("shows the referral of now after someone else changed it, before another try", async () => {
    server.use(http.put("*/api/contacts/:id/referral", () => refuse(409, "Mudou", null, "conflict"), { once: true }));
    open();
    await press("Editar indicação");
    const form = await sheet("Indicado por");
    await userEvent.type(form.getByLabelText("Observação (opcional)"), " Editado.");
    referral = { details: { ...recorded, version: 9, note: "De outra pessoa." } };
    await userEvent.click(form.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await form.findByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(form.getByLabelText("Observação (opcional)")).toHaveValue("De outra pessoa."));
    await userEvent.click(form.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent).toEqual([["PUT referral", expect.objectContaining({ version: 9 })]]));
  });

  it("puts the refusal of the referrer next to the person", async () => {
    server.use(http.put("*/api/contacts/:id/referral", () => refuse(422, "Escolha outro cliente.", "referrer_id")));
    open();
    await press("Editar indicação");
    const form = await sheet("Indicado por");
    await userEvent.click(form.getByRole("button", { name: "Salvar" }));
    expect(await form.findByText("Escolha outro cliente.")).toBeInTheDocument();
  });
});

describe("Indicações feitas", () => {
  it("counts them and lists each with the date and the state", async () => {
    made = {
      rows: [
        { contact_id: duda.id, name: duda.name, recorded_at: "2026-12-05T02:00:00Z", state: "succeeded" },
        { contact_id: caio.id, name: caio.name, recorded_at: "2026-11-20T15:00:00Z", state: "received" },
      ],
      succeeded: 1,
    };
    open();
    const shown = await block("Indicações feitas");
    expect(await shown.findByText("2 indicações · 1 deu certo", { selector: "p" })).toBeInTheDocument();
    const rows = shown.getAllByRole("listitem");
    expect(rows[0]).toHaveTextContent("Duda Exemplo04/12/2026Deu certo");
    expect(within(rows[0]!).getByRole("link")).toHaveAttribute("href", `/clientes/${duda.id}`);
    expect(rows[1]).toHaveTextContent("Caio Teste20/11/2026Recebida");
  });

  it("says when there is none", async () => {
    open();
    expect(await (await block("Indicações feitas")).findByText("Nenhuma indicação para mostrar.")).toBeInTheDocument();
  });
});

describe("Imóveis indicados", () => {
  it("counts them and links each one with its code", async () => {
    const property = {
      property_id: "casa",
      code: "IM-0042",
      title: "Casa Exemplo",
      recorded_at: "2026-12-05T15:00:00Z",
      state: "succeeded",
    };
    server.use(
      http.get("*/api/properties/referred-by/:id", () =>
        HttpResponse.json({ data: [property], succeeded: 1, meta: { page: 1, per_page: 20, total: 1 } }),
      ),
    );
    open(true, true);
    const shown = await block("Imóveis indicados");
    expect(await shown.findByText("1 indicação · 1 deu certo", { selector: "p" })).toBeInTheDocument();
    expect(shown.getByRole("link", { name: "IM-0042 · Casa Exemplo" })).toHaveAttribute("href", "/imoveis/casa");
    expect(shown.getByText("Deu certo")).toBeInTheDocument();
  });

  it("is not there for who does not read properties", async () => {
    open();
    await block("Indicações feitas");
    expect(screen.queryByRole("region", { name: "Imóveis indicados" })).not.toBeInTheDocument();
  });
});
