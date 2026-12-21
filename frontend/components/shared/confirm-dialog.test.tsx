import { useRef, useState } from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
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
