import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { leavesWithAccess, sayDoubt } from "@/components/shared/lasting-notice";
import { Toaster } from "@/components/ui/sonner";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { server } from "@/test/server";
import { broker, list, places, refuse, renderSignedIn } from "../../shared/test-support";
import { developmentKey, developmentsKey, type Development } from "../api/use-developments";
import { inventado } from "../test-support";
import { DevelopmentPage } from "./development-page";

const { replace } = vi.hoisted(() => ({ replace: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ replace, back: vi.fn(), push: vi.fn() }) }));

let saved: Development;
let sent: Record<string, unknown>[];
const at = `*/api/developments/${inventado.id}`;

function open(development: Partial<Development> = {}, permissions = broker) {
  saved = { ...inventado, ...development };
  return renderSignedIn(
    <>
      <PageLeftBehind>
        <DevelopmentPage id={inventado.id} />
      </PageLeftBehind>
      <Toaster />
    </>,
    permissions,
    true,
    true,
  );
}

const openRows = async () => userEvent.click(await screen.findByRole("button", { name: "Abrir tudo" }));
async function edit(name: string) {
  await openRows();
  await userEvent.click(await screen.findByRole("button", { name: `Editar ${name}` }));
  return screen.findByRole("dialog", { name: `Editar ${name}` });
}
const press = (dialog: HTMLElement, name: string) => userEvent.click(within(dialog).getByRole("button", { name }));

beforeEach(() => {
  replace.mockReset();
  sent = [];
  server.use(
    http.get("*/api/developments/places", () => HttpResponse.json({ data: places })),
    http.get("*/api/developers", () => list([inventado.developer])),
    http.get(at, () => HttpResponse.json({ data: saved })),
    http.get(`${at}/photos`, () => HttpResponse.json({ data: [], meta: { version: 1 } })),
    http.get(`${at}/history`, () =>
      list([
        { kind: "updated", sections: ["data", "location"], changed_at: "2026-12-20T15:00:00Z", changed_by: null },
        { kind: "price_list_added", price_list_starts_on: "2027-01-01", changed_at: "2026-12-19T15:00:00Z" },
        { kind: "registered", changed_at: inventado.created_at, changed_by: { name: "Ana Exemplo" } },
      ]),
    ),
    http.patch(at, async ({ request }) => {
      const body = (await request.json()) as Record<string, unknown>;
      sent.push(body);
      saved = { ...saved, version: saved.version + 1 };
      return HttpResponse.json({ data: saved });
    }),
  );
});

