import { useState } from "react";
import { http, HttpResponse } from "msw";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { businessDate, formatDay } from "@/components/shared/business-date";
import { flat } from "@/features/properties/shared/test-support";
import { server } from "@/test/server";
import { CatalogueSection } from "./catalogue-section";
import { OffersPage } from "./offers-page";
import {
  bruno,
  carla,
  checkLabel,
  draft,
  neverOffered,
  nextStep,
  partnersLabel,
  press,
  refuse,
  renderAs,
  row,
  serveDesk,
  type Saved,
} from "./test-support";

const sheetOf = async (name: string) => within(await screen.findByRole("dialog", { name }));
const house = row({ property_id: "0193e0a0-0000-7000-8000-0000000000f2", code: "IM-0043", title: "Casa Exemplo" });
const restored_from = "2027-01-09T06:00:00Z";
const waiting = { restored_from, is_shown: false, holds: ["restored" as const] };

async function addReader(place: ReturnType<typeof within>, number: string) {
  await userEvent.selectOptions(place.getByRole("combobox", { name: "Estado (UF)" }), "GO");
  await userEvent.type(place.getByRole("textbox", { name: "Número do CRECI" }), `${number}{Enter}`);
}

async function openNew(more = {}) {
  const desk = serveDesk({
    others: [row({ ...neverOffered, ...more })],
    opened: draft({ ...neverOffered, ...more }),
  });
  renderAs(<OffersPage />, { site_enabled: true });
  expect(await screen.findByText("Nenhum imóvel seu no catálogo")).toBeInTheDocument();
  await press("Pôr um imóvel");
  await press(/^Escolher/, await sheetOf("Pôr um imóvel"));
  const sheet = await sheetOf("Conferir textos e fotos");
  await sheet.findByRole("checkbox", { name: checkLabel });
  // Nothing goes on before the data of the property are on the screen.
  await sheet.findByText("Tipo");
  return { ...desk, sheet };
}

