import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";
import { renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { Timeline, type TimelineEntry } from "@/features/customers/shared/components/timeline";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { DealPage } from "./deal-page";
import { ProposalsSection } from "./proposals-section";
import { list, openDeal, refuse, serveDeal } from "./test-support";

type Schemas = components["schemas"];
type Entry = Extract<Schemas["TimelineEntryDto"], { type: "record" }>;

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), push: vi.fn(), back: vi.fn() }) }));

const offer = (id: string, status: Schemas["ProposalStatusDto"], change: Partial<Entry> = {}): Entry => ({
  id,
  type: "record",
  version: 1,
  kind: "proposal",
  author: "Ana Exemplo",
  deal: { id: openDeal.id, property_title: null },
  occurred_at: "2026-12-20T15:00:00Z",
  amount_cents: 48_000_000,
  text: "Entrada de 20%",
  can_edit: status === "open" || status === "expired",
  proposal: { made_by: "buyer", valid_until: "2027-01-10", status, answers_id: null },
  ...change,
});

let proposals: Entry[];
let sent: { path: string; body: unknown }[];

const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const save = () => userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Salvar" }));
const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
const open = (deal = openDeal) =>
  renderSignedIn(
    <>
      <ProposalsSection id="propostas" title="Propostas" deal={deal} />
      <Toaster />
    </>,
  );

function answers(...replies: (() => Response)[]) {
  server.use(
    http.all("*/api/activities/*", async ({ request }) => {
      const body = request.method === "DELETE" ? null : await request.json();
      sent.push({ path: `${request.method} ${new URL(request.url).pathname}`, body });
      return (replies.shift() ?? (() => HttpResponse.json({ data: {} })))();
    }),
  );
}

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
  serveMembers();
  serveDeal(() => openDeal);
  proposals = [];
  sent = [];
  server.use(
    http.get("*/api/deals/:id/timeline", ({ request }) =>
      list(new URL(request.url).searchParams.get("type") === "proposal" ? proposals : []),
    ),
    http.post("*/api/activities", async ({ request }) => {
      sent.push({ path: "POST /api/activities", body: await request.json() });
      return HttpResponse.json({ data: {} }, { status: 201 });
    }),
  );
  return () => vi.useRealTimers();
});

