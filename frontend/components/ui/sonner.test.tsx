import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { Toaster } from "./sonner";

// The simulated browser knows only the pointer of the mouse.
beforeEach(() => void vi.spyOn(Element.prototype, "setPointerCapture").mockImplementation(() => {}));
afterEach(() => {
  vi.restoreAllMocks();
  act(() => void toast.dismiss());
});

const gone = (text: string) => waitFor(() => expect(screen.queryByText(text)).not.toBeInTheDocument(), { timeout: 2_500 });

it("goes on counting for the other notices after a finger closes one", async () => {
  render(<Toaster />);
  toast.success("Primeiro.", { duration: 700 });
  toast.success("Segundo.", { duration: 700 });
  toast.warning("Fica até fechar.", lastingNotice);
  await userEvent.pointer({ keys: "[TouchA]", target: await screen.findByRole("button", { name: "Fechar" }) });
  await gone("Fica até fechar.");
  await gone("Primeiro.");
  await gone("Segundo.");
});

it("goes on counting for the others after a finger presses twice the button of one", async () => {
  render(<Toaster />);
  toast.success("Primeiro.", { duration: 700 });
  toast.success("Segundo.", { duration: 700 });
  toast.warning("Fica até fechar.", lastingNotice);
  const close = await screen.findByRole("button", { name: "Fechar" });
  await userEvent.pointer({ keys: "[TouchA]", target: close });
  // A browser moves the mouse again at each touch, and here it moves only at the first.
  fireEvent.mouseMove(close);
  await userEvent.pointer({ keys: "[TouchA]", target: close });
  await gone("Fica até fechar.");
  await gone("Primeiro.");
  await gone("Segundo.");
});

it("goes on counting after the browser takes the touch to scroll, and that throws no notice away", async () => {
  render(<Toaster />);
  toast.success("Texto comprido.", { duration: 700 });
  const text = await screen.findByText("Texto comprido.");
  fireEvent.pointerDown(text, { pointerId: 1, clientX: 10, clientY: 10 });
  // Fast and to where a notice is thrown away.
  for (const clientY of [20, 60, 90]) fireEvent.pointerMove(text, { pointerId: 1, clientX: 10, clientY });
  fireEvent.pointerCancel(text, { pointerId: 1 });
  expect(text.closest("li")).toHaveAttribute("data-swipe-out", "false");
  expect(text.closest("li")).toHaveAttribute("data-removed", "false");
  await gone("Texto comprido.");
  toast.success("O seguinte.", { duration: 300 });
  await screen.findByText("O seguinte.");
  await gone("O seguinte.");
});

it("takes one press of a button, and none more while its notice is leaving", async () => {
  render(<Toaster />);
  const undo = vi.fn();
  toast.success("Item removido.", { duration: Infinity, action: { label: "Desfazer", onClick: undo } });
  toast.success("Outro aviso.", lastingNotice);
  const button = await screen.findByRole("button", { name: "Desfazer" });
  await userEvent.click(button);
  expect(button).toBeInTheDocument();
  await userEvent.dblClick(button);
  button.focus();
  await userEvent.keyboard("{Enter}");
  expect(undo).toHaveBeenCalledOnce();
  await userEvent.click(screen.getByRole("button", { name: "Fechar" }));
  await gone("Outro aviso.");
});