describe("offering", () => {
  it("asks one thing in each step, and shows what the others will see before anything is sent", async () => {
    const { sent, sheet } = await openNew();
    expect(sheet.getByText("Etapa 1 de 5")).toBeInTheDocument();
    await press("Continuar", sheet);
    expect(await sheet.findByText("Marque que você conferiu.")).toBeInTheDocument();
    await userEvent.type(sheet.getByRole("textbox", { name: "Título" }), "Perto do parque");
    await userEvent.click(sheet.getByRole("checkbox", { name: "Mostrar a foto 2" }));
    await userEvent.click(sheet.getByRole("checkbox", { name: checkLabel }));
    await nextStep(sheet, "Onde aparece");
    // Never published before: both, and each one says who sees it.
    expect(sheet.getByRole("checkbox", { name: "No meu site" })).toBeChecked();
    expect(sheet.getByRole("checkbox", { name: "No catálogo" })).toBeChecked();
    await userEvent.click(sheet.getByRole("checkbox", { name: "No meu site" }));
    await nextStep(sheet, "Quem vê no catálogo");
    expect(sheet.getByRole("radio", { name: "Todos os corretores do catálogo" })).toBeChecked();
    await nextStep(sheet, "Autorização do proprietário");
    const partners = sheet.getByRole("checkbox", { name: partnersLabel });
    expect(partners).not.toBeChecked();
    await press("Continuar", sheet);
    expect(await sheet.findByText("Confirme na autorização assinada antes de pôr no catálogo.")).toBeInTheDocument();
    await userEvent.click(partners);
    await nextStep(sheet, "Como os outros vão ver");

    const preview = within(await sheet.findByRole("group", { name: "Como os outros vão ver" }));
    expect(preview.getByRole("heading", { name: "Perto do parque" })).toBeInTheDocument();
    expect(preview.getByText("Ana Exemplo")).toBeInTheDocument();
    expect(sheet.getByText("Quando estiver no catálogo, todos os corretores que participam veem.")).toBeInTheDocument();
    expect(sheet.getByText(/O endereço não vai: eles veem só o bairro/)).toBeInTheDocument();
    for (const secret of [flat.street, flat.condominium_name, flat.private_notes, flat.zip_code, flat.reference_points[0]]) {
      expect(preview.queryByText(new RegExp(String(secret)))).not.toBeInTheDocument();
    }
    expect(sheet.getByText(/quem conhece a região pode reconhecer o prédio/)).toBeInTheDocument();
    expect(sent).toEqual([]);
    await press("Pôr no catálogo", sheet);
    expect(await screen.findByText("Imóvel no catálogo.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent.map(({ body }) => body)).toEqual([
      {
        version: 0,
        source_hash: "lido",
        title: "Perto do parque",
        description: "Sol da manhã.",
        photos: [{ photo_id: draft().photos[0].photo_id, caption: "Sala" }],
        // Also the one that was left out: it is not told as new.
        seen_photo_ids: draft().photos.map(({ photo_id }) => photo_id),
        is_checked: true,
        is_on_site: false,
        is_in_catalogue: true,
        audience: "everyone",
        readers: [],
        confirms_partners: true,
        accepts_findings: false,
        keeps_new_photos: false,
      } satisfies Saved,
    ]);
  });

  it("ends in the second step when only the site is left, and asks for at least one place", async () => {
    const { sent, sheet } = await openNew();
    await userEvent.click(sheet.getByRole("checkbox", { name: checkLabel }));
    await nextStep(sheet, "Onde aparece");
    await userEvent.click(sheet.getByRole("checkbox", { name: "No catálogo" }));
    expect(sheet.getByText("Etapa 2 de 2")).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("checkbox", { name: "No meu site" }));
    await press("Salvar", sheet);
    expect(await sheet.findByText("Escolha pelo menos um lugar.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.click(sheet.getByRole("checkbox", { name: "No meu site" }));
    await press("Salvar e pôr no site", sheet);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({ is_on_site: true, is_in_catalogue: false, confirms_partners: false });
  });

  it("says why it cannot go when the authorization ended after the list was read", async () => {
    const { sheet } = await openNew();
    expect(sheet.getByText("Etapa 1 de 5")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    server.use(
      http.get("*/api/catalogue/desk/:id", () =>
        HttpResponse.json({ data: draft({ ...neverOffered, holds: ["no_authorization", "not_checked"] }) }),
      ),
    );
    await press("Pôr um imóvel");
    await press(/^Escolher/, await sheetOf("Pôr um imóvel"));
    const again = await sheetOf("Conferir textos e fotos");
    await userEvent.click(await again.findByRole("checkbox", { name: checkLabel }));
    await again.findByText("Tipo");
    await nextStep(again, "Onde aparece");
    expect(again.getByText("Não pode ir ao catálogo agora: sem autorização de venda.")).toBeInTheDocument();
    expect(again.queryByRole("checkbox", { name: "No catálogo" })).not.toBeInTheDocument();
  });

  it("goes back to the texts when the server finds something in them", async () => {
    const { sheet } = await openNew({ version: 2, holds: ["not_checked"] });
    const bodies: Saved[] = [];
    server.use(
      http.put("*/api/catalogue/desk/:id", async ({ request }) => {
        const body = (await request.json()) as Saved;
        bodies.push(body);
        return body.accepts_findings
          ? HttpResponse.json({ data: row() })
          : refuse(422, "Os textos parecem ter um telefone.", "accepts_findings", "validation_error");
      }),
    );
    const reachTheEnd = async () => {
      await userEvent.click(sheet.getByRole("checkbox", { name: checkLabel }));
      await nextStep(sheet, "Onde aparece");
      await nextStep(sheet, "Quem vê no catálogo");
      await nextStep(sheet, "Autorização do proprietário");
      const partners = sheet.getByRole("checkbox", { name: partnersLabel });
      if (partners.getAttribute("aria-checked") !== "true") await userEvent.click(partners);
      await nextStep(sheet, "Como os outros vão ver");
      await press("Pôr no catálogo", sheet);
    };
    await reachTheEnd();
    expect(await sheet.findByText("Os textos parecem ter um telefone.")).toBeVisible();
    expect(sheet.getByRole("checkbox", { name: checkLabel })).not.toBeChecked();
    expect(sheet.getByText("Etapa 1 de 5")).toBeInTheDocument();
    await reachTheEnd();
    await waitFor(() => expect(bodies.map(({ accepts_findings }) => accepts_findings)).toEqual([false, true]));
  });
});

describe("what was not seen", () => {
  it("goes on only with the data of the property on the screen", async () => {
    serveDesk({ others: [row(neverOffered)], opened: draft(neverOffered) });
    let isDown = true;
    server.use(http.get("*/api/properties/:id", () => (isDown ? refuse(500) : HttpResponse.json({ data: flat }))));
    renderAs(<OffersPage />);
    await press("Pôr um imóvel");
    await press(/^Escolher/, await sheetOf("Pôr um imóvel"));
    const sheet = await sheetOf("Conferir textos e fotos");
    await userEvent.click(await sheet.findByRole("checkbox", { name: checkLabel }));
    await press("Continuar", sheet);
    expect(await sheet.findByText(/Os dados do imóvel ainda não apareceram/)).toBeInTheDocument();
    expect(sheet.getByText(/^Etapa 1 de/)).toBeInTheDocument();
    isDown = false;
    await press("Tentar novamente", sheet);
    await sheet.findByText("Tipo");
    await nextStep(sheet, "Onde aparece");
  });

  it("does not offer a photo that did not open, nor counts it as seen", async () => {
    const { sent, sheet } = await openNew();
    fireEvent.error(sheet.getByRole("img", { name: "Foto 2 de 2" }));
    expect(await sheet.findByText(/^A foto 2 não abriu, e não aparece para os outros se você salvar assim\./)).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("checkbox", { name: checkLabel }));
    await nextStep(sheet, "Onde aparece");
    await userEvent.click(sheet.getByRole("checkbox", { name: "No catálogo" }));
    await press("Salvar e pôr no site", sheet);
    await waitFor(() => expect(sent).toHaveLength(1));
    const [opened] = draft().photos;
    expect(sent[0].body).toMatchObject({
      photos: [{ photo_id: opened.photo_id, caption: opened.caption }],
      seen_photo_ids: [opened.photo_id],
    });
  });

  it("says in the last step that the chosen photos did not open", async () => {
    const { sheet } = await openNew();
    fireEvent.error(sheet.getByRole("img", { name: "Foto 1 de 2" }));
    fireEvent.error(sheet.getByRole("img", { name: "Foto 2 de 2" }));
    await userEvent.click(sheet.getByRole("checkbox", { name: checkLabel }));
    await nextStep(sheet, "Onde aparece");
    await nextStep(sheet, "Quem vê no catálogo");
    await nextStep(sheet, "Autorização do proprietário");
    await userEvent.click(sheet.getByRole("checkbox", { name: partnersLabel }));
    await nextStep(sheet, "Como os outros vão ver");
    expect(await sheet.findByText(/as fotos escolhidas não abriram, e ficam de fora se você salvar assim\./)).toBeInTheDocument();
  });
});

describe("who sees it", () => {
  it("finds a broker by the whole CRECI, says it, and comes back to the number", async () => {
    const { sent } = serveDesk({ offered: [row()] });
    renderAs(<OffersPage />);
    await press("Mais ações de IM-0042");
    await press(/^Quem vê/);
    const sheet = await sheetOf("Quem vê no catálogo");
    await userEvent.click(await sheet.findByRole("radio", { name: "Só quem eu escolher" }));
    await press("Salvar", sheet);
    expect(await sheet.findByText("Adicione pelo menos um corretor.")).toBeInTheDocument();
    await addReader(sheet, "99999");
    expect(await sheet.findByText("Não encontramos este CRECI no catálogo. Confira o número com a pessoa.")).toBeInTheDocument();
    await userEvent.clear(sheet.getByRole("textbox", { name: "Número do CRECI" }));
    await addReader(sheet, "22222-J");
    expect(await sheet.findByText("Carla Fictícia · CRECI-GO 22222-J")).toBeInTheDocument();
    expect(sheet.getByText("Carla Fictícia entrou na lista.")).toBeInTheDocument();
    expect(sheet.getByRole("textbox", { name: "Número do CRECI" })).toHaveFocus();
    expect(sheet.getByRole("textbox", { name: "Número do CRECI" })).toHaveValue("");
    await press("Salvar", sheet);
    await waitFor(() => expect(sent).toHaveLength(1));
    // Only this block changes: the texts and the photos go as they were checked.
    expect(sent[0].body).toMatchObject({
      audience: "chosen",
      readers: [{ number: "22222-J", state: "GO" }],
      description: "Sol da manhã.",
      is_checked: true,
      keeps_new_photos: true,
      confirms_partners: false,
    });
  });

  it("warns that who leaves loses the address, and the focus goes to the next name", async () => {
    const opened = draft({ audience: "chosen", readers: [bruno, carla], reader_count: 2, has_askers: true });
    serveDesk({ offered: [row({ audience: "chosen", reader_count: 2 })], opened });
    renderAs(<OffersPage />);
    expect(await screen.findByText("2 corretores")).toBeInTheDocument();
    await press("Mais ações de IM-0042");
    await press(/^Quem vê/);
    const sheet = await sheetOf("Quem vê no catálogo");
    const warning = /Quem sair da lista perde agora o acesso ao endereço/;
    await sheet.findByText("Bruno Inventado · CRECI-GO 11111");
    expect(sheet.queryByText(warning)).not.toBeInTheDocument();
    await press("Tirar Bruno Inventado", sheet);
    expect(sheet.getByText(warning)).toBeInTheDocument();
    await waitFor(() => expect(sheet.getByRole("button", { name: "Tirar Carla Fictícia" })).toHaveFocus());
    await press("Tirar Carla Fictícia", sheet);
    await waitFor(() => expect(sheet.getByRole("textbox", { name: "Número do CRECI" })).toHaveFocus());
  });

  it("sends a company back with its J, and does not take it for the person of the same number", async () => {
    const person = { ...bruno, creci: { ...carla.creci, is_company: false } };
    const opened = draft({ audience: "chosen", readers: [person, carla], reader_count: 2, has_askers: true });
    const { sent } = serveDesk({ offered: [row({ audience: "chosen", reader_count: 2 })], opened });
    renderAs(<OffersPage />);
    await press("Mais ações de IM-0042");
    await press(/^Quem vê/);
    const sheet = await sheetOf("Quem vê no catálogo");
    await sheet.findByText("Carla Fictícia · CRECI-GO 22222-J");
    await press("Tirar Bruno Inventado", sheet);
    expect(sheet.getByText(/Quem sair da lista perde agora o acesso ao endereço/)).toBeInTheDocument();
    await press("Salvar", sheet);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({ readers: [{ number: "22222-J", state: "GO" }] });
  });

  it("refuses a number that was typed and not added, and never loses it", async () => {
    const opened = draft({ audience: "chosen", readers: [bruno], reader_count: 1 });
    const { sent } = serveDesk({ offered: [row({ audience: "chosen", reader_count: 1 })], opened });
    renderAs(<OffersPage />);
    await press("Mais ações de IM-0042");
    await press(/^Quem vê/);
    const sheet = await sheetOf("Quem vê no catálogo");
    const number = await sheet.findByRole("textbox", { name: "Número do CRECI" });
    await userEvent.selectOptions(sheet.getByRole("combobox", { name: "Estado (UF)" }), "GO");
    await userEvent.type(number, "22222-J");
    await press("Salvar", sheet);
    expect(await sheet.findByText("Toque em Adicionar para pôr este CRECI na lista, ou apague o número.")).toBeInTheDocument();
    expect(number).toHaveValue("22222-J");
    expect(sent).toEqual([]);
    await press("Adicionar", sheet);
    expect(await sheet.findByText("Carla Fictícia entrou na lista.")).toBeInTheDocument();
    await press("Salvar", sheet);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({ readers: [{ number: "11111" }, { number: "22222-J" }] });
    expect(sent[0].body).not.toHaveProperty("creci");
  });

  it("shows a refusal about a text that is not in the open block", async () => {
    serveDesk({ offered: [row()] });
    server.use(http.put("*/api/catalogue/desk/:id", () => refuse(422, "Uma das fotos não está mais no imóvel.", "photos", "validation_error")));
    renderAs(<OffersPage />);
    await press("Mais ações de IM-0042");
    await press(/^Quem vê/);
    const sheet = await sheetOf("Quem vê no catálogo");
    await sheet.findByRole("radio", { name: "Todos os corretores do catálogo" });
    await press("Salvar", sheet);
    expect(await sheet.findByText("Uma das fotos não está mais no imóvel.")).toBeVisible();
  });

  it("opens the texts too while they wait to be checked", async () => {
    const holds = ["not_checked" as const];
    serveDesk({ offered: [row({ is_shown: false, holds })], opened: draft({ is_shown: false, holds }) });
    renderAs(<OffersPage />);
    await press("Mais ações de IM-0042");
    await press(/^Quem vê/);
    const sheet = await sheetOf("Quem vê no catálogo");
    expect(await sheet.findByRole("checkbox", { name: checkLabel })).not.toBeChecked();
  });
});

describe("two tabs and lost answers", () => {
  async function saveReaders() {
    await press("Mais ações de IM-0042");
    await press(/^Quem vê/);
    const sheet = await sheetOf("Quem vê no catálogo");
    await sheet.findByRole("radio", { name: "Todos os corretores do catálogo" });
    await press("Salvar", sheet);
    return sheet;
  }

  it("refuses what somebody changed in another tab, and starts over with what is there now", async () => {
    const { sent, state } = serveDesk({ offered: [row()] });
    renderAs(<OffersPage />);
    await press("Mais ações de IM-0042");
    await press(/^Quem vê/);
    const sheet = await sheetOf("Quem vê no catálogo");
    await sheet.findByRole("radio", { name: "Todos os corretores do catálogo" });
    state.opened = draft({ version: 4, audience: "chosen", readers: [bruno], reader_count: 1 });
    await press("Salvar", sheet);
    await press("Recarregar", sheet);
    expect(await sheet.findByText("Bruno Inventado · CRECI-GO 11111")).toBeInTheDocument();
    await press("Salvar", sheet);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1].body).toMatchObject({ version: 4, audience: "chosen" });
  });

  it("does not say that it failed when the answer is lost, and keeps the sheet", async () => {
    serveDesk({ offered: [row()] });
    server.use(http.put("*/api/catalogue/desk/:id", () => HttpResponse.error()));
    renderAs(<OffersPage />);
    const sheet = await saveReaders();
    expect(await sheet.findByText(/Não deu para confirmar se o imóvel foi para o catálogo/)).toBeInTheDocument();
  });

  it("says the same of taking out, and the row stays", async () => {
    serveDesk({ offered: [row()] });
    server.use(http.delete("*/api/catalogue/desk/:id", () => HttpResponse.error()));
    renderAs(<OffersPage />);
    await press("Mais ações de IM-0042");
    await press(/^Tirar do catálogo/);
    await press("Tirar do catálogo", within(await screen.findByRole("alertdialog")));
    expect(await screen.findByText(/Não deu para confirmar se o imóvel saiu do catálogo/)).toBeInTheDocument();
    expect(screen.queryByText("Imóvel fora do catálogo.")).not.toBeInTheDocument();
  });
});

