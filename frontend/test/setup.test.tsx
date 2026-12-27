import { act, render, screen, waitFor } from "@testing-library/react";
import { toast } from "sonner";
import { beforeAll, expect, it } from "vitest";
import { Toaster } from "@/components/ui/sonner";

const waiting = new Set<unknown>();

beforeAll(() => {
  const { setTimeout: start, clearTimeout: stop } = globalThis;
  globalThis.setTimeout = ((run: (...given: unknown[]) => void, wait?: number, ...given: unknown[]) => {
    const timer = start(() => {
      waiting.delete(timer);
      run(...given);
    }, wait);
    waiting.add(timer);
    return timer;
  }) as unknown as typeof setTimeout;
  globalThis.clearTimeout = ((timer?: number) => {
    waiting.delete(timer);
    stop(timer);
  }) as typeof clearTimeout;
  // What is returned here runs after the `afterAll` of `setup.ts`, the last thing before the window goes away.
  return () => {
    globalThis.clearTimeout = stop;
    expect(waiting.size, "timers that would run without a window").toBe(0);
  };
});

// A toast that is leaving when its page goes away, at the end of the file.
it("does not end the file with a timer of a toast still to run", async () => {
  render(<Toaster />);
  act(() => void toast.success("Contato registrado"));
  const notice = (await screen.findByText("Contato registrado")).closest("[data-sonner-toast]");
  toast.dismiss();
  await waitFor(() => expect(notice).toHaveAttribute("data-removed", "true"));
  expect(waiting.size).toBeGreaterThan(0);
});
