import { useRef, useState } from "react";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { localDateTime } from "./dates";
import { historyText, type HistoryChange } from "./history-text";
import { refusal, renderSignedIn } from "./test-support";
import { Timeline, type TimelineEntry, type TimelinePlace } from "./timeline";

const hour = 3_600_000;
const at = (hoursAgo: number) => new Date(Date.now() - hoursAgo * hour).toISOString();
const note: TimelineEntry = {
  id: "nota",
  type: "record",
  version: 3,
  kind: "note",
  occurred_at: at(72),
  author: "Ana Exemplo",
  text: "Gosta de varanda.\nVer https://exemplo.com",
  can_edit: true,
};
const proposal: TimelineEntry = {
  id: "proposta",
  type: "record",
  version: 1,
  kind: "proposal",
  occurred_at: at(48),
  author: "Caio Teste",
  amount_cents: 35000000,
  can_edit: false,
  deal: { id: "negocio", property_title: "Apartamento Exemplo" },
};
const move: TimelineEntry = {
  id: "etapa",
  type: "history",
  occurred_at: at(24),
  change: { kind: "stage_changed", from: "Visita", to: "Proposta" },
};
const call: TimelineEntry = { ...note, id: "ligacao", kind: "call", occurred_at: at(96), text: null };

type Actions = Pick<React.ComponentProps<typeof Timeline>, "onSave" | "onRemove">;

function Example({
  first,
  more,
  place = "contact",
  onSave = vi.fn(),
  onRemove = async () => {},
  current = first,
  reloaded,
}: { first: TimelineEntry[]; more?: TimelineEntry[]; place?: TimelinePlace; current?: TimelineEntry[]; reloaded?: Promise<void> } & Partial<Actions>) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [entries, setEntries] = useState(first);
  const [loaded, setLoaded] = useState(false);
  const fetchNextPage = async () => {
    setTimeout(() => {
      setEntries((shown) => [...shown, ...(more ?? [])]);
      setLoaded(true);
    }, 50);
    return {} as never;
  };
  return (
    <>
      <h2 ref={headingRef} tabIndex={-1}>
        Linha do tempo
      </h2>
      <Timeline
        place={place}
        entries={entries}
        headingRef={headingRef}
        query={{
          isLoadingError: false,
          isFetching: false,
          isFetchingNextPage: false,
          isFetchNextPageError: false,
          hasNextPage: more !== undefined && !loaded,
          refetch: async () => {
            await reloaded;
            setEntries(current);
            return { data: { rows: current } } as never;
          },
          fetchNextPage,
        }}
        onSave={onSave}
        onRemove={async (id, entry) => {
          await onRemove(id, entry);
          setEntries((shown) => shown.filter((entry) => entry.id !== id));
        }}
      />
      <Toaster />
    </>
  );
}

const row = (text: string | RegExp) => screen.getByText(text).closest("li");

