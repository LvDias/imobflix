import { renderHook } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { useOwnAddress } from "./use-own-address";

let pathname = "/financeiro/avisos";
vi.mock("next/navigation", () => ({ usePathname: () => pathname }));

it("keeps what the page read in its own address while another page is on the screen", () => {
  const { result, rerender } = renderHook(({ address }) => useOwnAddress(address), {
    initialProps: { address: { livro: "pessoal" as string | null } },
  });
  rerender({ address: { livro: "empresa" } });
  expect(result.current).toEqual({ livro: "empresa" });
  pathname = "/clientes";
  rerender({ address: { livro: null } });
  expect(result.current).toEqual({ livro: "empresa" });
  pathname = "/financeiro/avisos";
  rerender({ address: { livro: null } });
  expect(result.current).toEqual({ livro: null });
});
