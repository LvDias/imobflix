import { useRef } from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { LoadMore } from "./load-more";

function List({ names, loading = false }: { names: string[]; loading?: boolean }) {
  const listRef = useRef<HTMLUListElement>(null);
  const query = {
    hasNextPage: true,
    isFetchingNextPage: loading,
    isFetchNextPageError: false,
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
