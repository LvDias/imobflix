import { onlineManager } from "@tanstack/react-query";
import { act, render, screen } from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { confirmPerson } from "@/lib/api/send";
import { Providers } from "./providers";

vi.mock("nuqs/adapters/next/app", () => ({ NuqsAdapter: ({ children }: React.PropsWithChildren) => children }));

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  toast.dismiss();
  onlineManager.setOnline(true);
  vi.restoreAllMocks();
  vi.useRealTimers();
});

const arriveWith = async (notice: unknown) => {
  sessionStorage.setItem("arrival-notice", JSON.stringify(notice));
  render(<Providers>Página</Providers>);
  await act(() => vi.advanceTimersByTimeAsync(100));
};
const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const kind = (text: string) => screen.getByText(text).closest("[data-sonner-toast]")?.getAttribute("data-type");

it("shows a plain notice as a success that goes away", async () => {
  await arriveWith("Conta criada.");
  expect(kind("Conta criada.")).toBe("success");
  expect(sessionStorage).toHaveLength(0);
  await wait(10_000);
  expect(screen.queryByText("Conta criada.")).not.toBeInTheDocument();
});

it("keeps a warning until the person closes it", async () => {
  await arriveWith({ warning: "Último código." });
  expect(kind("Último código.")).toBe("warning");
  await wait(60_000);
  expect(screen.getByText("Último código.")).toBeInTheDocument();
  act(() => screen.getByRole("button", { name: "Fechar" }).click());
  await wait(1_000);
  expect(screen.queryByText("Último código.")).not.toBeInTheDocument();
});

it("shows no notice on a page that stopped because the account changed", async () => {
  render(<Providers>Página</Providers>);
  const workspaces = ["a", "b"].map((id) => ({ id, name: `Conta ${id}` }));
  const at = (id: string) => ({ id: "ana", workspace: { id }, workspaces }) as Parameters<typeof confirmPerson>[0];
  confirmPerson(at("a"));
  act(() => expect(() => confirmPerson(at("b"))).toThrow());
  act(() => void toast.error("O envio falhou."));
  await wait(100);
  expect(screen.getByText(/A conta ativa mudou em outra aba/)).toBeInTheDocument();
  expect(screen.queryByText("O envio falhou.")).not.toBeInTheDocument();
});

it("knows, when the page is seen again, that the network came back meanwhile", () => {
  const hasNetwork = vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
  const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  const see = () => act(() => void document.dispatchEvent(new Event("visibilitychange")));
  render(<Providers>Página</Providers>);
  onlineManager.setOnline(false);
  see();
  expect(onlineManager.isOnline()).toBe(false);
  hasNetwork.mockReturnValue(true);
  visibility.mockReturnValue("hidden");
  see();
  expect(onlineManager.isOnline()).toBe(false);
  visibility.mockReturnValue("visible");
  see();
  expect(onlineManager.isOnline()).toBe(true);
});
