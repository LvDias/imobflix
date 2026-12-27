import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { ApiError } from "@/lib/api/client";
import { FollowUpItem } from "./follow-up-item";
import { FollowUpProvider, NewFollowUpButton, NewVisitButton, type FollowUp, type FollowUpSource } from "./follow-ups";
import type { PropertySlots } from "./property-slots";
import { ana, bia, refusal, renderSignedIn, serveMembers } from "./test-support";

const visit: FollowUp = {
  id: "visita",
  action: "Visita: Casa Exemplo",
  due_on: "2026-12-22",
  due_time: "14:00:00",
  contact: { id: "bia", name: "Bia Inventada" },
  assignee: ana,
  visit: { property_id: "imovel", property_code: "IM-0042", note: "Chave na portaria" },
};
const seen = {
  action: "Visita: Casa Exemplo",
  due_on: "2026-12-22",
  due_time: "14:00",
  assignee_id: "membro-ana",
  contact_id: "bia",
  deal_id: null,
  visit: { property_id: "imovel", note: "Chave na portaria" },
};

const Search: PropertySlots["Search"] = ({ onPick, takesRent, ref }) => (
  <>
    <input ref={ref} aria-label="Buscar imóvel" />
    <button
      type="button"
      onClick={() =>
        onPick({
          id: "sala",
          code: "IM-0043",
          title: takesRent ? "Sala para alugar" : "Outra",
          use: null,
          type: "Sala",
          sale_price_cents: null,
          listing: null,
        })
      }
    >
      Sala para alugar
    </button>
  </>
);

function open({
  change = {},
  item = visit,
  on = true,
  ...provider
}: { change?: Partial<FollowUpSource>; item?: FollowUp; on?: boolean } & Partial<React.ComponentProps<typeof FollowUpProvider>> = {}) {
  const source: FollowUpSource = {
    searchContacts: async () => [bia],
    openDeals: async () => [],
    create: async () => {},
    update: async () => {},
    complete: async () => {},
    remove: async () => {},
    reload: async () => {},
    ...change,
  };
  return renderSignedIn(
    <FollowUpProvider source={source} PropertySearch={Search} {...provider}>
      <NewFollowUpButton />
      <NewVisitButton />
      <ul>
        <FollowUpItem followUp={item} headingRef={{ current: null }} />
      </ul>
      <Toaster />
    </FollowUpProvider>,
    ["customer:read", "property:read"],
    "individual",
    true,
    false,
    false,
    on || undefined,
  );
}

const press = (name: string | RegExp) => userEvent.click(screen.getByRole("button", { name }));
const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
const setTime = (time: string) => fireEvent.change(screen.getByLabelText("Horário"), { target: { value: time } });

async function openResult() {
  await press("Concluir: Visita: Casa Exemplo");
  return within(await screen.findByRole("dialog", { name: "Como foi a visita?" }));
}

