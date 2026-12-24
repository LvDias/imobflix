import { useRef } from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { LoadMore } from "./load-more";

function List({
  names,
  loading = false,
  failed = false,
  more = true,
}: {
  names: string[];
  loading?: boolean;
  failed?: boolean;
  more?: boolean;
}) {
  const listRef = useRef<HTMLUListElement>(null);
  const query = {
    hasNextPage: more,
    isFetchingNextPage: loading,
    isFetchNextPageError: failed,
    fetchNextPage: vi.fn(async () => ({ isError: false }) as never),
  };
  return (
    <>
      <ul ref={listRef}>
        {names.map((name) => (
          <li key={name} tabIndex={-1}>
            {name}
          </li>
        ))}
      </ul>
      <LoadMore query={query} listRef={listRef}>
        Carregar mais
      </LoadMore>
    </>
  );
}

it("focuses the first new row, even when the loading state was never drawn", async () => {
  const { rerender } = render(<List names={["Ana"]} />);
  await userEvent.click(screen.getByRole("button", { name: "Carregar mais" }));
  rerender(<List names={["Ana", "Bia", "Caio"]} />);
  expect(screen.getByText("Bia")).toHaveFocus();
});

it("leaves the focus alone when a row appears after a page that brought nothing new", async () => {
  const { rerender } = render(<List names={["Ana"]} />);
  const button = screen.getByRole("button", { name: "Carregar mais" });
  await userEvent.click(button);
  rerender(<List names={["Ana"]} loading />);
  rerender(<List names={["Ana"]} />);
  rerender(<List names={["Ana", "Bia"]} />);
  expect(button).toHaveFocus();
});

it("takes the focus to try again when it fails, back to the button while it tries, and to the first new row", async () => {
  const { rerender } = render(<List names={["Ana"]} />);
  screen.getByRole("button", { name: "Carregar mais" }).focus();
  await userEvent.keyboard("{Enter}");
  rerender(<List names={["Ana"]} loading />);
  rerender(<List names={["Ana"]} failed />);
  expect(screen.getByRole("button", { name: "Tentar novamente" })).toHaveFocus();
  await userEvent.keyboard("{Enter}");
  rerender(<List names={["Ana"]} failed loading />);
  expect(screen.getByRole("button", { name: "Carregando…" })).toHaveFocus();
  rerender(<List names={["Ana", "Bia"]} />);
  expect(screen.getByText("Bia")).toHaveFocus();
});

it("leaves the focus where the person took it when it fails", async () => {
  const { rerender } = render(<List names={["Ana"]} />);
  await userEvent.click(screen.getByRole("button", { name: "Carregar mais" }));
  rerender(<List names={["Ana"]} loading />);
  screen.getByText("Ana").focus();
  rerender(<List names={["Ana"]} failed />);
  expect(screen.getByText("Ana")).toHaveFocus();
  screen.getByText("Ana").blur();
  rerender(<List names={["Ana"]} loading />);
  expect(document.body).toHaveFocus();
});

it("does not take the focus when the button comes back later", () => {
  const { rerender } = render(<List names={["Ana"]} />);
  screen.getByRole("button", { name: "Carregar mais" }).focus();
  rerender(<List names={["Ana"]} more={false} />);
  rerender(<List names={["Ana"]} />);
  expect(document.body).toHaveFocus();
});

it("leaves the focus where the person took it when more arrives", async () => {
  const { rerender } = render(<List names={["Ana"]} />);
  await userEvent.click(screen.getByRole("button", { name: "Carregar mais" }));
  rerender(<List names={["Ana"]} loading />);
  screen.getByText("Ana").focus();
  rerender(<List names={["Ana", "Bia"]} />);
  expect(screen.getByText("Ana")).toHaveFocus();
});

it.each([true, false])("focuses the first new row from the content around the list, with more to load: %s", async (more) => {
  const page = (names: string[], hasMore = true) => (
    <main id="conteudo" tabIndex={-1}>
      <List names={names} more={hasMore} />
    </main>
  );
  const { rerender } = render(page(["Ana"]));
  await userEvent.click(screen.getByRole("button", { name: "Carregar mais" }));
  screen.getByRole("main").focus();
  rerender(page(["Ana", "Bia"], more));
  expect(screen.getByText("Bia")).toHaveFocus();
});
