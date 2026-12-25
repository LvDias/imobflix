import { useRef, useState } from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { holdLeavingSheets } from "@/test/leaving-sheet";
import { ConfirmDialog } from "./confirm-dialog";

function Section({ onConfirm }: { onConfirm: () => void }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [removed, setRemoved] = useState(false);
  return (
    <section>
      <h2 ref={headingRef} tabIndex={-1}>
        Membros
      </h2>
      {!removed && (
        <ConfirmDialog
          trigger={<button>Remover da conta</button>}
          title="Remover Ana Exemplo?"
          description="A pessoa perde o acesso imediatamente."
          confirmLabel="Remover membro"
          onConfirm={() => {
            onConfirm();
            setRemoved(true);
          }}
          headingRef={headingRef}
        />
      )}
    </section>
  );
}

it("starts on Cancelar and Esc cancels, returning focus to the trigger", async () => {
  const onConfirm = vi.fn();
  render(<Section onConfirm={onConfirm} />);
  const trigger = screen.getByRole("button", { name: "Remover da conta" });
  await userEvent.click(trigger);
  expect(screen.getByRole("alertdialog", { name: "Remover Ana Exemplo?" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Cancelar" })).toHaveFocus();
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  await waitFor(() => expect(trigger).toHaveFocus());
  expect(onConfirm).not.toHaveBeenCalled();
});

it("confirms and moves focus to the section heading when the trigger is gone", async () => {
  const onConfirm = vi.fn();
  render(<Section onConfirm={onConfirm} />);
  await userEvent.click(screen.getByRole("button", { name: "Remover da conta" }));
  await userEvent.click(screen.getByRole("button", { name: "Remover membro" }));
  expect(onConfirm).toHaveBeenCalledOnce();
  await waitFor(() => expect(screen.getByRole("heading", { name: "Membros" })).toHaveFocus());
});

function Attempt({ onConfirm }: { onConfirm: () => void }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <ConfirmDialog
      trigger={<button>Remover</button>}
      title="Remover?"
      description="Sai da lista."
      confirmLabel="Remover mesmo"
      onConfirm={onConfirm}
      headingRef={headingRef}
    />
  );
}

it("confirms once while it leaves, and again when the person opens it after a failure", async () => {
  const { gone } = holdLeavingSheets();
  const onConfirm = vi.fn();
  render(<Attempt onConfirm={onConfirm} />);
  for (const times of [1, 2]) {
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));
    const question = screen.getByRole("alertdialog");
    const confirm = screen.getByRole("button", { name: "Remover mesmo" });
    await userEvent.click(confirm);
    expect(question).toHaveAttribute("data-state", "closed");
    await userEvent.click(confirm);
    confirm.focus();
    await userEvent.keyboard("{Enter}");
    expect(onConfirm).toHaveBeenCalledTimes(times);
    await gone(question);
    expect(question).not.toBeInTheDocument();
  }
});

it("does not confirm while it leaves after Cancelar", async () => {
  holdLeavingSheets();
  const onConfirm = vi.fn();
  render(<Attempt onConfirm={onConfirm} />);
  await userEvent.click(screen.getByRole("button", { name: "Remover" }));
  const confirm = screen.getByRole("button", { name: "Remover mesmo" });
  await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
  expect(confirm).toBeInTheDocument();
  await userEvent.click(confirm);
  expect(onConfirm).not.toHaveBeenCalled();
});
