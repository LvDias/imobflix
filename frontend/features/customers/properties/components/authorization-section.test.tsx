import { File as NodeFile } from "node:buffer";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { Activity } from "react";
import { beforeEach, describe, expect, it } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn, sendFilesNatively } from "@/features/customers/shared/components/test-support";
import { heldRequest } from "@/test/late-failure";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import type { Authorization, Purpose, Situation } from "../api/use-authorizations";
import type { PropertyOwner } from "../api/use-property";
import { AuthorizationSection } from "./authorization-section";

const everything = ["customer:read", "customer:document", "property:read", "property:write"];
const path = "*/api/properties/imovel/authorizations";
const bia: PropertyOwner = { contact_id: "bia", name: "Bia Inventada", whatsapp: "+5562999990000", is_removed: false };
const caio: PropertyOwner = { ...bia, contact_id: "caio", name: "Caio Exemplo" };
const current: Authorization = {
  id: "atual",
  version: 4,
  standing: "in_force",
  is_changeable: true,
  purpose: "sale",
  signers: [
    { contact_id: "bia", name: bia.name, is_removed: false },
    { contact_id: "caio", name: caio.name, is_removed: false },
  ],
  removed_signers: 0,
  given_to: "Corretora Exemplo",
  is_exclusive: true,
  exclusive_until: "2026-06-30",
  starts_on: "2026-01-01",
  ends_on: "2027-12-31",
  ended_on: null,
  fee_cents: null,
  fee_percentage: "2.6",
  file: null,
  created_at: "2026-01-01T12:00:00Z",
};
const file = { file_name: "assinada.pdf", content_type: "application/pdf", size_bytes: 1000, sent_at: "2026-01-02T12:00:00Z" };
const refuse = (status: number, code: string, field: string | null = null) =>
  HttpResponse.json({ error: { code, field, message: "Recusado pela API." } }, { status });

let owners: PropertyOwner[];
let all: Authorization[];
let situations: Situation[];
let reads: string[];
let sent: { address: string; body: unknown }[];

beforeEach(() => {
  owners = [bia, caio];
  all = [current];
  situations = [{ purpose: "sale", standing: "in_force", starts_on: current.starts_on, last_day: current.ends_on }];
  reads = [];
  sent = [];
  server.use(
    http.get("*/api/properties/imovel/*", ({ request }) => void reads.push(new URL(request.url).pathname.split("imovel/")[1])),
    http.get(`${path}/situation`, () => HttpResponse.json({ data: situations })),
    http.get(path, () => HttpResponse.json({ data: all })),
    http.get("*/api/properties/imovel/owners", () => HttpResponse.json({ data: { property_version: 1, owners } })),
  );
});

function answerTo(method: "post" | "put", route: string, answer: () => Response) {
  server.use(
    http[method](`${path}${route}`, async ({ request }) => {
      const { pathname, search } = new URL(request.url);
      const isJson = request.headers.get("Content-Type")?.includes("json");
      sent.push({ address: `${pathname.split("authorizations")[1]}${search}`, body: isJson ? await request.json() : null });
      return answer();
    }),
  );
}
const saved = () => HttpResponse.json({ data: current });

const open = (permissions = everything, purpose: Purpose = "sale") =>
  renderSignedIn(
    <>
      <AuthorizationSection id="autorizacao" title="Autorização para anunciar" property={{ id: "imovel", version: 1, purpose }} />
      <Toaster />
    </>,
    permissions,
    "individual",
    true,
  );
const press = async (name: string | RegExp) => {
  if (/Corrigir|Encerrar|Trocar|Histórico/.test(String(name))) {
    await screen.findAllByRole("button", { name: /^Mais ações/ });
    for (const more of screen.getAllByRole("button", { name: /^Mais ações/, expanded: false })) await userEvent.click(more);
  }
  await userEvent.click(await screen.findByRole("button", { name }));
};
const day = (label: string | RegExp, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });
const dialog = async (name: string) => within(await screen.findByRole("dialog", { name }));

// The main button of a step waits for a moment, against a double press.
async function pressReady(sheet: Awaited<ReturnType<typeof dialog>>, name: string) {
  await waitFor(() => expect(sheet.getByRole("button", { name })).toBeEnabled());
  await userEvent.click(sheet.getByRole("button", { name }));
}