describe("visits", () => {
  beforeEach(() => {
    vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
    vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
    serveMembers();
    return () => vi.useRealTimers();
  });

  it("shows the place, the note and the link of the property", () => {
    open();
    const row = within(screen.getByRole("listitem"));
    expect(row.getByText("Casa Exemplo")).toBeInTheDocument();
    expect(row.getByText("Visita")).toBeInTheDocument();
    expect(row.getByText("Chave na portaria")).toBeInTheDocument();
    expect(row.getByRole("link", { name: "Ver imóvel IM-0042" })).toHaveAttribute("href", "/imoveis/imovel");
  });

  it("has no link to a property that was removed or is not seen", () => {
    open({ item: { ...visit, visit: { property_id: "imovel", property_code: null } } });
    expect(screen.getByText("Casa Exemplo")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^Ver imóvel/ })).not.toBeInTheDocument();
  });

  it("does not offer a visit while they are turned off", () => {
    open({ on: false });
    expect(screen.getByRole("button", { name: "Novo follow-up" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Marcar visita" })).not.toBeInTheDocument();
  });

  it("goes on as a visit after they are turned off: the hour is required, and nothing removes it", async () => {
    open({ on: false });
    await press("Editar: Visita: Casa Exemplo");
    await screen.findByRole("dialog", { name: "Editar visita" });
    expect(screen.getByLabelText("Horário")).toHaveValue("14:00");
    // Not the help of a plain follow-up, which asks for the property of a visit.
    expect(screen.getByLabelText("Imóvel ou lugar")).toHaveAccessibleDescription("");
    expect(screen.getByRole("button", { name: "Cancelar visita" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover follow-up" })).not.toBeInTheDocument();
  });

  it("asks for the place and the hour, and saves a typed place", async () => {
    const create = vi.fn(async () => {});
    open({ change: { create }, fixed: { contact: bia } });
    await press("Marcar visita");
    await screen.findByRole("dialog", { name: "Marcar visita" });
    expect(await screen.findByRole("radio", { name: "Ana Exemplo (você)" })).toBeChecked();
    await press("Salvar");
    expect(await screen.findByText("Escolha um imóvel ou escreva o lugar da visita.")).toBeInTheDocument();
    expect(screen.getByText("Informe o horário da visita.")).toBeInTheDocument();
    expect(create).not.toHaveBeenCalled();
    await userEvent.type(screen.getByLabelText("Imóvel ou lugar"), "Rua Inventada, 10");
    await press("Amanhã");
    setTime("10:30");
    await userEvent.type(screen.getByLabelText("Observação (opcional)"), "Levar a trena");
    await press("Salvar");
    await closed();
    expect(create).toHaveBeenCalledExactlyOnceWith(
      {
        action: "Visita: Rua Inventada, 10",
        due_on: "2026-12-23",
        due_time: "10:30",
        assignee_id: "membro-ana",
        contact_id: "bia",
        deal_id: null,
        visit: { property_id: null, note: "Levar a trena" },
      },
      expect.any(String),
    );
    expect(await screen.findByText("Visita salva para 23/12/2026.")).toBeInTheDocument();
  });

  it("takes a property, also one only for rent, and typing another place undoes the link", async () => {
    const create = vi.fn(async () => {});
    open({ change: { create }, fixed: { contact: bia } });
    await press("Marcar visita");
    await screen.findByRole("dialog", { name: "Marcar visita" });
    await press("Escolher um imóvel cadastrado");
    expect(screen.getByLabelText("Buscar imóvel")).toHaveFocus();
    await press("Sala para alugar");
    const place = screen.getByLabelText("Imóvel ou lugar");
    expect(place).toHaveValue("Sala para alugar");
    expect(place).toHaveFocus();
    expect(screen.getByText("Imóvel cadastrado: IM-0043")).toBeInTheDocument();
    await userEvent.type(place, " 2");
    expect(screen.queryByText("Imóvel cadastrado: IM-0043")).not.toBeInTheDocument();
    await press("Escolher um imóvel cadastrado");
    await press("Sala para alugar");
    await press("Hoje");
    setTime("16:00");
    expect(await screen.findByRole("radio", { name: "Ana Exemplo (você)" })).toBeChecked();
    await press("Salvar");
    await closed();
    expect(create).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ action: "Visita: Sala para alugar", visit: { property_id: "sala", note: null } }),
      expect.any(String),
    );
  });

  it("starts with the property of the deal, and says in the place why it was refused", async () => {
    const message = "Este imóvel não está mais disponível. Escolha outro ou escreva o lugar.";
    const create = vi.fn(() => Promise.reject(refusal(422, "property_id", message)));
    open({
      change: { create },
      fixed: { contact: bia, deal: { id: "negocio", property_title: "Casa do Negócio" } },
      visitAt: { action: "Casa do Negócio", visit: { property_id: "imovel", property_code: "IM-0042" } },
    });
    await press("Marcar visita");
    const place = await screen.findByLabelText("Imóvel ou lugar");
    expect(place).toHaveValue("Casa do Negócio");
    expect(screen.getByText("Imóvel cadastrado: IM-0042")).toBeInTheDocument();
    expect(await screen.findByRole("radio", { name: "Ana Exemplo (você)" })).toBeChecked();
    await press("Amanhã");
    setTime("10:00");
    await press("Salvar");
    await waitFor(() => expect(place).toHaveAccessibleDescription(message));
    await press("Tirar o vínculo");
    expect(place).toHaveValue("Casa do Negócio");
    expect(screen.queryByText("Imóvel cadastrado: IM-0042")).not.toBeInTheDocument();
  });

  it("is rescheduled with what was seen", async () => {
    const update = vi.fn(async () => {});
    open({ change: { update } });
    await press("Editar: Visita: Casa Exemplo");
    await screen.findByRole("dialog", { name: "Editar visita" });
    expect(screen.getByLabelText("Imóvel ou lugar")).toHaveValue("Casa Exemplo");
    expect(screen.queryByRole("button", { name: "Remover follow-up" })).not.toBeInTheDocument();
    setTime("15:00");
    await press("Salvar");
    await closed();
    expect(update).toHaveBeenCalledExactlyOnceWith("visita", { ...seen, due_time: "15:00" }, seen);
  });

  it("is cancelled from the edit, and stays in the history", async () => {
    const complete = vi.fn(async () => {});
    open({ change: { complete } });
    await press("Editar: Visita: Casa Exemplo");
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar visita" }));
    const sheet = within(await screen.findByRole("dialog", { name: "Como foi a visita?" }));
    expect(sheet.getByRole("radio", { name: "Foi cancelada" })).toBeChecked();
    await userEvent.type(sheet.getByLabelText("Conte em poucas palavras (opcional)"), "Choveu");
    await press("Salvar resultado");
    await closed();
    expect(complete).toHaveBeenCalledExactlyOnceWith("visita", { visit_outcome: "cancelled", text: "Choveu", seen });
  });

  it("asks what happened, and then opens a plain follow-up without a text", async () => {
    const complete = vi.fn(async () => {});
    open({ change: { complete } });
    const sheet = await openResult();
    for (const radio of sheet.getAllByRole("radio")) expect(radio).not.toBeChecked();
    await press("Salvar resultado");
    expect(await screen.findByText("Diga o que aconteceu com a visita.")).toBeInTheDocument();
    expect(complete).not.toHaveBeenCalled();
    await userEvent.click(sheet.getByRole("radio", { name: "Aconteceu" }));
    await userEvent.click(sheet.getByRole("checkbox", { name: "Criar o próximo follow-up" }));
    await press("Salvar resultado");
    await screen.findByRole("dialog", { name: "Novo follow-up" });
    expect(complete).toHaveBeenCalledExactlyOnceWith("visita", { visit_outcome: "happened", seen });
    expect(screen.getByLabelText("O que fazer?")).toHaveValue("");
    expect(await screen.findByText("Resultado da visita salvo.")).toBeInTheDocument();
  });

  it("does not take as happened a visit of a day to come, and takes the other results", async () => {
    const complete = vi.fn(async () => {});
    open({ change: { complete }, item: { ...visit, due_on: "2026-12-23" } });
    const sheet = await openResult();
    await userEvent.click(sheet.getByRole("radio", { name: "Aconteceu" }));
    await press("Salvar resultado");
    expect(await screen.findByText("O dia desta visita ainda não chegou. Se ela já aconteceu, corrija a data antes.")).toBeInTheDocument();
    expect(complete).not.toHaveBeenCalled();
    await userEvent.click(sheet.getByRole("radio", { name: "Não aconteceu" }));
    await press("Salvar resultado");
    await closed();
    expect(complete).toHaveBeenCalledOnce();
  });

  it("keeps the result that was typed when the visit was rescheduled elsewhere", async () => {
    const message = "Este follow-up mudou em outro lugar.";
    const changed = new ApiError(new Response(null, { status: 409 }), { error: { code: "refused", field: null, message } });
    const reload = vi.fn(async () => {});
    open({ change: { reload, complete: () => Promise.reject(changed) } });
    const sheet = await openResult();
    await userEvent.click(sheet.getByRole("radio", { name: "Não aconteceu" }));
    await userEvent.type(sheet.getByLabelText("Conte em poucas palavras (opcional)"), "Não veio");
    await press("Salvar resultado");
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(sheet.getByLabelText("Conte em poucas palavras (opcional)")).toHaveValue("Não veio");
    expect(reload).toHaveBeenCalled();
  });

  it("says that the result may be saved when no answer came", async () => {
    open({ change: { complete: () => Promise.reject(new Error("rede")) } });
    const sheet = await openResult();
    await userEvent.click(sheet.getByRole("radio", { name: "Aconteceu" }));
    await press("Salvar resultado");
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se o resultado da visita foi salvo. Verifique sua conexão e toque de novo em Salvar resultado, sem mudar nada: não vai repetir.",
    );
  });

  it("closes when the result sent again was already saved, and does not say that the text was lost", async () => {
    const complete = vi.fn(() => Promise.reject(refusal(409)));
    complete.mockImplementationOnce(() => Promise.reject(new Error("rede")));
    open({ change: { complete } });
    const sheet = await openResult();
    await userEvent.click(sheet.getByRole("radio", { name: "Aconteceu" }));
    await userEvent.type(sheet.getByLabelText("Conte em poucas palavras (opcional)"), "Gostou");
    await press("Salvar resultado");
    await screen.findByRole("alert");
    await press("Salvar resultado");
    await closed();
    expect(complete.mock.calls).toEqual(Array(2).fill(["visita", { visit_outcome: "happened", text: "Gostou", seen }]));
    expect(await screen.findByText("Este follow-up já foi concluído ou mudou em outro lugar. Confira na lista.")).toBeInTheDocument();
    expect(screen.queryByText(/O que você digitou não foi salvo/)).not.toBeInTheDocument();
  });
});
