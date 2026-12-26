import { createRef, useState } from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { holdLeavingSheets } from "@/test/leaving-sheet";
import { LeaveDialog, useLeaveGuard } from "./leave-dialog";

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

// What was typed may be told to the page outside an event, and then React leaves the other effects for later.
it("holds a link as soon as the page knows that something was typed", async () => {
  const onLeave = vi.fn();
  function Page() {
    const [dirty, setDirty] = useState(false);
    useLeaveGuard(dirty, onLeave);
    return (
      <>
        <button onClick={() => setTimeout(() => setDirty(true))}>Digitar</button>
        <a href="/outra">{dirty ? "Sair" : "Nada digitado"}</a>
      </>
    );
  }
  render(<Page />);
  const link = screen.getByRole("link");
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", false);
  try {
    const shown = new Promise<void>((resolve) => {
      new MutationObserver(() => resolve()).observe(link, { characterData: true, childList: true, subtree: true });
    });
    screen.getByRole("button").click();
    await shown;
    link.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    expect(onLeave).toHaveBeenCalledWith("/outra");
  } finally {
    vi.unstubAllGlobals();
  }
});