describe("the list", () => {
  it("takes out only of the catalogue, and the focus goes to the next row", async () => {
    const { sent } = serveDesk({ offered: [row({ is_on_site: true }), house] });
    renderAs(<OffersPage />);
    await press("Mais ações de IM-0042");
    await userEvent.click(screen.getByRole("button", { name: "Tirar do catálogo IM-0042" }));
    const question = within(await screen.findByRole("alertdialog"));
    expect(question.getByText(/Ele continua no seu site\./)).toBeInTheDocument();
    await press("Tirar do catálogo", question);
    expect(await screen.findByText("Imóvel fora do catálogo.")).toBeInTheDocument();
    expect(sent).toEqual([{ what: "take out", body: "3" }]);
    await waitFor(() => expect(screen.getByText("Casa Exemplo").closest("li")).toHaveFocus());
  });

  it("says why each one is out, with the way to solve it", async () => {
    serveDesk({ offered: [row({ is_shown: false, holds: ["no_authorization", "no_price", "held"] })] });
    renderAs(<OffersPage />);
    expect(await screen.findByText("Fora: sem autorização de venda")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver autorização de IM-0042" })).toHaveAttribute("href", `/imoveis/${flat.id}#autorizacao`);
    await press(/^e mais 2/);
    expect(screen.getByRole("link", { name: "Informar preço de IM-0042" })).toBeVisible();
    expect(screen.getByText("Fora: em análise pelo Imobflix")).toBeVisible();
  });

  it("confirms another authorization alone, and never with the mark already there", async () => {
    const holds = ["partners_not_confirmed" as const];
    const { sent } = serveDesk({ offered: [row({ is_shown: false, holds })], opened: draft({ is_shown: false, holds }) });
    renderAs(<OffersPage />);
    await press(/^Confirmar/);
    const sheet = await sheetOf("Autorização do proprietário");
    expect(await sheet.findByText(/Os endereços liberados com a autorização anterior foram encerrados/)).toBeInTheDocument();
    await press("Confirmar", sheet);
    expect(await sheet.findByText("Confirme na autorização assinada antes de pôr no catálogo.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.click(sheet.getByRole("checkbox", { name: partnersLabel }));
    await press("Confirmar", sheet);
    await waitFor(() => expect(sent[0]?.body).toMatchObject({ confirms_partners: true, audience: "everyone" }));
  });

  it("says who leaves the list before another authorization is confirmed", async () => {
    const chosen = { audience: "chosen" as const, reader_count: 2, is_shown: false, holds: ["partners_not_confirmed" as const] };
    const { sent } = serveDesk({ offered: [row(chosen)], opened: draft({ ...chosen, readers: [bruno], absent_readers: 1 }) });
    renderAs(<OffersPage />);
    await press(/^Confirmar/);
    const sheet = await sheetOf("Autorização do proprietário");
    expect(await sheet.findByText(/1 corretor que você escolheu não participa do catálogo agora/)).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("checkbox", { name: partnersLabel }));
    await press("Confirmar", sheet);
    await waitFor(() => expect(sent[0]?.body).toMatchObject({ readers: [{ number: "11111", state: "GO" }], confirms_partners: true }));
  });

  it("asks who sees it first, when none of the chosen ones takes part any more", async () => {
    const chosen = { audience: "chosen" as const, reader_count: 2, is_shown: false, holds: ["partners_not_confirmed" as const] };
    const { sent } = serveDesk({ offered: [row(chosen)], opened: draft({ ...chosen, readers: [], absent_readers: 2 }) });
    renderAs(<OffersPage />);
    await press(/^Confirmar/);
    const sheet = await sheetOf("Autorização do proprietário");
    expect(await sheet.findByRole("heading", { level: 3, name: "Quem vê no catálogo" })).toBeInTheDocument();
    await press("Continuar", sheet);
    expect(await sheet.findByText("Adicione pelo menos um corretor.")).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("radio", { name: "Todos os corretores do catálogo" }));
    await nextStep(sheet, "Autorização do proprietário");
    await userEvent.click(sheet.getByRole("checkbox", { name: partnersLabel }));
    await press("Confirmar", sheet);
    await waitFor(() => expect(sent[0]?.body).toMatchObject({ audience: "everyone", readers: [], confirms_partners: true }));
  });

  it("says why there is nothing to confirm when the authorization ended meanwhile", async () => {
    const offered = [row({ is_shown: false, holds: ["partners_not_confirmed"] })];
    serveDesk({ offered, opened: draft({ is_shown: false, holds: ["no_authorization"] }) });
    renderAs(<OffersPage />);
    await press(/^Confirmar/);
    const sheet = await sheetOf("Autorização do proprietário");
    expect(await sheet.findByText("Não dá para confirmar agora: sem autorização de venda.")).toBeInTheDocument();
    expect(sheet.getByRole("link", { name: "Abrir autorização" })).toHaveAttribute("href", `/imoveis/${flat.id}#autorizacao`);
    expect(sheet.queryByRole("button", { name: "Confirmar" })).not.toBeInTheDocument();
    expect(sheet.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("tells what changed in the property since the last check", async () => {
    serveDesk({ offered: [row()], opened: draft({ has_changed_text: true, property_description: "Texto novo.", new_photos: 2 }) });
    renderAs(<OffersPage />);
    await press("Mais ações de IM-0042");
    await press(/^Conferir textos e fotos/);
    const sheet = await sheetOf("Conferir textos e fotos");
    expect(await sheet.findByText(/O texto do imóvel mudou depois que você conferiu\./)).toBeInTheDocument();
    expect(sheet.getByText(/2 fotos novas ainda não aparecem para os outros\./)).toBeInTheDocument();
  });

  it("warns in the last 7 days of the authorization", async () => {
    const day = businessDate(7);
    serveDesk({ offered: [row({ authorization_ends_on: day }), { ...house, authorization_ends_on: businessDate(8) }] });
    renderAs(<OffersPage />);
    expect(await screen.findByText(`Sai do catálogo em ${formatDay(day)}, quando a autorização vence.`)).toBeInTheDocument();
    expect(screen.getAllByText(/Sai do catálogo em/)).toHaveLength(1);
  });

  it("only reads without the permission to change", async () => {
    serveDesk({ offered: [row({ ...waiting })] });
    renderAs(<OffersPage />, { permissions: ["property:read"] });
    expect(await screen.findByText("O titular ou um administrador precisa confirmar.")).toBeInTheDocument();
    for (const name of [/Pôr um imóvel/, /Tirar do catálogo/, /Quem vê/, /Confirmar/]) {
      expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    }
  });
});

describe("after a restore", () => {
  it("does not hide that it could not read the ones that wait", async () => {
    serveDesk({ offered: [row(waiting)] });
    let fails = true;
    server.use(
      http.get("*/api/catalogue/desk", ({ request }) => {
        if (fails && new URL(request.url).searchParams.get("per_page") === "100") return refuse(500);
      }),
    );
    renderAs(<OffersPage />);
    expect(await screen.findByText(/Não foi possível carregar os imóveis que esperam você confirmar\./)).toBeInTheDocument();
    fails = false;
    await press("Tentar novamente");
    expect(await screen.findByRole("region", { name: /Confirme os seus imóveis/ })).toBeInTheDocument();
  });

  const chosen = { ...house, ...waiting, audience: "chosen" as const, reader_count: 2 };

  it("confirms together only the ones to everybody", async () => {
    const { sent } = serveDesk({ offered: [row(waiting), chosen] });
    renderAs(<OffersPage />);
    const block = within(await screen.findByRole("region", { name: "Confirme os seus imóveis para voltarem ao catálogo" }));
    expect(block.getByText(/cópia de segurança de 09\/01\/2027, às 03:00/)).toBeInTheDocument();
    await press("Confirmar o imóvel", block);
    await waitFor(() => expect(sent).toEqual([{ what: "confirm all", body: { offers: [{ property_id: flat.id, version: 3 }] } }]));
    expect(await screen.findByText("Imóvel confirmado.")).toBeInTheDocument();
    await waitFor(() => expect(block.queryByRole("button", { name: "Confirmar o imóvel" })).not.toBeInTheDocument());
    expect(block.getByText("Só para quem você escolheu (1)")).toBeInTheDocument();
  });

  it("confirms one to chosen brokers alone, with every name and who was left", async () => {
    const opened = draft({ ...chosen, readers: [bruno, carla] });
    const { sent } = serveDesk({ offered: [chosen], opened });
    renderAs(<OffersPage />);
    const block = within(await screen.findByRole("region", { name: /Confirme os seus imóveis/ }));
    await press("Conferir IM-0043", block);
    const sheet = await sheetOf("Quem vê o IM-0043?");
    expect(await sheet.findByText("Carla Fictícia · CRECI-GO 22222-J")).toBeInTheDocument();
    await press("Tirar Bruno Inventado", sheet);
    await press("Confirmar com 1 corretor", sheet);
    await waitFor(() =>
      expect(sent).toEqual([{ what: "confirm readers", body: { version: 3, readers: [{ number: "22222-J", state: "GO" }] } }]),
    );
  });
});

describe("in the record of the property", () => {
  const section = (property = flat) => <CatalogueSection id="catalogo" title="Catálogo" property={property} />;

  it("says who sees it, and leads to the list", async () => {
    serveDesk({ offered: [row()] });
    renderAs(section());
    expect(await screen.findByText("Quem vê: todos os corretores.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir em Meus no catálogo" })).toHaveAttribute("href", "/imoveis/catalogo/meus");
  });

  it("reads it again after a change of the property in the same page", async () => {
    const { state } = serveDesk({ offered: [row()] });
    const Changing = () => {
      const [version, setVersion] = useState(flat.version);
      return (
        <>
          <button onClick={() => setVersion(version + 1)}>Vender</button>
          {section({ ...flat, version })}
        </>
      );
    };
    renderAs(<Changing />);
    await screen.findByText("Quem vê: todos os corretores.");
    state.offered = [];
    await press("Vender");
    expect(await screen.findByText("Este imóvel não está no catálogo.")).toBeInTheDocument();
  });

  it.each([
    ["with the catalogue off", flat, { catalogue_enabled: false }],
    ["for a property only for rent", { ...flat, purpose: "rent" as const }, {}],
  ])("asks nothing and shows nothing %s", async (_when, property, user) => {
    const asked: string[] = [];
    server.events.on("request:start", ({ request }) => void asked.push(request.url));
    const { container } = renderAs(section(property), user);
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(container.textContent).toBe("");
    expect(asked).toEqual([]);
    server.events.removeAllListeners("request:start");
  });

  it("shows nothing to an account that does not take part", async () => {
    server.use(http.get("*/api/catalogue/desk", () => refuse(404)));
    renderAs(section());
    await waitFor(() => expect(screen.queryByRole("heading", { name: "Catálogo" })).not.toBeInTheDocument());
  });
});