describe("proposals", () => {
  it("shows the accepted, the open and the expired, and the others behind a button", async () => {
    proposals = [
      offer("vencida", "expired", { proposal: { made_by: "buyer", valid_until: "2026-12-21", status: "expired" } }),
      offer("aberta", "open", { proposal: { made_by: "owner", valid_until: "2027-01-10", status: "open", answers_id: "x" } }),
      offer("recusada", "refused"),
      offer("mais velha", "open", { proposal: { made_by: "buyer", valid_until: "2027-01-05", status: "open" } }),
      offer("aceita", "accepted"),
    ];
    open();
    const rows = await screen.findAllByRole("listitem");
    expect(rows.map((row) => row.querySelectorAll("p")[1]?.textContent)).toEqual([
      "Aceita",
      "Aberta. Prazo: até 10/01/2027",
      "Aberta. Prazo: até 05/01/2027",
      "Prazo vencido em 21/12/2026",
    ]);
    expect(screen.getByText("Contraproposta do proprietário: R$ 480.000,00")).toBeInTheDocument();
    await press("Ver as outras (1)");
    expect(screen.getByText("Recusada")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Esconder as outras" })).toHaveAttribute("aria-expanded", "true");
  });

  it("registers one, and asks for what is missing", async () => {
    open();
    expect(await screen.findByText("Nenhuma proposta registrada.")).toBeInTheDocument();
    await press("Registrar proposta");
    await save();
    expect(await screen.findByText("Diga quem fez a proposta.")).toBeInTheDocument();
    expect(screen.getByText("Informe o valor da proposta.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Comprador" }));
    await userEvent.type(screen.getByLabelText("Valor da proposta em reais"), "480000");
    fireEvent.change(screen.getByLabelText("Prazo para resposta (opcional)"), { target: { value: "2026-12-21" } });
    await save();
    expect(await screen.findByText("O prazo não pode ser antes do dia da proposta.")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Prazo para resposta (opcional)"), { target: { value: "2026-12-22" } });
    await save();
    expect(await screen.findByText("Proposta registrada.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        path: "POST /api/activities",
        body: {
          action_id: expect.any(String),
          deal_id: openDeal.id,
          kind: "proposal",
          occurred_at: "2026-12-22T15:00:00.000Z",
          amount_cents: 48_000_000,
          text: null,
          proposal: { made_by: "buyer", valid_until: "2026-12-22" },
        },
      },
    ]);
  });

  it("answers with a state, or with a counter-offer of the other side", async () => {
    proposals = [offer("aberta", "open")];
    answers();
    open();
    await press(/^Registrar resposta/);
    expect(screen.queryByLabelText("Valor da proposta em reais")).not.toBeInTheDocument();
    await save();
    expect(await screen.findByText("Diga o que aconteceu com a proposta.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Foi recusada" }));
    await save();
    expect(await screen.findByText("Resposta registrada.")).toBeInTheDocument();
    await closed();
    await press(/^Registrar resposta/);
    await userEvent.click(screen.getByRole("radio", { name: "Teve contraproposta" }));
    await userEvent.type(screen.getByLabelText("Valor da proposta em reais"), "500000");
    await save();
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent).toEqual([
      {
        path: "POST /api/activities/aberta/answer",
        body: { action_id: expect.any(String), version: 1, status: "refused" },
      },
      {
        path: "POST /api/activities",
        body: expect.objectContaining({
          amount_cents: 50_000_000,
          proposal: { made_by: "owner", valid_until: null, answers: { id: "aberta", version: 1 } },
        }),
      },
    ]);
  });

  it("leaves the focus on the heading after an answer, and on the proposal after undoing it", async () => {
    const saved = (status: "accepted" | "open", version: number) => () => {
      proposals = [offer("aberta", status, { version })];
      return HttpResponse.json({ data: {} });
    };
    proposals = [offer("aberta", "open")];
    answers(saved("accepted", 2), saved("open", 3));
    open();
    await press(/^Registrar resposta/);
    await userEvent.click(screen.getByRole("radio", { name: "Foi aceita" }));
    await save();
    await closed();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Propostas" })).toHaveFocus());
    await press(/^Desfazer resposta/);
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Desfazer resposta" }));
    expect(await screen.findByText("A proposta voltou a ficar aberta.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText(/^Aberta/).closest("li")).toHaveFocus());
  });

  it("sends the same code after a lost answer", async () => {
    proposals = [offer("aberta", "open")];
    answers(() => refuse(502));
    open();
    await press(/^Registrar resposta/);
    await userEvent.click(screen.getByRole("radio", { name: "Foi aceita" }));
    await save();
    expect(await screen.findByText(/Toque de novo em Salvar, sem mudar nada: não vai repetir/)).toBeInTheDocument();
    await save();
    await closed();
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual(sent[0]);
  });

  it("reads the proposal again when somebody else answered it first", async () => {
    proposals = [offer("aberta", "open")];
    answers(() => {
      proposals = [offer("aberta", "accepted", { version: 2 })];
      return refuse(409, "conflict");
    });
    open();
    await press(/^Registrar resposta/);
    await userEvent.click(screen.getByRole("radio", { name: "Foi recusada" }));
    await save();
    await press("Recarregar");
    await closed();
    expect(await screen.findByText(/^Esta proposta mudou em outro lugar/)).toBeInTheDocument();
    expect(screen.getByText("Aceita")).toBeInTheDocument();
  });

  it("says why a second one is not accepted, and undoes the first", async () => {
    const why = "Este negócio já tem uma proposta aceita. Desfaça a resposta dela antes.";
    proposals = [offer("aberta", "open"), offer("aceita", "accepted", { version: 2 })];
    answers(
      () => refuse(409, "refused", null, why),
      () => {
        proposals = [offer("aberta", "open"), offer("aceita", "open", { version: 3 })];
        return HttpResponse.json({ data: {} });
      },
    );
    open();
    await press(/^Registrar resposta/);
    await userEvent.click(screen.getByRole("radio", { name: "Foi aceita" }));
    await save();
    expect(await screen.findByText(why)).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await press("Descartar");
    await closed();
    await press(/^Desfazer resposta/);
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Desfazer resposta" }));
    expect(await screen.findByText("A proposta voltou a ficar aberta.")).toBeInTheDocument();
    expect(sent[1]).toEqual({
      path: "POST /api/activities/aceita/answer",
      body: { action_id: expect.any(String), version: 2, status: "open" },
    });
    expect(screen.queryByRole("button", { name: /^Desfazer resposta/ })).not.toBeInTheDocument();
  });

  it("asks to remove the counter-offer before undoing the answer, while there is one", async () => {
    const first = offer("primeira", "countered");
    const counter = { made_by: "owner", valid_until: null, status: "open", answers_id: "primeira" } as const;
    const why = "Para desfazer a resposta, remova a contraproposta antes.";
    proposals = [offer("contra", "open", { proposal: counter }), first];
    const page = open();
    await press("Ver as outras (1)");
    expect(screen.getByText(why)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Desfazer resposta/ })).not.toBeInTheDocument();
    page.unmount();
    proposals = [first];
    open();
    await press("Ver as outras (1)");
    expect(screen.getByRole("button", { name: /^Desfazer resposta/ })).toBeInTheDocument();
    expect(screen.queryByText(why)).not.toBeInTheDocument();
  });

  it("offers the accepted amount to the deal, and only when the person asks", async () => {
    const changes: unknown[] = [];
    server.use(
      http.patch("*/api/deals/:id", async ({ request }) => {
        changes.push(await request.json());
        return HttpResponse.json({ data: openDeal });
      }),
    );
    proposals = [offer("aceita", "accepted")];
    const { unmount } = open();
    expect(await screen.findByText("O valor do negócio continua o mesmo: nada muda sozinho.")).toBeInTheDocument();
    expect(changes).toEqual([]);
    await press(/^Usar este valor no negócio/);
    expect(await screen.findByText("Valor do negócio atualizado.")).toBeInTheDocument();
    expect(changes).toEqual([{ version: openDeal.version, value_cents: 48_000_000 }]);
    unmount();
    for (const change of [{ value_cents: 48_000_000 }, { closed_on: "2026-12-21" }]) {
      const page = open({ ...openDeal, ...change });
      expect(await screen.findByText("Aceita")).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: /^Usar este valor/ })).not.toBeInTheDocument();
      page.unmount();
    }
  });

  it("changes and removes only what the person may, and never one that has an answer", async () => {
    proposals = [offer("minha", "open"), offer("dela", "open", { can_edit: false }), offer("aceita", "accepted", { can_edit: true })];
    answers();
    open();
    await press(/^Editar/);
    expect(screen.getAllByRole("button", { name: /^(Editar|Remover)/, hidden: true })).toHaveLength(2);
    const conditions = screen.getByLabelText("Condições (opcional)");
    expect(conditions).toHaveValue("Entrada de 20%");
    await userEvent.clear(conditions);
    await save();
    expect(await screen.findByText("Proposta salva.")).toBeInTheDocument();
    await closed();
    await press(/^Remover/);
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remover" }));
    expect(await screen.findByText("Proposta removida.")).toBeInTheDocument();
    expect(sent).toEqual([
      {
        path: "PUT /api/activities/minha",
        body: {
          version: 1,
          kind: "proposal",
          occurred_at: "2026-12-20T15:00:00Z",
          amount_cents: 48_000_000,
          text: null,
          proposal: { valid_until: "2027-01-10" },
        },
      },
      { path: "DELETE /api/activities/minha", body: null },
    ]);
  });

  it("is the first block of the deal, and only while it is turned on", async () => {
    openRowsWhenShown();
    const page = (on?: boolean) =>
      renderSignedIn(
        <NuqsTestingAdapter hasMemory>
          <DealPage id={openDeal.id} />
        </NuqsTestingAdapter>,
        undefined,
        undefined,
        false,
        false,
        false,
        undefined,
        on,
      );
    const off = page();
    expect(await screen.findByRole("region", { name: "Próxima ação" })).toBeInTheDocument();
    expect(screen.queryByText("Propostas")).not.toBeInTheDocument();
    off.unmount();
    page(true);
    const block = await screen.findByRole("region", { name: "Propostas" });
    const missing = await screen.findByRole("region", { name: /^Falta para fechar/ });
    expect(block.compareDocumentPosition(missing) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("is told in the timeline with its state, and is not changed there", () => {
    const plain: TimelineEntry = { ...offer("antiga", "open"), proposal: undefined };
    renderSignedIn(
      <Timeline
        place="deal"
        entries={[offer("aberta", "open"), plain]}
        query={{
          isLoadingError: false,
          isFetching: false,
          refetch: vi.fn(),
          hasNextPage: false,
          isFetchingNextPage: false,
          isFetchNextPageError: false,
          fetchNextPage: vi.fn(),
        }}
        headingRef={{ current: null }}
        onSave={vi.fn()}
        onRemove={vi.fn()}
      />,
    );
    expect(screen.getByText("Proposta do comprador: R$ 480.000,00")).toBeInTheDocument();
    expect(screen.getByText("Aberta. Prazo: até 10/01/2027")).toBeInTheDocument();
    expect(screen.getByText("Proposta: R$ 480.000,00")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /^Editar/ })).toHaveLength(1);
  });
});
