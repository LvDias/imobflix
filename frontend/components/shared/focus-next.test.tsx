import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef } from "react";
import { expect, test } from "vitest";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { focusNext, rowAfter, useRemovalLanding } from "./focus-next";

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

test("the focus left in a page that is hidden is lost, and the one in a field that shows is not", async () => {
  render(
    <>
      <a href="#card">Pedido</a>
      <p tabIndex={-1}>Cartão</p>
    </>,
  );
  const line = screen.getByRole("link", { name: "Pedido" });
  const card = screen.getByText("Cartão");
  line.focus();
  focusNext(null, card);
  expect(line).toHaveFocus();
  line.checkVisibility = () => false;
  focusNext(null, null);
  expect(line).toHaveFocus();
  focusNext(null, card);
  expect(card).toHaveFocus();
});

const page = (
  <main tabIndex={-1}>
    <ul>
      <li>
        <button>Remover</button>
      </li>
    </ul>
    <h2 tabIndex={-1}>Lista</h2>
    <input aria-label="Busca" />
  </main>
);

test.each([
  ["on the page, where Safari leaves it", () => screen.getByRole("main"), true],
  ["on the button", () => screen.getByRole("button"), true],
  ["on another field", () => screen.getByLabelText("Busca"), false],
])("the focus %s moves only when nobody went elsewhere", (_, from, moves) => {
  render(page);
  from().focus();
  focusNext(screen.getByRole("listitem"), screen.getByRole("heading"));
  expect(moves ? screen.getByRole("heading") : from()).toHaveFocus();
});

test("the target outside the block takes the focus that a click left on the block of the row", () => {
  render(
    <main>
      <h1 tabIndex={-1}>Cartões</h1>
      <div data-testid="block" tabIndex={-1}>
        <p>Lista</p>
      </div>
    </main>,
  );
  screen.getByTestId("block").focus();
  focusNext(screen.getByText("Lista"), screen.getByRole("heading"));
  expect(screen.getByRole("heading")).toHaveFocus();
});

test("after a removal the next row takes the focus from the page", async () => {
  const { rerender } = render(<main tabIndex={-1}>{list(["Ana", "Bia"])}</main>);
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "Remover Ana" }));
  await user.click(screen.getByRole("button", { name: "Confirmar" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Remover Ana" })).toHaveFocus());
  screen.getByRole("main").focus();
  rerender(<main tabIndex={-1}>{list(["Bia"])}</main>);
  expect(screen.getByRole("listitem", { name: "Bia" })).toHaveFocus();
});
