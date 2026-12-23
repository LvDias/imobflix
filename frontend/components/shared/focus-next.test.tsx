import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef } from "react";
import { expect, test } from "vitest";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { rowAfter, useRemovalLanding } from "./focus-next";

function Row({ name }: { name: string }) {
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRemovalLanding();
  return (
    <li ref={rowRef} tabIndex={-1} aria-label={name}>
      <ConfirmDialog
        trigger={<button>Remover {name}</button>}
        title="Remover?"
        description="Sai da lista."
        confirmLabel="Confirmar"
        onConfirm={() => {
          landingRef.current = rowRef.current && rowAfter(rowRef.current);
        }}
        headingRef={landingRef}
      />
    </li>
  );
}

const list = (names: string[]) => (
  <>
    <ul>
      {names.map((name) => (
        <Row key={name} name={name} />
      ))}
    </ul>
    <input aria-label="Busca" />
  </>
);

async function confirmRemoval() {
  const view = render(list(["Ana", "Bia"]));
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "Remover Ana" }));
  await user.click(screen.getByRole("button", { name: "Confirmar" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Remover Ana" })).toHaveFocus());
  return { ...view, user };
}

test("the next row takes the focus when the row leaves after the dialog gave the focus back", async () => {
  const { rerender } = await confirmRemoval();
  rerender(list(["Bia"]));
  await waitFor(() => expect(screen.getByRole("listitem", { name: "Bia" })).toHaveFocus());
});

test("a row that leaves does not take the focus from where the person went", async () => {
  const { rerender, user } = await confirmRemoval();
  await user.click(screen.getByLabelText("Busca"));
  rerender(list(["Bia"]));
  expect(screen.getByLabelText("Busca")).toHaveFocus();
});
