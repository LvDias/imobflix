import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { describe, expect, it, vi } from "vitest";
import { tellMemberIsGone } from "@/components/shared/member-is-gone";
import { departed, dropPersonalData, onErasure, type Erasure } from "./erasure";

it("forgets in this tab who left the team, where the browser refuses the channel between tabs", () => {
  vi.stubGlobal(
    "BroadcastChannel",
    class {
      constructor() {
        throw new DOMException("Denied", "SecurityError");
      }
    },
  );
  const forget = vi.fn();
  const stop = onErasure(forget);
  try {
    tellMemberIsGone();
    expect(forget).toHaveBeenCalledExactlyOnceWith(departed);
    stop();
    tellMemberIsGone();
    expect(forget).toHaveBeenCalledOnce();
  } finally {
    vi.unstubAllGlobals();
  }
});

const personal = [
  ["customers", "contacts"],
  ["properties", "list"],
  ["finance", "commissions", "all", 1],
];

it.each<[Erasure["reason"], boolean]>([["departed", true], ["anonymized", false]])(
  "forgets the team and who may see a book only when a member leaves (%s)",
  (reason, isForgotten) => {
    const client = new QueryClient();
    const lists = [["finance", "members"], ["workspace-people", "members", 1]];
    for (const key of lists) client.setQueryData(key, [{ name: "Caio Inventado" }]);
    dropPersonalData(client, reason);
    for (const key of lists) expect(client.getQueryData(key) === undefined).toBe(isForgotten);
  },
);

describe.each<Erasure["reason"]>(["merged", "anonymized", "delivered", "departed"])("after an erasure (%s)", (reason) => {
  it.each(personal)("forgets what no page shows: %s", (...queryKey) => {
    const client = new QueryClient();
    client.setQueryData(queryKey, [{ name: "Bia Inventada" }]);
    client.setQueryData(["finance", "books"], []);
    dropPersonalData(client, reason);
    expect(client.getQueryData(queryKey)).toBeUndefined();
    expect(client.getQueryData(["finance", "books"])).toEqual([]);
  });

  it.each(personal)("reads again what a page shows: %s", async (...queryKey) => {
    const client = new QueryClient();
    const queryFn = vi.fn(() => Promise.resolve([{ name: "Pessoa removida" }]));
    client.setQueryData(queryKey, [{ name: "Bia Inventada" }]);
    const stop = new QueryObserver(client, { queryKey, queryFn, staleTime: Infinity }).subscribe(() => {});
    expect(queryFn).not.toHaveBeenCalled();
    dropPersonalData(client, reason);
    await vi.waitFor(() => expect(client.getQueryData(queryKey)).toEqual([{ name: "Pessoa removida" }]));
    stop();
  });
});
