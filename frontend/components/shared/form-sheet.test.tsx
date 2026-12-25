import { useState } from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { FormSheet, FormSheetFooter } from "./form-sheet";

function NameForm({ onDone }: { onDone: () => void }) {
  const [name, setName] = useState("");
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onDone();
      }}
    >
      <input aria-label="Nome" value={name} onChange={(event) => setName(event.target.value)} />
      <FormSheetFooter dirty={name !== ""} pending={false} />
    </form>
  );
}

function Example() {
  const [open, setOpen] = useState(false);
  return (
    <FormSheet trigger={<button>Editar contato</button>} title="Contato" open={open} onOpenChange={setOpen}>
      <NameForm onDone={() => setOpen(false)} />
    </FormSheet>
  );
}

async function openSheet() {
  render(<Example />);
  await userEvent.click(screen.getByRole("button", { name: "Editar contato" }));
  return screen.findByRole("dialog", { name: "Contato" });
}

const expectClosed = async () => {
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByRole("button", { name: "Editar contato" })).toHaveFocus());
};

describe("FormSheet", () => {
  it("lets the keyboard scroll a sheet that is only read, without one more stop in a form", async () => {
    const { unmount } = render(
      <FormSheet title="Regra" open startsAtTitle readOnly onOpenChange={() => undefined}>
        <p>Texto longo</p>
      </FormSheet>,
    );
    await waitFor(() => expect(screen.getByRole("heading", { name: "Regra" })).toHaveFocus());
    await userEvent.tab();
    expect(screen.getByRole("region", { name: "Regra" })).toHaveFocus();
    unmount();
    await openSheet();
    expect(screen.queryByRole("region")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Nome")).toHaveFocus();
  });

  it("closes at once when nothing was typed", async () => {
    await openSheet();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await expectClosed();
  });

  it.each([
    ["Esc", () => userEvent.keyboard("{Escape}")],
    ["Cancelar", () => userEvent.click(screen.getByRole("button", { name: "Cancelar" }))],
    ["Fechar", () => userEvent.click(screen.getByRole("button", { name: "Fechar" }))],
  ])("asks before %s discards what was typed", async (_way, leave) => {
    await openSheet();
    await userEvent.type(screen.getByLabelText("Nome"), "Ana");
    await leave();
    await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" });
    await userEvent.click(screen.getByRole("button", { name: "Continuar editando" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(screen.getByLabelText("Nome")).toHaveValue("Ana");

    await leave();
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await expectClosed();
    await userEvent.click(screen.getByRole("button", { name: "Editar contato" }));
    expect(await screen.findByLabelText("Nome")).toHaveValue("");
  });

  it("asks when Esc comes right after typing, before effects run", async () => {
    await openSheet();
    const input = screen.getByLabelText<HTMLInputElement>("Nome");
    const react = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const actEnvironment = react.IS_REACT_ACT_ENVIRONMENT;
    react.IS_REACT_ACT_ENVIRONMENT = false;
    try {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "A");
      input.dispatchEvent(new Event("input", { bubbles: true }));
      await Promise.resolve();
      expect(input).toHaveValue("A");
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      expect(await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" })).toBeVisible();
      expect(input).toHaveValue("A");
    } finally {
      react.IS_REACT_ACT_ENVIRONMENT = actEnvironment;
    }
  });

  it("takes the question away when there is nothing left to discard", async () => {
    const onOpenChange = vi.fn();
    const sheet = (dirty: boolean) => (
      <FormSheet title="Contato" open onOpenChange={onOpenChange}>
        <input aria-label="Nome" />
        <FormSheetFooter dirty={dirty} pending={false} />
      </FormSheet>
    );
    const { rerender } = render(sheet(true));
    await userEvent.keyboard("{Escape}");
    await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" });
    rerender(sheet(false));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(screen.getByRole("dialog", { name: "Contato" })).toBeInTheDocument();
    expect(onOpenChange).not.toHaveBeenCalled();
    await userEvent.keyboard("{Escape}");
    expect(onOpenChange).toHaveBeenCalledExactlyOnceWith(false);
  });

  it("closes without asking after a save", async () => {
    await openSheet();
    await userEvent.type(screen.getByLabelText("Nome"), "Ana");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await expectClosed();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });
});
