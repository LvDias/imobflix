import { useQuery } from "@tanstack/react-query";
import { act } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { CustomersWatch } from "./customers-watch";
import { renderSignedIn } from "./test-support";

type User = components["schemas"]["CurrentUserDto"];
type Workspace = NonNullable<User["workspace"]>;

const permissions = ["customer:read", "customer:document"] as Workspace["permissions"];
const ofCustomers = [
  ["customers", "contact", "bia"],
  ["customers", "contacts", { page: 1 }],
  ["finance", "commissions", "pending", 1],
];
const books = ["finance", "books"];
const later = () => act(() => new Promise((resolve) => setTimeout(resolve, 20)));

function open() {
  const read = vi.fn(() => "on the screen");
  function Page() {
    return useQuery({ queryKey: ["customers", "contact", "leo"], queryFn: read, staleTime: Infinity }).data;
  }
  const { client, rerender } = renderSignedIn(<><CustomersWatch /><Page /></>, permissions);
  for (const key of [...ofCustomers, books]) client.setQueryData(key, "read before");
  const left = () => [...ofCustomers, books].filter((key) => client.getQueryData(key) !== undefined);
  const change = async (to: Partial<Workspace>) => {
    client.setQueryData<User>(currentUserKey, (user) =>
      user?.workspace ? { ...user, workspace: { ...user.workspace, ...to } } : undefined,
    );
    await later();
  };
  const fail = async (area: string, status: number, code: string) => {
    const error = new ApiError(new Response(null, { status }), { error: { code, field: null, message: "Erro" } });
    const queryKey = ["customers", area, "outro"];
    await client.fetchQuery({ queryKey, queryFn: () => Promise.reject(error), retry: false }).catch(() => {});
    await later();
  };
  return { change, fail, left, read, leave: () => rerender(<></>) };
}

it.each([
  ["a permission", { permissions: permissions.slice(0, 1) }],
  ["the role", { role: "assistant" as const }],
])("forgets the pages left behind with %s, and reads again what is on the screen", async (_, to) => {
  const { change, left, read } = open();
  await later();
  expect(read).toHaveBeenCalledOnce();
  await change(to);
  expect(left()).toEqual([books]);
  expect(read).toHaveBeenCalledTimes(2);
});

it("keeps everything with the same access, or with more", async () => {
  const { change, left, read } = open();
  await change({ permissions: [...permissions] });
  await change({ permissions: [...permissions, "customer:write"] });
  expect(left()).toHaveLength(4);
  expect(read).toHaveBeenCalledOnce();
});

it("forgets it when the account is gone from the tab", async () => {
  const { leave, left } = open();
  await later();
  leave();
  await later();
  expect(left()).toEqual([books]);
});

it("forgets it once a reading is forbidden, without asking for the screen again", async () => {
  const { fail, left, read } = open();
  await fail("files", 403, "terms_outdated");
  await fail("files", 500, "internal");
  await fail("property-files", 403, "forbidden");
  expect(left()).toHaveLength(4);
  await fail("files", 403, "forbidden");
  expect(left()).toEqual([books]);
  expect(read).toHaveBeenCalledOnce();
});
