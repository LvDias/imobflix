import { useRef, useState } from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ConfirmDialog } from "./confirm-dialog";
import { FormSheet, FormSheetFooter } from "./form-sheet";

vi.unmock("@/lib/use-just-opened");

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  // Testing Library waits for a timer after each action, and only moves the fake ones that it finds by this name.
  vi.stubGlobal("jest", { advanceTimersByTime: vi.advanceTimersByTime });
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const wait = (time: number) => act(() => vi.advanceTimersByTimeAsync(time));
const setup = () => userEvent.setup({ delay: null });

function Question({ onConfirm }: { onConfirm: () => void }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <ConfirmDialog
      trigger={<button>Remover</button>}
      title="Remover?"
      description="Não dá para desfazer."
      confirmLabel="Sim, remover"
      onConfirm={onConfirm}
      headingRef={headingRef}
    />
  );
}

function Prefilled({ onSave }: { onSave: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <FormSheet trigger={<button>Pagar</button>} title="Registrar pagamento" open={open} onOpenChange={setOpen}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          onSave();
        }}
      >
        <input aria-label="Valor" defaultValue="100,00" />
        <FormSheetFooter dirty={false} pending={false} />
      </form>
    </FormSheet>
  );
}

it("does not take, in a question, the second press of the one that opened it", async () => {
  const onConfirm = vi.fn();
  const user = setup();
  render(<Question onConfirm={onConfirm} />);
  await user.click(screen.getByRole("button", { name: "Remover" }));
  const confirm = screen.getByRole("button", { name: "Sim, remover" });
  await user.click(confirm);
  await wait(499);
  await user.click(confirm);
  expect(onConfirm).not.toHaveBeenCalled();
  expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Cancelar" })).toHaveFocus();
  expect(confirm).toHaveAttribute("aria-disabled", "true");

  await wait(1);
  expect(confirm).not.toHaveAttribute("aria-disabled", "true");
  await user.tab();
  expect(confirm).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(onConfirm).toHaveBeenCalledOnce();
});

it("leaves “Cancelar” ready from the start", async () => {
  const user = setup();
  render(<Question onConfirm={vi.fn()} />);
  await user.click(screen.getByRole("button", { name: "Remover" }));
  await user.keyboard("{Enter}");
  expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
});

it("does not save, with a press or with Enter, a sheet that has just opened already filled in", async () => {
  const onSave = vi.fn();
  const user = setup();
  render(<Prefilled onSave={onSave} />);
  await user.click(screen.getByRole("button", { name: "Pagar" }));
  const save = screen.getByRole("button", { name: "Salvar" });
  expect(screen.getByLabelText("Valor")).toHaveFocus();
  await user.click(save);
  await user.keyboard("{Enter}");
  expect(onSave).not.toHaveBeenCalled();
  expect(screen.getByLabelText("Valor")).toHaveFocus();

  await wait(500);
  await user.keyboard("{Enter}");
  expect(onSave).toHaveBeenCalledOnce();
  fireEvent.click(save);
  expect(onSave).toHaveBeenCalledTimes(2);
});
