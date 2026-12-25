import { useQuery } from "@tanstack/react-query";
import { act } from "@testing-library/react";
import { expect, it } from "vitest";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { broker, renderSignedIn } from "../test-support";
import { PropertiesWatch } from "./properties-watch";

type User = components["schemas"]["CurrentUserDto"];

const ofProperties = [
  ["properties", "record", "imovel"],
  ["properties", "developments", "record", "empreendimento"],
  ["properties", "developments", "record", "empreendimento", "price-lists"],
  ["customers", "property-owners", "imovel", 1],
  ["customers", "property-rentals", "imovel", "list"],
  ["customers", "contact-properties", "bia"],
  ["customers", "owner-notices", "unseen"],
];
const contact = ["customers", "contact", "bia"];

function open() {
  const { client } = renderSignedIn(<PropertiesWatch />, broker);
  for (const key of [...ofProperties, contact]) client.setQueryData(key, "read before");
  const left = () => [...ofProperties, contact].filter((key) => client.getQueryData(key) !== undefined);
  const change = (to: Partial<NonNullable<User["workspace"]>>) =>
    act(async () => {
      client.setQueryData<User>(currentUserKey, (user) =>
        user?.workspace ? { ...user, workspace: { ...user.workspace, ...to } } : undefined,
      );
      // TanStack tells the components in a timer: without this, the test would look before they know.
      await new Promise((resolve) => setTimeout(resolve));
    });
  const fail = (status: number, code: string) =>
    act(async () => {
      const error = new ApiError(new Response(null, { status }), { error: { code, field: null, message: "Erro" } });
      const queryKey = ["customers", "property-files", "outro"];
      await client.fetchQuery({ queryKey, queryFn: () => Promise.reject(error), retry: false }).catch(() => {});
    });
  return { change, fail, left };
}

it("forgets what the pages left behind read of properties with a permission or the role", async () => {
  const lost = open();
  await lost.change({ permissions: broker.filter((permission) => permission !== "property:read") });
  expect(lost.left()).toEqual([contact]);
  const moved = open();
  await moved.change({ role: "assistant" });
  expect(moved.left()).toEqual([contact]);
});

it("forgets it when the account is gone, with the pages that were still showing it", async () => {
  const queryKey = ["properties", "record", "imovel"];
  function Page() {
    return useQuery({ queryKey, queryFn: () => "read before", staleTime: Infinity }).data;
  }
  const { client, rerender } = renderSignedIn(<><PropertiesWatch /><Page /></>, broker);
  for (const key of [["customers", "property-owners", "imovel", 1], contact]) client.setQueryData(key, "read before");
  await act(() => new Promise((resolve) => setTimeout(resolve, 20)));
  expect(client.getQueryData(queryKey)).toBe("read before");
  rerender(<></>);
  await act(() => new Promise((resolve) => setTimeout(resolve, 20)));
  expect(client.getQueryData(queryKey)).toBeUndefined();
  expect(client.getQueryData(["customers", "property-owners", "imovel", 1])).toBeUndefined();
  expect(client.getQueryData(contact)).toBe("read before");
});

it("keeps it with the same access, or with more", async () => {
  const { change, left } = open();
  await change({ permissions: [...broker] });
  await change({ permissions: [...broker, "property:manage"] });
  expect(left()).toHaveLength(8);
});

it("forgets it once a reading of properties is forbidden, and only then", async () => {
  const { fail, left } = open();
  await fail(403, "terms_outdated");
  await fail(404, "not_found");
  await fail(500, "internal");
  expect(left()).toHaveLength(8);
  await fail(403, "forbidden");
  expect(left()).toEqual([contact]);
});
