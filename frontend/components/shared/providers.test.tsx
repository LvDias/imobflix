import { useState } from "react";
import { onlineManager, useQuery } from "@tanstack/react-query";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { confirmPerson } from "@/lib/api/send";
import { dropNoticesWithData } from "./lasting-notice";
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

it.each([
  { what: "a plain notice", notice: "Negócio liberado. Caio Teste foi entregue ao corretor.", stays: false },
  {
    what: "one with a link",
    notice: { text: "Negócio fechado. Caio Teste foi entregue ao corretor.", link: { label: "Ver imóvel", href: "/imoveis/casa" } },
    stays: false,
  },
  { what: "a warning", notice: { warning: "O que você digitou não foi salvo." }, stays: true },
])("with a change of access, $what that came with the document stays: $stays", async ({ notice, stays }) => {
  await arriveWith(notice);
  const text = /foi entregue|não foi salvo/;
  expect(screen.getByText(text)).toBeInTheDocument();
  act(() => dropNoticesWithData());
  // The library marks it in the next frame, and only then lets it go.
  await wait(100);
  await wait(1_000);
  expect(screen.queryAllByText(text)).toHaveLength(stays ? 1 : 0);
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

describe("a page that stayed in sight", () => {
  const read = vi.fn(() => Promise.resolve("Dado"));
  function Page() {
    const [shown, setShown] = useState<"sheet" | "form">();
    useQuery({ queryKey: ["page"], queryFn: read });
    return (
      <main>
        <button onClick={() => setShown("sheet")}>Folha</button>
        <button onClick={() => setShown("form")}>Formulário</button>
        <button onClick={() => setShown(undefined)}>Fechar</button>
        {shown === "sheet" && <div role="dialog" data-state="open" />}
        {shown === "form" && (
          <form>
            <input aria-label="Texto" />
          </form>
        )}
      </main>
    );
  }
  const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
  const touch = async (event: "pointerDown" | "pointerMove" | "keyDown" = "pointerDown") => {
    fireEvent[event](document.body);
    await wait(0);
  };
  beforeEach(async () => {
    read.mockClear();
    render(<Providers><Page /></Providers>);
    await wait(0);
    expect(read).toHaveBeenCalledTimes(1);
  });

  it.each(["pointerDown", "pointerMove", "keyDown"] as const)("is read once by the first %s after a minute without any", async (event) => {
    await wait(30_000);
    await touch(event);
    await wait(59_000);
    await touch(event);
    expect(read).toHaveBeenCalledTimes(1);
    await wait(60_000);
    await touch(event);
    await touch(event);
    expect(read).toHaveBeenCalledTimes(2);
  });

  it("is read when the window has the focus again, and not when a field takes it", async () => {
    press("Formulário");
    fireEvent.focus(screen.getByLabelText("Texto"));
    await wait(0);
    expect(read).toHaveBeenCalledTimes(1);
    fireEvent.focus(window);
    await wait(0);
    expect(read).toHaveBeenCalledTimes(2);
  });

  it.each(["Folha", "Formulário"])("waits for what is open: %s", async (name) => {
    press(name);
    if (name === "Formulário") fireEvent.input(screen.getByLabelText("Texto"), { target: { value: "Digitado" } });
    await wait(60_000);
    await touch();
    fireEvent.focus(window);
    await wait(2_000);
    await touch();
    expect(read).toHaveBeenCalledTimes(1);
    press("Fechar");
    await wait(1_000);
    await touch();
    expect(read).toHaveBeenCalledTimes(2);
  });
});
