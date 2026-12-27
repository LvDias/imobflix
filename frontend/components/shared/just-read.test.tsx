import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { isAwaited } from "./just-read";

function read(options: { enabled?: boolean; queryFn: () => Promise<string> }) {
  const client = new QueryClient();
  return renderHook(() => isAwaited(useQuery({ queryKey: ["x"], retry: 2, retryDelay: 60_000, ...options })), {
    wrapper: ({ children }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>,
  }).result;
}

it("is awaited until it comes, or fails for the first time", async () => {
  expect(read({ queryFn: () => new Promise(() => {}) }).current).toBe(true);
  const came = read({ queryFn: () => Promise.resolve("a") });
  await waitFor(() => expect(came.current).toBe(false));
  const refused = read({ queryFn: () => Promise.reject(new Error("500")) });
  expect(refused.current).toBe(true);
  await waitFor(() => expect(refused.current).toBe(false));
});

it("is not awaited when this person may not read it", () => {
  expect(read({ enabled: false, queryFn: () => Promise.resolve("a") }).current).toBe(false);
});