describe("the authorization of a property", () => {
  it("shows only the situation and the dates to who does not see documents", async () => {
    const { client } = open(["customer:read", "property:read", "property:write"]);
    expect(await screen.findByText("Em vigor")).toBeInTheDocument();
    expect(screen.getByText("De 01/01/2026 a 31/12/2027")).toBeInTheDocument();
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(reads).toEqual(["authorizations/situation"]);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("says for which purpose there is none", async () => {
    situations = [
      { purpose: "sale", standing: "expiring", starts_on: "2026-01-01", last_day: null },
      { purpose: "rent", standing: null, starts_on: null, last_day: null },
    ];
    open(["property:read"], "sale_and_rent");
    const rows = await screen.findAllByRole("listitem");
    expect(rows.map(({ textContent }) => textContent)).toEqual([
      "VendaVence em breveDesde 01/01/2026, prazo indeterminado",
      "LocaçãoSem autorização para anunciar",
    ]);
  });

  it("shows everything that was agreed, and nothing to change without the permission to write", async () => {
    all = [{ ...current, removed_signers: 1, signers: [{ contact_id: "bia", name: bia.name, is_removed: true }] }];
    open(["customer:document", "customer:read", "property:read"]);
    expect(await screen.findByText("Bia Inventada (cliente removido)")).toBeInTheDocument();
    expect(screen.getByText("Uma pessoa teve os dados apagados.")).toBeInTheDocument();
    expect(screen.getByText("Sim, até 30/06/2026")).toBeInTheDocument();
    expect(screen.getByText("2,6%")).toBeInTheDocument();
    expect(screen.getByText("Falta o arquivo assinado.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Corrigir|Encerrar|Enviar|Registrar|Mais ações/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Histórico/ })).toBeInTheDocument();
  });

  it("asks for an owner first", async () => {
    owners = [];
    all = [];
    situations = [{ purpose: "sale", standing: null, starts_on: null, last_day: null }];
    open();
    expect(await screen.findByText("Sem autorização para anunciar")).toBeInTheDocument();
    expect(
      await screen.findByText("Para registrar uma autorização, adicione antes um proprietário ao imóvel."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar autorização" })).not.toBeInTheDocument();
  });

  it("registers the data and the file together, and only what the choices show", async () => {
    await sendFilesNatively();
    let form = "";
    server.use(
      http.post(path, async ({ request }) => {
        form = await request.text();
        return HttpResponse.json({ data: current }, { status: 201 });
      }),
    );
    open();
    await press("Registrar autorização");
    const sheet = await dialog("Registrar autorização");
    expect(sheet.getByText(/toma o lugar da atual da mesma finalidade/)).toBeInTheDocument();
    expect(sheet.getByText("Etapa 1 de 3")).toBeInTheDocument();
    expect(sheet.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    await pressReady(sheet, "Continuar");
    for (const text of ["Escolha quem deu a autorização.", "Informe a quem a autorização foi dada."]) {
      expect(await sheet.findByText(text)).toBeInTheDocument();
    }
    await userEvent.click(sheet.getByRole("checkbox", { name: "Caio Exemplo" }));
    await userEvent.type(sheet.getByLabelText("A quem foi dada"), "Corretora Exemplo");
    await pressReady(sheet, "Continuar");
    await waitFor(() => expect(sheet.getByRole("heading", { name: "Finalidade e prazo" })).toHaveFocus());
    await pressReady(sheet, "Continuar");
    for (const text of ["Escolha a data do fim ou Prazo indeterminado.", "Diga se a autorização é exclusiva."]) {
      expect(await sheet.findByText(text)).toBeInTheDocument();
    }
    await userEvent.click(sheet.getByRole("button", { name: "Voltar" }));
    expect(sheet.getByRole("checkbox", { name: "Caio Exemplo" })).toBeChecked();
    expect(sheet.getByRole("textbox", { name: "A quem foi dada" })).toHaveValue("Corretora Exemplo");
    await pressReady(sheet, "Continuar");
    expect(await sheet.findByRole("heading", { name: "Finalidade e prazo" })).toBeInTheDocument();
    day("Início", "2026-02-01");
    await userEvent.click(sheet.getByRole("radio", { name: "Tem data para acabar" }));
    day("Fim", "2026-01-01");
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByText("O fim não pode ser antes do início.")).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("radio", { name: "Prazo indeterminado" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Não" }));
    await pressReady(sheet, "Continuar");
    await userEvent.click(await sheet.findByRole("radio", { name: "Em porcentagem" }));
    await userEvent.type(sheet.getByLabelText("Honorários em %"), "2,60");
    await userEvent.upload(sheet.getByLabelText("Arquivo", { selector: "input" }), new File(["%PDF"], "a.pdf", { type: "application/pdf" }));
    await pressReady(sheet, "Salvar");
    expect(await screen.findByText("Autorização registrada.")).toBeInTheDocument();
    expect(JSON.parse(/name="terms"\r\n\r\n(.*)\r\n/.exec(form)?.[1] ?? "null")).toEqual({
      signer_ids: ["caio"],
      given_to: "Corretora Exemplo",
      purpose: "sale",
      is_exclusive: false,
      exclusive_until: null,
      starts_on: "2026-02-01",
      ends_on: null,
      has_no_end: true,
      fee_cents: null,
      fee_percentage: "2.6",
    });
    expect(form).toMatch(/name="file"; filename="[^]*%PDF/);
  });

  it("goes back to the step of what the API refuses", async () => {
    server.use(http.post(path, () => refuse(422, "invalid", "given_to")));
    open();
    await press("Registrar autorização");
    const sheet = await dialog("Registrar autorização");
    await userEvent.click(sheet.getByRole("checkbox", { name: "Bia Inventada" }));
    await userEvent.type(sheet.getByLabelText("A quem foi dada"), "Corretora Exemplo");
    await pressReady(sheet, "Continuar");
    day("Início", "2026-02-01");
    await userEvent.click(await sheet.findByRole("radio", { name: "Prazo indeterminado" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Não" }));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByText("Etapa 1 de 3")).toBeInTheDocument();
    await waitFor(() => expect(sheet.getByRole("textbox", { name: "A quem foi dada" })).toHaveFocus());
    expect(sheet.getByText("Recusado pela API.")).toBeInTheDocument();
  });

  it("corrects the current one, keeping who is no longer an owner, and warns about the file of who left it", async () => {
    owners = [bia];
    all = [{ ...current, file }];
    answerTo("put", "/atual", saved);
    open();
    await press(/^Corrigir/);
    const sheet = await dialog("Corrigir autorização");
    const former = sheet.getByRole("checkbox", { name: "Caio Exemplo (não é mais proprietário)" });
    expect(former).toBeChecked();
    expect(sheet.queryByText(/O arquivo assinado continua guardado/)).not.toBeInTheDocument();
    await userEvent.click(former);
    expect(sheet.getByText(/troque o arquivo depois de salvar/)).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Autorização corrigida.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        address: "/atual",
        body: {
          version: 4,
          terms: expect.objectContaining({ signer_ids: ["bia"], exclusive_until: "2026-06-30", ends_on: "2027-12-31", fee_percentage: "2.6" }),
        },
      },
    ]);
  });

  it("keeps the sheet, what was typed and the reason when another one took its place meanwhile", async () => {
    answerTo("put", "/atual", () => refuse(409, "conflict"));
    open();
    await press(/^Corrigir/);
    const sheet = await dialog("Corrigir autorização");
    const givenTo = sheet.getByLabelText("A quem foi dada");
    await userEvent.clear(givenTo);
    await userEvent.type(givenTo, "Outra Corretora");
    all = [{ ...current, standing: "replaced", is_changeable: false }];
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByRole("button", { name: "Recarregar" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Autorizações anteriores (1)", hidden: true })).toBeInTheDocument();
    expect(givenTo).toBeInTheDocument();
    expect(givenTo).toHaveValue("Outra Corretora");
  });

  // What the page of the property reads then may close the sheet, and only one that is not sending says what was lost.
  it("reads the property again after a refusal only when the form knows of it", async () => {
    answerTo("put", "/atual", () => refuse(403, "forbidden"));
    const { client } = open();
    const wasSending: boolean[] = [];
    client.setQueryData(["properties", "record", "imovel", "overview"], {});
    client.getQueryCache().subscribe((event) => {
      if (event.type !== "updated" || event.action.type !== "invalidate" || event.query.queryKey[0] !== "properties") return;
      wasSending.push(document.querySelector("[data-slot=form-sheet-footer][data-pending]") !== null);
    });
    await press(/^Corrigir/);
    const sheet = await dialog("Corrigir autorização");
    await userEvent.type(sheet.getByLabelText("A quem foi dada"), " Nova");
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(wasSending).not.toHaveLength(0));
    expect(wasSending).not.toContain(true);
  });

  const signed = () => new NodeFile(["%PDF"], "nova.pdf", { type: "application/pdf" }) as unknown as File;
  const gone = "Esta autorização não existe mais. O que você digitou não foi salvo.";

  it.each([
    [/^Corrigir/, "Corrigir autorização", "Salvar", "/atual", "put"],
    [/^Encerrar/, "Encerrar autorização", "Salvar", "/atual/ending", "post"],
    [/^Enviar arquivo/, "Arquivo assinado", "Enviar", "/atual/file", "post"],
  ] as const)("says, after %s, that the authorization is gone, and keeps the sheet", async (button, title, save, route, method) => {
    answerTo(method, route, () => refuse(409, "conflict"));
    open();
    await press(button);
    const sheet = await dialog(title);
    if (title === "Encerrar autorização") day("Último dia", "2026-03-10");
    if (title === "Arquivo assinado") await userEvent.upload(sheet.getByLabelText("Arquivo", { selector: "input" }), signed());
    all = [];
    await userEvent.click(sheet.getByRole("button", { name: save }));
    await userEvent.click(await sheet.findByRole("button", { name: "Recarregar" }));
    const notice = await sheet.findByText(gone);
    await waitFor(() => expect(document.activeElement).toContainElement(notice));
    expect(sheet.queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument();
    if (title === "Corrigir autorização") expect(sheet.getByLabelText("A quem foi dada")).toHaveValue("Corretora Exemplo");
    if (title === "Encerrar autorização") expect(sheet.getByLabelText("Último dia")).toHaveValue("2026-03-10");
    if (title === "Arquivo assinado") expect(sheet.getByText(/nova\.pdf/)).toBeInTheDocument();
  });

  it.each([
    [/^Encerrar/, "Encerrar autorização"],
    [/^Enviar arquivo/, "Arquivo assinado"],
  ])("keeps the sheet of %s open when the authorization goes to the earlier ones", async (button, title) => {
    const { client } = open();
    await press(button);
    await dialog(title);
    all = [{ ...current, standing: "replaced", is_changeable: false }];
    await act(() => client.invalidateQueries());
    expect(await screen.findByRole("button", { name: "Autorizações anteriores (1)", hidden: true })).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: title })).toBeInTheDocument();
  });

  it("keeps what was typed in a new one when the last owner leaves meanwhile", async () => {
    const { client } = open();
    await press("Registrar autorização");
    const sheet = await dialog("Registrar autorização");
    const givenTo = sheet.getByLabelText("A quem foi dada");
    await userEvent.type(givenTo, "Corretora Exemplo");
    owners = [];
    await act(() => client.invalidateQueries());
    expect(await screen.findByRole("button", { name: "Ir para Proprietários", hidden: true })).toBeInTheDocument();
    expect(givenTo).toBeInTheDocument();
    expect(givenTo).toHaveValue("Corretora Exemplo");
  });

  it("lands on the title after a correction that sends it to the earlier ones", async () => {
    answerTo("put", "/atual", () => {
      all = [{ ...current, standing: "replaced", is_changeable: false }];
      return saved();
    });
    open();
    await press(/^Corrigir/);
    await userEvent.click((await dialog("Corrigir autorização")).getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Autorização corrigida.")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Autorizações anteriores (1)" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Autorização para anunciar" })).toHaveFocus());
  });

  it("tells the owner whose record was removed from who is no longer an owner", async () => {
    owners = [bia, { ...caio, is_removed: true }];
    open();
    await press(/^Corrigir/);
    const sheet = await dialog("Corrigir autorização");
    expect(sheet.getByRole("checkbox", { name: "Caio Exemplo (cliente removido)" })).toBeChecked();
  });

  it("calls it ended only when it is, and does not let the end come before the last day", async () => {
    all = [
      { ...current, ended_on: "2027-06-30" },
      { ...current, id: "outra", purpose: "rent", standing: "ended", ended_on: "2026-06-30" },
    ];
    open();
    expect(await screen.findByText("Último dia")).toBeInTheDocument();
    expect(screen.getAllByText("Encerrada, com último dia em")).toHaveLength(1);
    await press(/^Corrigir.*para venda/);
    const sheet = await dialog("Corrigir autorização");
    day("Fim", "2027-06-29");
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByText("O fim não pode ser antes do último dia, 30/06/2027.")).toBeInTheDocument();
    await waitFor(() => expect(sheet.getByLabelText("Fim")).toHaveFocus());
    expect(sent).toEqual([]);
  });

  it("does not say that it failed when the answer was lost after the sheet was discarded", async () => {
    const { held, release, fail } = heldRequest();
    let arrived = false;
    server.use(
      http.post(path, async () => {
        arrived = true;
        await held;
        return fail();
      }),
    );
    open();
    await press("Registrar autorização");
    const sheet = await dialog("Registrar autorização");
    await userEvent.click(sheet.getByRole("checkbox", { name: "Bia Inventada" }));
    await userEvent.type(sheet.getByLabelText("A quem foi dada"), "Corretora Exemplo");
    await pressReady(sheet, "Continuar");
    day("Início", "2026-02-01");
    await userEvent.click(await sheet.findByRole("radio", { name: "Prazo indeterminado" }));
    await userEvent.click(sheet.getByRole("radio", { name: "Não" }));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(arrived).toBe(true));
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    release();
    expect(
      await screen.findByText(
        "Não deu para confirmar se a autorização foi registrada. Confira na lista antes de registrar de novo.",
      ),
    ).toBeInTheDocument();
  });

  it("ends one on a day between its start and its end", async () => {
    answerTo("post", "/atual/ending", saved);
    open();
    await press(/^Encerrar/);
    const sheet = await dialog("Encerrar autorização");
    day("Último dia", "2028-01-01");
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByText("O último dia fica entre o início e o fim da autorização.")).toBeInTheDocument();
    day("Último dia", "2026-03-10");
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Último dia da autorização salvo.")).toBeInTheDocument();
    expect(sent).toEqual([{ address: "/atual/ending", body: { version: 4, last_day: "2026-03-10" } }]);
  });

  it("keeps on sight only the file, and leaves the focus in its button after it is sent", async () => {
    answerTo("post", "/atual/file", () => {
      all = [{ ...current, version: 5, file }];
      return saved();
    });
    open();
    const send = await screen.findByRole("button", { name: /^Enviar arquivo/ });
    expect(screen.queryByRole("button", { name: /^(Corrigir|Encerrar|Histórico)/ })).not.toBeInTheDocument();
    expect(screen.getByText("Falta o arquivo assinado.")).toBeInTheDocument();
    await userEvent.click(send);
    const sheet = await dialog("Arquivo assinado");
    await userEvent.upload(sheet.getByLabelText("Arquivo", { selector: "input" }), signed());
    await userEvent.click(sheet.getByRole("button", { name: "Enviar" }));
    await waitFor(() => expect(screen.getByRole("button", { name: /^Abrir arquivo/ })).toHaveFocus());
    expect(screen.queryByRole("button", { name: /^Trocar arquivo/ })).not.toBeInTheDocument();
  });

  it("only replaces the signed file after a confirmation", async () => {
    all = [{ ...current, file }];
    answerTo("post", "/atual/file", saved);
    open();
    await press(/^Trocar arquivo/);
    const sheet = await dialog("Arquivo assinado");
    await userEvent.upload(sheet.getByLabelText("Arquivo", { selector: "input" }), signed());
    await userEvent.click(sheet.getByRole("button", { name: "Trocar arquivo assinado" }));
    expect(await sheet.findByText("Confirme para trocar o arquivo.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.click(sheet.getByRole("checkbox", { name: /^Apagar o arquivo atual/ }));
    await userEvent.click(sheet.getByRole("button", { name: "Trocar arquivo assinado" }));
    expect(await screen.findByText("Arquivo assinado trocado.")).toBeInTheDocument();
    expect(sent.map(({ address }) => address)).toEqual(["/atual/file?version=4&replaces_file=true"]);
  });

  it("asks for the confirmation when a file arrived after the sheet was opened", async () => {
    answerTo("post", "/atual/file", () => refuse(409, "conflict"));
    open();
    await press(/^Enviar arquivo/);
    await userEvent.upload((await dialog("Arquivo assinado")).getByLabelText("Arquivo", { selector: "input" }), signed());
    all = [{ ...current, version: 5, file }];
    await press("Enviar");
    await press("Recarregar");
    expect(await screen.findByRole("checkbox", { name: /^Apagar o arquivo atual/ })).toBeInTheDocument();
    expect(sent.map(({ address }) => address)).toEqual(["/atual/file?version=4&replaces_file=false"]);
  });

  it("keeps the earlier ones apart, where only the file may still change", async () => {
    all = [current, { ...current, id: "antiga", standing: "replaced", is_changeable: false, starts_on: "2025-01-01" }];
    open();
    await press("Autorizações anteriores (1)");
    expect(await screen.findByText("Substituída")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Enviar arquivo.*01\/01\/2025$/ })).toBeInTheDocument();
    // The earlier one has nothing else to do, and shows its changes without one more touch.
    expect(screen.getByRole("button", { name: /^Histórico.*01\/01\/2025$/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Mais ações/ }));
    expect(screen.getAllByRole("button", { name: /^(Corrigir|Encerrar)/ })).toHaveLength(2);
  });

  it("tells who changed what, never the values", async () => {
    server.use(
      http.get(`${path}/atual/changes`, () =>
        HttpResponse.json({
          data: [
            { kind: "corrected", fields: ["signers", "fee"], changed_by: { name: "Ana Exemplo" }, changed_at: "2026-03-01T12:00:00Z" },
            { kind: "registered", fields: [], changed_by: null, changed_at: "2026-01-01T12:00:00Z" },
          ],
          meta: { page: 1, per_page: 20, total: 2 },
        }),
      ),
    );
    open();
    await press(/^Histórico/);
    expect(await screen.findByText("Corrigido: quem autorizou, honorários")).toBeInTheDocument();
    expect(screen.getByText("Autorização registrada")).toBeInTheDocument();
  });
});

describe("without the documents any more", () => {
  const lose = (client: ReturnType<typeof open>["client"]) =>
    act(async () => {
      client.setQueryData(currentUserKey, (user: { workspace: object } | undefined) =>
        user && { ...user, workspace: { ...user.workspace, permissions: everything.filter((one) => one !== "customer:document") } },
      );
    });
  const noAccess = "Você não tem mais acesso aos documentos.";

  it("closes the sheet of an authorization and says that the text is gone", async () => {
    const { client } = open();
    await press(/^Encerrar/);
    day("Último dia", "2026-10-10");
    await lose(client);
    expect(await screen.findByText(`${noAccess} O que você digitou não foi salvo.`)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByText("Em vigor")).toBeInTheDocument();
  });

  it.each<[string, string | RegExp, () => unknown]>([
    ["registering", "Registrar autorização", () => day("Início", "2026-10-10")],
    ["correcting", /^Corrigir/, () => day("Início", "2026-10-10")],
    ["sending the file", /^Enviar arquivo/, () =>
      userEvent.upload(screen.getByLabelText(/^Arquivo/, { selector: "input" }), new File(["%PDF-1.7"], "assinada.pdf", { type: "application/pdf" }))],
  ])("says so in the other sheets too: %s", async (_name, button, fill) => {
    const { client } = open();
    await press(button);
    await screen.findByRole("dialog");
    await fill();
    await lose(client);
    expect(await screen.findByText(`${noAccess} O que você digitou não foi salvo.`)).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});

describe("back to the page after the reading left the cache", () => {
  const lost = "O que você digitou não foi salvo.";
  const page = (mode: "visible" | "hidden") => (
    <>
      <Activity mode={mode}>
        <AuthorizationSection id="autorizacao" title="Autorização para anunciar" property={{ id: "imovel", version: 1, purpose: "sale" }} />
      </Activity>
      <Toaster />
    </>
  );
  async function leaveAndComeBack(isTyped: boolean) {
    const { client, rerender } = renderSignedIn(page("visible"), everything, "individual", true);
    await press(/^Encerrar/);
    if (isTyped) day("Último dia", "2026-10-10");
    rerender(page("hidden"));
    // As the cache does by itself after 5 minutes.
    client.removeQueries({ queryKey: ["customers", "property-authorizations"], type: "inactive" });
    rerender(page("visible"));
    expect(await screen.findByRole("button", { name: /^Mais ações/ })).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  }

  it("closes the sheet and says that the text is gone", async () => {
    await leaveAndComeBack(true);
    expect(await screen.findByText(lost)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Autorização para anunciar" })).toHaveFocus());
  });

  it("closes an untouched one in silence", async () => {
    await leaveAndComeBack(false);
    expect(screen.queryByText(lost)).not.toBeInTheDocument();
  });
});