describe("record", () => {
  it("shows the development, its history, and what is missing for who can edit", async () => {
    open({ missing: ["floor_plans", "registration", "delivery", "address"], registration_number: null, is_delivery_overdue: true });
    expect(await screen.findByRole("heading", { level: 1, name: inventado.name })).toBeInTheDocument();
    expect(screen.getByText("Em obras · Entrega em 12/2028")).toBeInTheDocument();
    expect(screen.getByText("Falta o registro de incorporação. Confirme com a construtora antes de oferecer.")).toBeInTheDocument();
    expect(screen.getByText("A entrega prevista já passou. Confirme com a construtora.")).toBeInTheDocument();
    expect(screen.getByText("Nada disso impede usar o empreendimento.")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Histórico Última mudança em 20/12/2026" }));
    expect(screen.getByText("Dados alterados. Localização alterada")).toBeVisible();
    expect(screen.getByText("Tabela de 01/01/2027 adicionada")).toBeVisible();

    // Said once, in its own notice.
    await userEvent.click(screen.getByRole("button", { name: "Faltam 3 dados" }));
    const missing = within(screen.getByRole("region", { name: "Falta preencher" })).getAllByRole("listitem");
    expect(missing.map((each) => each.textContent)).toEqual(["Plantas", "Entrega", "CEP e número"]);

    await userEvent.click(screen.getByRole("button", { name: "Mudar entrega" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar Dados do empreendimento" });
    await waitFor(() => expect(within(dialog).getByLabelText("Entrega prevista")).toHaveFocus());
  });

  it("keeps in closed rows what is not used every day, and says what is in each", async () => {
    open();
    await screen.findByRole("button", { name: "Imagens Nada ainda" });
    const rows = ["Dados do empreendimento Apartamento", "Localização Setor Bueno, Goiânia", "Descrição Nada ainda", "Anotações internas Preenchidas"];
    for (const name of rows) expect(screen.getByRole("button", { name })).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByRole("heading", { level: 2, name: "Plantas e preços" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Remover empreendimento" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "Editar Localização" })).not.toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText("Ir para"), "Localização");
    await userEvent.click(screen.getByRole("button", { name: "Ir para a seção" }));
    expect(screen.getByRole("heading", { level: 2, name: "Localização" })).toHaveFocus();
    expect(screen.getByRole("button", { name: "Editar Localização" })).toBeVisible();
  });

  it("offers a deal without a floor plan in the header, once the development is read", async () => {
    saved = inventado;
    const Create = ({ plan }: { plan?: { name: string } }) => <button type="button">Criar negócio {plan?.name}</button>;
    renderSignedIn(<DevelopmentPage id={inventado.id} deals={{ Section: () => null, Create }} />, broker, true, true);
    expect(screen.queryByRole("button", { name: "Criar negócio" })).not.toBeInTheDocument();
    const offer = await screen.findByRole("button", { name: "Criar negócio" });
    expect(offer.closest("header")).toContainElement(screen.getByRole("heading", { level: 1, name: inventado.name }));
  });

  it("leaves the notes and every change out for who only reads", async () => {
    open({ can_manage: false, missing: ["registration"] }, ["property:read"]);
    await openRows();
    expect(screen.getByRole("heading", { level: 2, name: "Descrição" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Anotações internas" })).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Remover empreendimento" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Editar|Preencher/ })).not.toBeInTheDocument();
  });

  it.each([
    [404, "not_found", "Não encontramos este empreendimento", true],
    [403, "forbidden", "Acesso não permitido", false],
  ])("forgets what it had read after a %i", async (status, code, title, keepsOthers) => {
    const { client } = open();
    await screen.findByRole("heading", { level: 2, name: "Descrição" });
    client.setQueryData([...developmentsKey, "record", "outro"], inventado);
    server.use(http.get(at, () => refuse(status, "Não", null, code)));
    await client.refetchQueries({ queryKey: developmentKey(inventado.id), exact: true });
    expect(await screen.findByRole("heading", { level: 1, name: title })).toBeInTheDocument();
    await waitFor(() => expect(client.getQueryData([...developmentKey(inventado.id), "history"])).toBeUndefined());
    expect(client.getQueryData(developmentKey(inventado.id))).toBeUndefined();
    expect(client.getQueryData([...developmentsKey, "record", "outro"]) !== undefined).toBe(keepsOthers);
  });

  it.each([
    [404, "not_found", "Não encontramos este empreendimento"],
    [403, "forbidden", "Acesso não permitido"],
  ])("takes the notices with data away after a %i, and no other", async (status, code, title) => {
    const { client } = open();
    await screen.findByRole("heading", { level: 2, name: "Descrição" });
    act(() => {
      leavesWithAccess(sayDoubt("owner", "Não deu para confirmar se o proprietário Bia Inventada foi removido do imóvel."));
      sayDoubt("plain", "Não deu para confirmar se foi salvo.");
    });
    expect(await screen.findByText(/Bia Inventada foi removido/)).toBeInTheDocument();
    server.use(http.get(at, () => refuse(status, "Não", null, code)));
    await act(() => client.refetchQueries({ queryKey: developmentKey(inventado.id), exact: true }));
    expect(await screen.findByRole("heading", { level: 1, name: title })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(/Bia Inventada foi removido/)).not.toBeInTheDocument());
    expect(screen.getByText("Não deu para confirmar se foi salvo.")).toBeInTheDocument();
  });

  it.each([
    [404, "not_found", "Não encontramos este empreendimento"],
    [403, "forbidden", "Acesso não permitido"],
  ])("closes the sheet after a %i and says once that the text is gone", async (status, code, title) => {
    const { client } = open();
    const dialog = await edit("Descrição");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Descrição" }), "Texto digitado");
    server.use(http.get(at, () => refuse(status, "Não", null, code)));
    await client.refetchQueries({ queryKey: developmentKey(inventado.id), exact: true });
    expect(await screen.findByRole("heading", { level: 1, name: title })).toBeInTheDocument();
    expect(await screen.findAllByText("O que você digitou não foi salvo.")).toHaveLength(1);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});

describe("editing", () => {
  it("sends the works, the delivery and the differentials, and clears what was emptied", async () => {
    open();
    const dialog = await edit("Dados do empreendimento");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Não informada" }));
    const delivery = within(dialog).getByLabelText("Entrega prevista");
    await userEvent.clear(delivery);
    await userEvent.type(delivery, "13/2028");
    await press(dialog, "Salvar");
    await waitFor(() => expect(delivery).toHaveAccessibleDescription(/Informe o mês e o ano, como 12\/2028\./));
    expect(delivery).toBeInvalid();
    expect(sent).toEqual([]);
    await userEvent.clear(delivery);
    await userEvent.type(delivery, "3/2029");
    await userEvent.type(within(dialog).getByLabelText("Diferencial 3"), "Mirante");
    await press(dialog, "Salvar");
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(sent).toEqual([
      {
        version: 3,
        name: inventado.name,
        category: "apartment",
        works: null,
        delivery_month: "2029-03",
        registration_number: inventado.registration_number,
        differentials: ["Piscina aquecida", "Mirante"],
      },
    ]);
  });

  it("keeps the differentials and the reference points closed while empty, and says what is typed there", async () => {
    open({ differentials: [] });
    const data = await edit("Dados do empreendimento");
    const row = within(data).getByRole("button", { name: "Diferenciais (opcional)" });
    expect(row).toHaveAttribute("aria-expanded", "false");
    expect(row).toHaveAccessibleDescription("Nada ainda");
    await userEvent.click(row);
    await userEvent.type(within(data).getByRole("textbox", { name: "Diferencial 1" }), "Mirante");
    await userEvent.click(row);
    expect(row).toHaveAccessibleDescription("Mirante");
    await userEvent.click(row);
    expect(within(data).getByRole("textbox", { name: "Diferencial 1" })).toHaveValue("Mirante");
  });

  it("opens the reference points when the API refuses one, with the focus", async () => {
    server.use(http.patch(at, () => refuse(422, "Escreva menos.", "reference_points")));
    open();
    const dialog = await edit("Localização");
    await press(dialog, "Salvar");
    const point = await within(dialog).findByRole("textbox", { name: "Ponto 1" });
    await waitFor(() => expect(point).toHaveFocus());
    expect(point).toHaveAccessibleDescription(/Escreva menos\./);
  });

  it("corrects the name of the developer in all, after asking, without saving the rest", async () => {
    const renamed: unknown[] = [];
    server.use(
      http.put(`*/api/developers/${inventado.developer.id}`, async ({ request }) => {
        renamed.push(await request.json());
        if (renamed.length === 1) {
          return refuse(409, "Já existe uma construtora com este nome. Escolha-a na lista.", "name", "refused");
        }
        return HttpResponse.json({ data: { ...inventado.developer, name: "Construtora Modelo", version: 3 } });
      }),
    );
    open();
    const dialog = await edit("Dados do empreendimento");
    const field = within(dialog).getByLabelText("Construtora");
    expect(within(dialog).queryByRole("button", { name: "Mudar o nome em todos" })).not.toBeInTheDocument();
    await userEvent.clear(field);
    await userEvent.type(field, "Construtora Modelo");
    const rename = async () => {
      await press(dialog, "Mudar o nome em todos");
      const question = await screen.findByRole("alertdialog", {
        name: "Mudar “Construtora Exemplo” para “Construtora Modelo”?",
      });
      expect(question).toHaveTextContent("Muda em todos os empreendimentos dela (3).");
      await press(question, "Mudar");
    };
    await rename();
    expect(
      await within(dialog).findByText("Já existe uma construtora com este nome. Escolha-a na lista."),
    ).toBeInTheDocument();
    await rename();
    expect(await screen.findByText("Nome da construtora alterado.")).toBeInTheDocument();
    expect(renamed).toEqual(Array(2).fill({ name: "Construtora Modelo", version: 2 }));
    expect(field).toHaveValue("Construtora Modelo");
    expect(within(dialog).queryByRole("button", { name: "Mudar o nome em todos" })).not.toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("reads the developer again after somebody else renamed it, and tries with the new version", async () => {
    const renamed: unknown[] = [];
    server.use(
      http.put(`*/api/developers/${inventado.developer.id}`, async ({ request }) => {
        renamed.push(await request.json());
        if (renamed.length > 1) {
          return HttpResponse.json({ data: { ...inventado.developer, name: "Construtora Modelo", version: 4 } });
        }
        saved = { ...saved, developer: { ...inventado.developer, name: "Construtora Exemplar", version: 3 } };
        return refuse(409, "Conflito", null, "conflict");
      }),
    );
    open();
    const dialog = await edit("Dados do empreendimento");
    const field = within(dialog).getByLabelText("Construtora");
    await userEvent.clear(field);
    await userEvent.type(field, "Construtora Modelo");
    for (const before of ["Construtora Exemplo", "Construtora Exemplar"]) {
      await press(dialog, "Mudar o nome em todos");
      const name = `Mudar “${before}” para “Construtora Modelo”?`;
      await press(await screen.findByRole("alertdialog", { name }), "Mudar");
      if (before === "Construtora Exemplo") {
        expect(await within(dialog).findByText(/estes dados mudaram em outro lugar/)).toBeInTheDocument();
      }
    }
    expect(await screen.findByText("Nome da construtora alterado.")).toBeInTheDocument();
    expect(renamed).toEqual([
      { name: "Construtora Modelo", version: 2 },
      { name: "Construtora Modelo", version: 3 },
    ]);
  });

  it.each([
    ["was changed", "Construtora Modelo"],
    ["is still the same", inventado.developer.name],
  ])("looks at the name when the answer was lost, and it %s", async (_, now) => {
    server.use(
      http.put(`*/api/developers/${inventado.developer.id}`, () => {
        saved = { ...saved, developer: { ...inventado.developer, name: now, version: 3 } };
        return HttpResponse.error();
      }),
    );
    open();
    const dialog = await edit("Dados do empreendimento");
    const field = within(dialog).getByLabelText("Construtora");
    await userEvent.clear(field);
    await userEvent.type(field, "Construtora Modelo");
    await press(dialog, "Mudar o nome em todos");
    await press(await screen.findByRole("alertdialog"), "Mudar");
    if (now === "Construtora Modelo") {
      expect(await screen.findByText("Nome da construtora alterado.")).toBeInTheDocument();
    } else {
      expect(await within(dialog).findByText(/^Não deu para confirmar se o nome da construtora mudou\./)).toBeInTheDocument();
    }
    expect(field).toHaveValue("Construtora Modelo");
  });

  it("sends the developer only when another one was chosen", async () => {
    open();
    const dialog = await edit("Dados do empreendimento");
    const field = within(dialog).getByLabelText("Construtora");
    await userEvent.clear(field);
    await userEvent.type(field, "Outra Construtora ");
    await press(dialog, "Salvar");
    await waitFor(() => expect(sent).toEqual([expect.objectContaining({ developer_name: "Outra Construtora" })]));
  });

  it("asks about the same name when the city changes", async () => {
    server.use(
      http.patch(at, async ({ request }) => {
        const body = (await request.json()) as Record<string, unknown>;
        sent.push(body);
        if (body.accepts_same_name) return HttpResponse.json({ data: saved });
        const development = { id: "antigo", name: inventado.name, developer_name: "Outra", district: "Centro" };
        return HttpResponse.json(
          { error: { code: "same_name", field: null, message: "Já existe.", development } },
          { status: 409 },
        );
      }),
    );
    open();
    const dialog = await edit("Localização");
    const city = within(dialog).getByLabelText("Cidade");
    await userEvent.clear(city);
    await userEvent.type(city, "Anápolis");
    await press(dialog, "Salvar");
    expect(
      await within(dialog).findByRole("group", { name: "Este empreendimento já está cadastrado?" }),
    ).toHaveFocus();
    await press(dialog, "Salvar mesmo assim");
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(sent.map(({ city, accepts_same_name }) => [city, accepts_same_name])).toEqual([
      ["Anápolis", undefined],
      ["Anápolis", true],
    ]);
  });

  it("offers to reload when somebody else saved first", async () => {
    server.use(http.patch(at, () => refuse(409, "Conflito", null, "conflict"), { once: true }));
    open();
    const dialog = await edit("Descrição");
    await userEvent.type(within(dialog).getByRole("textbox"), "Meu texto");
    await press(dialog, "Salvar");
    const reload = await within(dialog).findByRole("button", { name: "Recarregar" });
    saved = { ...saved, version: 9, description: "Texto de outra aba" };
    await userEvent.click(reload);
    await waitFor(() => expect(within(dialog).getByRole("textbox")).toHaveValue("Texto de outra aba"));
    await press(dialog, "Salvar");
    await waitFor(() => expect(sent).toEqual([{ version: 9, description: "Texto de outra aba" }]));
  });

  it("goes from what is missing to the options of the works", async () => {
    open({ works: null, missing: ["works"] });
    const missing = await screen.findByRole("region", { name: "Falta preencher" });
    await userEvent.click(within(missing).getByRole("button", { name: "Falta 1 dado" }));
    await userEvent.click(within(missing).getByRole("button", { name: "Obra" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar Dados do empreendimento" });
    await waitFor(() => expect(within(dialog).getByRole("radio", { name: "Não informada" })).toHaveFocus());
  });

  it("warns not to write about customers in the notes", async () => {
    open();
    const dialog = await edit("Anotações internas");
    expect(within(dialog).getByRole("textbox")).toHaveAccessibleDescription(
      /isto não é apagado quando um cliente é anonimizado/,
    );
  });
});

it("removes after saying what stays, without counting the deals", async () => {
  let version: string | null = null;
  server.use(
    http.delete(at, ({ request }) => {
      version = new URL(request.url).searchParams.get("version");
      return new HttpResponse(null, { status: 204 });
    }),
  );
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Remover empreendimento" }));
  const question = await screen.findByRole("alertdialog", { name: `Remover ${inventado.name}?` });
  expect(question).toHaveTextContent("Os negócios ligados continuam, com o texto que já têm.");
  await press(question, "Remover empreendimento");
  expect(await screen.findByText("Empreendimento removido.")).toBeInTheDocument();
  expect(version).toBe("3");
  expect(replace).toHaveBeenCalledWith("/imoveis/empreendimentos");
});

it("does not say that it was removed when it is not there, and leaves nothing of it", async () => {
  const { client } = open();
  await userEvent.click(await screen.findByRole("button", { name: "Remover empreendimento" }));
  const question = await screen.findByRole("alertdialog", { name: `Remover ${inventado.name}?` });
  const gone = () => refuse(404, "Não encontrado", null, "not_found");
  server.use(http.delete(at, gone), http.get(at, gone));
  await press(question, "Remover empreendimento");
  expect(await screen.findByText("Não encontramos este empreendimento. Ele pode já ter sido removido ou ter saído da sua lista.")).toBeInTheDocument();
  expect(screen.queryByText("Empreendimento removido.")).not.toBeInTheDocument();
  expect(replace).toHaveBeenCalledWith("/imoveis/empreendimentos");
  expect(client.getQueryData(developmentKey(inventado.id))).toBeUndefined();
});

it.each([
  ["is gone", true],
  ["is still there", false],
])("reads it again when the answer of the removal is lost: it %s", async (_, isGone) => {
  server.use(
    http.delete(at, () => {
      if (isGone) server.use(http.get(at, () => refuse(404, "Não encontrado", null, "not_found")));
      return HttpResponse.error();
    }),
  );
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Remover empreendimento" }));
  await press(await screen.findByRole("alertdialog"), "Remover empreendimento");
  const doubt = "Não deu para confirmar se o empreendimento foi removido. Verifique sua conexão e confira o empreendimento antes de repetir.";
  const gone = "Não encontramos este empreendimento. Ele pode já ter sido removido ou ter saído da sua lista.";
  expect(await screen.findByText(isGone ? gone : doubt)).toBeInTheDocument();
  expect(replace).toHaveBeenCalledTimes(isGone ? 1 : 0);
});

it.each([
  ["was removed", 204, "Empreendimento removido."],
  ["is not found", 404, "Não encontramos este empreendimento. Ele pode já ter sido removido ou ter saído da sua lista."],
])("leaves whoever already left the page where they are when it %s", async (_, status, said) => {
  let finish = () => {};
  const held = new Promise<void>((resolve) => (finish = resolve));
  const answer = () => (status === 204 ? new HttpResponse(null, { status }) : refuse(404, "Não encontrado", null, "not_found"));
  server.use(http.delete(at, () => held.then(answer)));
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Remover empreendimento" }));
  await press(await screen.findByRole("alertdialog"), "Remover empreendimento");
  await hidePage(true);
  if (status === 404) server.use(http.get(at, () => refuse(404, "Não encontrado", null, "not_found")));
  finish();
  expect(await screen.findByText(said)).toBeInTheDocument();
  expect(replace).not.toHaveBeenCalled();
});

it("still says that it may have been removed when the next try is refused because it changed", async () => {
  let answers = 0;
  server.use(http.delete(at, () => (++answers === 1 ? HttpResponse.error() : refuse(409, "Conflito", null, "conflict"))));
  open();
  for (const times of [1, 2]) {
    await userEvent.click(await screen.findByRole("button", { name: "Remover empreendimento" }));
    await press(await screen.findByRole("alertdialog"), "Remover empreendimento");
    await waitFor(() => expect(answers).toBe(times));
    expect(await screen.findByText(/^Não deu para confirmar se o empreendimento foi removido\./)).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Remover empreendimento" })).toHaveAttribute("aria-disabled", "false");
  }
  expect(screen.queryByText(/não foi salva/)).not.toBeInTheDocument();
});

it("keeps the doubt on screen for whoever left the page, until another try is answered", async () => {
  let fail = () => {};
  const held = new Promise<void>((resolve) => (fail = resolve));
  server.use(http.delete(at, () => held.then(() => HttpResponse.error()), { once: true }));
  open();
  await userEvent.click(await screen.findByRole("button", { name: "Remover empreendimento" }));
  await press(await screen.findByRole("alertdialog"), "Remover empreendimento");
  await hidePage(true);
  fail();
  const doubt = /^Não deu para confirmar se o empreendimento foi removido\./;
  const notice = (await screen.findByText(doubt)).closest<HTMLElement>("[data-sonner-toast]")!;
  expect(within(notice).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
  await hidePage(false);
  server.use(http.delete(at, () => new HttpResponse(null, { status: 204 })));
  await userEvent.click(await screen.findByRole("button", { name: "Remover empreendimento" }));
  await press(await screen.findByRole("alertdialog"), "Remover empreendimento");
  expect(await screen.findByText("Empreendimento removido.")).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
});