describe("Timeline", () => {
  beforeEach(() => vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback)));

  it("titles each kind, keeps text plain and links the deal", () => {
    renderSignedIn(<Example first={[move, proposal, note]} />);
    expect(screen.getByText("Etapa: Visita → Proposta").closest("li")).toHaveTextContent("Sistema");
    expect(screen.getByText("Proposta: R$ 350.000,00")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Apartamento Exemplo" })).toHaveAttribute("href", "/negocios/negocio");
    expect(screen.getByText("Anotação")).toBeInTheDocument();
    expect(screen.getAllByRole("link")).toHaveLength(1);
    expect(screen.getAllByRole("heading", { level: 3 })).toHaveLength(3);
    expect(screen.getAllByRole("button", { name: /^(Editar|Remover)/ })).toHaveLength(2);
  });

  it("says a rental in its own words", () => {
    const entry = (change: HistoryChange) => historyText(change, { funnel: "rent" });
    expect(entry({ kind: "party_added", name: "Bia", role: "buyer" })).toBe("Participante adicionado: Bia (Inquilino)");
    expect(entry({ kind: "deal_closed" })).toBe("Negócio marcado como alugado");
    expect(entry({ kind: "deal_lost", reason: "bought_elsewhere" })).toBe("Negócio perdido: Alugou com outra pessoa");
    expect(historyText({ kind: "deal_closed" })).toBe("Negócio fechado");
  });

  it("calls a note a comment on a deal", () => {
    renderSignedIn(<Example first={[note]} place="deal" />);
    expect(screen.getByText("Comentário")).toBeInTheDocument();
  });

  it("loads more, without repeating an entry, and focuses the first new one", async () => {
    renderSignedIn(<Example first={[move, proposal]} more={[proposal, note]} />);
    await userEvent.click(screen.getByRole("button", { name: "Carregar mais" }));
    await waitFor(() => expect(row("Anotação")).toHaveFocus());
    expect(screen.getAllByText("Proposta: R$ 350.000,00")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: "Carregar mais" })).not.toBeInTheDocument();
  });

  it("removes after asking and moves the focus to the next entry, then to the heading", async () => {
    renderSignedIn(<Example first={[note, call]} />);
    const remove = async (name: RegExp) => {
      await userEvent.click(screen.getByRole("button", { name }));
      const dialog = await screen.findByRole("alertdialog", { name: "Remover este registro?" });
      await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    };
    await remove(/^Remover: Anotação/);
    await waitFor(() => expect(row("Ligação")).toHaveFocus());
    await remove(/^Remover: Ligação/);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Linha do tempo" })).toHaveFocus());
    expect(screen.getByText("Nada registrado ainda")).toBeInTheDocument();
  });

  it("keeps an entry that could not be removed", async () => {
    renderSignedIn(<Example first={[note]} onRemove={() => Promise.reject(refusal(403))} />);
    await userEvent.click(screen.getByRole("button", { name: /^Remover/ }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));
    expect(await screen.findByText("Você não tem permissão para fazer isso.")).toBeInTheDocument();
    expect(screen.getByText("Anotação")).toBeInTheDocument();
  });

  it("edits an entry, keeping the exact moment, and returns to its button", async () => {
    const onSave = vi.fn(async () => {});
    renderSignedIn(<Example first={[note]} onSave={onSave} />);
    await userEvent.click(screen.getByRole("button", { name: /^Editar/ }));
    const sheet = await screen.findByRole("dialog", { name: "Editar registro" });
    expect(within(sheet).getByLabelText("Data")).toHaveValue(localDateTime(note.occurred_at).date);
    await userEvent.type(within(sheet).getByLabelText("Detalhes"), "!");
    await userEvent.click(within(sheet).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.getByRole("button", { name: /^Editar/ })).toHaveFocus());
    expect(onSave).toHaveBeenCalledWith("nota", {
      version: 3,
      kind: "note",
      occurred_at: note.occurred_at,
      amount_cents: null,
      text: `${note.type === "record" ? note.text : ""}!`,
    });
  });

  it("offers the current version after a conflict, and saves with it", async () => {
    const current: TimelineEntry = { ...note, version: 4, text: "Outra pessoa escreveu" } as TimelineEntry;
    const onSave = vi.fn().mockRejectedValueOnce(refusal(409)).mockResolvedValue(undefined);
    renderSignedIn(<Example first={[note]} current={[current]} onSave={onSave} />);
    await userEvent.click(screen.getByRole("button", { name: /^Editar/ }));
    await userEvent.type(screen.getByLabelText("Detalhes"), "!");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(screen.getByLabelText("Detalhes")).toHaveValue("Outra pessoa escreveu"));
    await userEvent.type(screen.getByLabelText("Detalhes"), "!");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(2));
    expect(onSave).toHaveBeenLastCalledWith("nota", expect.objectContaining({ version: 4, text: "Outra pessoa escreveu!" }));
  });

  it("keeps the sheet opened after a reload that was left behind", async () => {
    let arrive = () => {};
    const reloaded = new Promise<void>((resolve) => (arrive = resolve));
    const onSave = vi.fn().mockRejectedValue(refusal(409));
    renderSignedIn(<Example first={[note, call]} onSave={onSave} reloaded={reloaded} />);
    await userEvent.click(screen.getByRole("button", { name: /^Editar: Anotação/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Recarregar" }));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await userEvent.click(screen.getByRole("button", { name: /^Editar: Ligação/ }));
    await userEvent.type(await screen.findByLabelText("Detalhes (opcional)"), "Digitando");
    await act(async () => arrive());
    expect(screen.getByLabelText("Detalhes (opcional)")).toHaveValue("Digitando");
  });

  it("closes the sheet when the entry is gone after a conflict", async () => {
    renderSignedIn(<Example first={[note]} current={[]} onSave={() => Promise.reject(refusal(409))} />);
    await userEvent.click(screen.getByRole("button", { name: /^Editar/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Recarregar" }));
    expect(await screen.findByText("Este registro não pode mais ser editado.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("names every change, never the fee", () => {
    const changes: [HistoryChange, string][] = [
      [{ kind: "deal_created" }, "Negócio criado"],
      [{ kind: "value_changed", from: 34000000, to: 35000000 }, "Valor: R$ 340.000,00 → R$ 350.000,00"],
      [{ kind: "value_changed", from: null, to: 100 }, "Valor: Não informado → R$ 1,00"],
      [{ kind: "assignee_added", name: "Ana" }, "Responsável adicionado: Ana"],
      [{ kind: "party_added", name: "Bia", role: "co_buyer" }, "Participante adicionado: Bia (Outro comprador)"],
      [{ kind: "deal_closed" }, "Negócio fechado"],
      [{ kind: "deal_lost", reason: "price" }, "Negócio perdido: Preço"],
      [{ kind: "deal_lost", reason: "other", text: "Mudou de cidade" }, "Negócio perdido: Mudou de cidade"],
      [{ kind: "deal_lost", reason: null }, "Negócio perdido"],
      [{ kind: "deal_reopened", reason: "Valor errado" }, "Negócio reaberto: Valor errado"],
      [{ kind: "ownership_requested", to: "agency" }, "Pedido para passar o cliente para a imobiliária"],
      [
        { kind: "ownership_answered", to: "broker", status: "refused" },
        "Pedido para passar o cliente para o responsável: recusado",
      ],
      [{ kind: "contact_edited", fields: ["whatsapp", "novo_campo", "document"] }, "Cadastro alterado: WhatsApp, CPF ou CNPJ"],
      [{ kind: "contact_edited", fields: ["novo_campo"] }, "Cadastro alterado"],
      [{ kind: "contact_merged" }, "Outro cadastro unido a este"],
      [{ kind: "contact_assigned" }, "Responsável pelo cliente alterado"],
      [{ kind: "referral_changed" }, "Quem indicou este cliente mudou"],
      [{ kind: "referral_removed" }, "Indicação removida"],
      [{ kind: "deal_edited", fields: ["due_on", "fee"] }, "Negócio alterado: prazo, honorários"],
      [{ kind: "deal_edited", fields: [] }, "Negócio alterado"],
      [{ kind: "proposal_answered", status: "refused", amount_cents: 48000000 }, "Proposta de R$ 480.000,00: recusada"],
      [{ kind: "proposal_answered", status: "open", amount_cents: null }, "Proposta: voltou a ficar aberta"],
      [{ kind: "proposal_answered", status: null, amount_cents: null }, "Proposta respondida"],
    ];
    for (const [change, text] of changes) expect(historyText(change)).toBe(text);
  });
});
