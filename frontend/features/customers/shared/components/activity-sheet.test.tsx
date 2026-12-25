import { useState } from "react";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { businessDate } from "@/components/shared/business-date";
import { expectFailureAfterDiscarding, heldRequest } from "@/test/late-failure";
import { ActivitySheet, type SaveActivity } from "./activity-sheet";
import { refusal, renderSignedIn } from "./test-support";

function Example({ onSave }: { onSave: SaveActivity }) {
  const [open, setOpen] = useState(false);
  return <ActivitySheet trigger={<button>Registrar contato</button>} open={open} onOpenChange={setOpen} onSave={onSave} />;
}

async function start(onSave: SaveActivity) {
  renderSignedIn(<Example onSave={onSave} />);
  await userEvent.click(screen.getByRole("button", { name: "Registrar contato" }));
  await screen.findByRole("dialog", { name: "Registrar contato" });
}

const save = () => userEvent.click(screen.getByRole("button", { name: "Salvar" }));

describe("ActivitySheet", () => {
  beforeEach(() => {
    vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
    return () => vi.useRealTimers();
  });

  it("records a call right now with nothing else typed", async () => {
    const onSave = vi.fn<SaveActivity>(async () => {});
    await start(onSave);
    await save();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const [saved] = onSave.mock.calls[0];
    expect(saved).toMatchObject({ kind: "call", amount_cents: null, text: null });
    expect(Date.now() - new Date(saved.occurred_at).getTime()).toBeLessThan(120_000);
    expect(screen.getByRole("button", { name: "Registrar contato" })).toHaveFocus();
  });

  it("asks for the amount only in a proposal and drops it when the kind changes", async () => {
    const onSave = vi.fn<SaveActivity>().mockRejectedValueOnce(new Error("rede")).mockResolvedValue(undefined);
    await start(onSave);
    await userEvent.click(screen.getByRole("radio", { name: "Proposta" }));
    await userEvent.type(screen.getByLabelText("Valor da proposta em reais (opcional)"), "1.5");
    await save();
    expect(await screen.findByText("Informe um valor em reais, como 350.000,00.")).toBeInTheDocument();
    await userEvent.clear(screen.getByLabelText("Valor da proposta em reais (opcional)"));
    await userEvent.type(screen.getByLabelText("Valor da proposta em reais (opcional)"), "350.000");
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /^Não deu para confirmar se foi salvo\. Verifique sua conexão e toque de novo em Salvar, sem mudar nada: não vai repetir\.$/,
    );
    expect(onSave.mock.calls[0][0]).toMatchObject({ kind: "proposal", amount_cents: 35000000 });
    await userEvent.click(screen.getByRole("radio", { name: "Visita" }));
    await save();
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(2));
    expect(onSave.mock.calls[1][0]).toMatchObject({ kind: "visit", amount_cents: null });
  });

  it("repeats the code when the same content is sent again after a lost answer, and only then", async () => {
    const onSave = vi.fn<SaveActivity>().mockRejectedValue(new TypeError("Failed to fetch"));
    await start(onSave);
    const send = async (times: number) => {
      await save();
      await waitFor(() => expect(onSave).toHaveBeenCalledTimes(times));
      await screen.findByRole("button", { name: "Salvar" });
    };
    await send(1);
    await send(2);
    await userEvent.type(screen.getByLabelText("Detalhes (opcional)"), "Ligou de volta");
    await send(3);
    onSave.mockResolvedValue(undefined);
    await save();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    // A new form is another record, even with the same words.
    await userEvent.click(screen.getByRole("button", { name: "Registrar contato" }));
    await save();
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(5));
    const codes = onSave.mock.calls.map(([, code]) => code);
    expect(codes[1]).toBe(codes[0]);
    expect(codes[2]).not.toBe(codes[0]);
    expect(codes[3]).toBe(codes[2]);
    expect(codes.slice(0, 4)).not.toContain(codes[4]);
  });

  it("refuses the future, a half-typed time and an empty note", async () => {
    const onSave = vi.fn<SaveActivity>();
    await start(onSave);
    await userEvent.click(screen.getByRole("radio", { name: "Anotação" }));
    fireEvent.change(screen.getByLabelText("Data"), { target: { value: businessDate(1) } });
    await save();
    expect(await screen.findByText("Use uma data que já passou.")).toBeInTheDocument();
    expect(screen.getByText("Escreva a anotação.")).toBeInTheDocument();
    const time = screen.getByLabelText("Horário");
    Object.defineProperty(time, "validity", { value: { badInput: true }, configurable: true });
    fireEvent.blur(time);
    await save();
    expect(await screen.findByText("Informe um horário válido.")).toBeInTheDocument();
    expect(onSave).not.toHaveBeenCalled();
  });

  it.each([
    ["no answer", new TypeError("Failed to fetch")],
    ["an error of the server", refusal(503)],
  ])("after being discarded, says that it may have been saved (%s)", async (_, error) => {
    const { held, release } = heldRequest();
    await start(() => held.then(() => Promise.reject(error)));
    await userEvent.type(screen.getByLabelText("Detalhes (opcional)"), "Ligou de volta");
    const unconfirmed = "Não deu para confirmar se foi salvo. Confira antes de registrar de novo.";
    await expectFailureAfterDiscarding(screen.getByRole("dialog"), { title: "Registrar contato", release, unconfirmed });
  });

  it("after being discarded, gives the reason of a refusal", async () => {
    const { held, release } = heldRequest();
    const notice = vi.spyOn(toast, "error");
    await start(() => held.then(() => Promise.reject(refusal(422, "occurred_at", "Use uma data que já passou."))));
    await save();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    release();
    await waitFor(() =>
      expect(notice).toHaveBeenCalledExactlyOnceWith("Use uma data que já passou.", {
        description: "O envio de “Registrar contato” falhou depois que você fechou.",
      }),
    );
    notice.mockRestore();
  });

  it("puts what the API refuses on the field", async () => {
    await start(() => Promise.reject(refusal(422, "occurred_at", "Use uma data que já passou.")));
    await save();
    expect(await screen.findByText("Use uma data que já passou.")).toBeInTheDocument();
    expect(screen.getByLabelText("Data")).toHaveFocus();
  });
});
