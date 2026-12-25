import { createRef, useState } from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { holdLeavingSheets } from "@/test/leaving-sheet";
import { LeaveDialog } from "./leave-dialog";

function Question({ onLeave }: { onLeave: () => void }) {
  const [open, setOpen] = useState(true);
  return (
    <LeaveDialog
      open={open}
      onStay={() => setOpen(false)}
      onLeave={onLeave}
      fallbackFocus={createRef()}
      title="Descartar?"
      description="O que você digitou se perde."
      leaveLabel="Descartar"
    />
  );
}

it("does not discard while it leaves after the person chose to stay", async () => {
  holdLeavingSheets();
  const onLeave = vi.fn();
  render(<Question onLeave={onLeave} />);
  const discard = screen.getByRole("button", { name: "Descartar" });
  await userEvent.click(screen.getByRole("button", { name: "Continuar editando" }));
  expect(discard).toBeInTheDocument();
  await userEvent.click(discard);
  expect(onLeave).not.toHaveBeenCalled();
});
