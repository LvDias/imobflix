import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Pagination } from "./pagination";

const previous = () => screen.getByRole("button", { name: "Anterior" });
const next = () => screen.getByRole("button", { name: "Próxima" });

describe("Pagination", () => {
  it.each([
    [0, "Página 1 de 1 · 0 registros"],
    [1, "Página 1 de 1 · 1 registro"],
    [2, "Página 1 de 1 · 2 registros"],
  ])("counts %i in words", (total, text) => {
    render(<Pagination page={1} totalPages={1} total={total} onPageChange={() => {}} />);
    expect(screen.getByText(text)).toBeInTheDocument();
  });

  it("turns off Anterior on the first page and Próxima on the last", () => {
    const { rerender } = render(<Pagination page={1} totalPages={3} total={60} onPageChange={() => {}} />);
    expect(previous()).toBeDisabled();
    expect(next()).toBeEnabled();
    rerender(<Pagination page={2} totalPages={3} total={60} onPageChange={() => {}} />);
    expect(previous()).toBeEnabled();
    expect(next()).toBeEnabled();
    rerender(<Pagination page={3} totalPages={3} total={60} onPageChange={() => {}} />);
    expect(previous()).toBeEnabled();
    expect(next()).toBeDisabled();
  });

  it("asks for the page before and the page after", async () => {
    const onPageChange = vi.fn();
    render(<Pagination page={3} totalPages={5} total={100} onPageChange={onPageChange} />);
    await userEvent.click(previous());
    expect(onPageChange).toHaveBeenCalledExactlyOnceWith(2);
    onPageChange.mockClear();
    await userEvent.click(next());
    expect(onPageChange).toHaveBeenCalledExactlyOnceWith(4);
  });
});
