import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ResendButton } from "./resend-button";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

it("counts down, ignores clicks while waiting and announces the end once", () => {
  const onResend = vi.fn();
  const { rerender } = render(<ResendButton availableAt={Date.now() + 62_000} onResend={onResend} />);
  const button = screen.getByRole("button", { name: "Reenviar código, disponível em instantes" });
  expect(button).toHaveTextContent("Reenviar em 1:02");
  expect(button).toHaveAttribute("aria-disabled", "true");
  fireEvent.click(button);
  expect(onResend).not.toHaveBeenCalled();

  act(() => vi.advanceTimersByTime(20_000));
  expect(button).toHaveTextContent("Reenviar em 0:42");
  expect(screen.getByRole("status")).toBeEmptyDOMElement();

  act(() => vi.advanceTimersByTime(42_000));
  expect(button).toHaveAccessibleName("Reenviar código");
  expect(screen.getByRole("status")).toHaveTextContent("Você já pode pedir um novo código.");
  fireEvent.click(button);
  expect(onResend).toHaveBeenCalledOnce();

  rerender(<ResendButton availableAt={Date.now() + 60_000} onResend={onResend} />);
  expect(button).toHaveTextContent("Reenviar em 1:00");
  expect(screen.getByRole("status")).toBeEmptyDOMElement();
});

it("announces nothing when it starts available", () => {
  render(<ResendButton availableAt={0} onResend={() => {}} />);
  expect(screen.getByRole("button", { name: "Reenviar código" })).toHaveAttribute("aria-disabled", "false");
  expect(screen.getByRole("status")).toBeEmptyDOMElement();
});
