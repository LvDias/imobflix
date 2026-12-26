import { QueryClientProvider, QueryObserver } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import { toast } from "sonner";
import { expect, it, onTestFinished } from "vitest";
import { lastingNotice, leavesWithAccess } from "@/components/shared/lasting-notice";
import { createQueryClient } from "@/components/shared/providers";
import { Toaster } from "@/components/ui/sonner";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { booksKey, type Book } from "../api/use-books";
import { FinanceWatch } from "./finance-watch";

type User = components["schemas"]["CurrentUserDto"];
type Workspace = NonNullable<User["workspace"]>;

const company = { id: "empresa", name: "Empresa Exemplo", kind: "business", version: 1 } as Book;
const personal = { id: "pessoal", name: "Pessoal", kind: "personal", version: 1 } as Book;
const ofCompany = ["finance", "empresa", "charges"];
const ofPersonal = ["finance", "pessoal", "charges"];
const members = ["finance", "members"];
const contact = ["customers", "contact", "bia"];
const permissions = ["finance:access", "customer:read"];
const later = () => act(() => new Promise((resolve) => setTimeout(resolve, 20)));

async function open() {
  const client = createQueryClient();
  client.setQueryDefaults(currentUserKey, { staleTime: Infinity });
  client.setQueryData(currentUserKey, { id: "ana", workspace: { id: "conta", role: "admin", permissions } } as unknown as User);
  const { rerender } = render(<FinanceWatch />, {
    wrapper: ({ children }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>,
  });
  client.setQueryData(booksKey, [company, personal]);
  for (const key of [ofCompany, ofPersonal, members, contact]) client.setQueryData(key, "read before");
  await later();
  const left = () => [booksKey, ofCompany, ofPersonal, members, contact].filter((key) => client.getQueryData(key) !== undefined);
  const change = async (to: Partial<Workspace>) => {
    client.setQueryData<User>(currentUserKey, (user) =>
      user?.workspace ? { ...user, workspace: { ...user.workspace, ...to } } : undefined,
    );
    await later();
  };
  const fail = async (queryKey: string[], status: number, code: string) => {
    const error = new ApiError(new Response(null, { status }), { error: { code, field: null, message: "Erro" } });
    await client.fetchQuery({ queryKey, queryFn: () => Promise.reject(error), retry: false, staleTime: 0 }).catch(() => {});
    await later();
  };
  return { client, change, fail, left, leave: () => rerender(<></>) };
}

it("forgets Financeiro, and only it, with a permission or the role", async () => {
  const lost = await open();
  await lost.change({ permissions: ["customer:read"] as Workspace["permissions"] });
  expect(lost.left()).toEqual([contact]);
  const moved = await open();
  await moved.change({ role: "broker" });
  expect(moved.left()).toEqual([contact]);
});

it("forgets it when the account is gone from the tab", async () => {
  const { leave, left } = await open();
  leave();
  await later();
  expect(left()).toEqual([contact]);
});

it("keeps it with the same access, or with more", async () => {
  const { change, left } = await open();
  await change({ permissions: [...permissions, "finance:manage"] as Workspace["permissions"] });
  expect(left()).toHaveLength(5);
});

it("forgets all of it once one reading is forbidden, and not for terms or a failure", async () => {
  const { fail, left } = await open();
  await fail(["finance", "empresa", "loans"], 403, "terms_outdated");
  await fail(["finance", "empresa", "loans"], 500, "internal");
  expect(left()).toHaveLength(5);
  await fail(["finance", "empresa", "loans"], 403, "forbidden");
  expect(left()).toEqual([contact]);
});

it("forgets a book that is not found, and one that the new list does not bring", async () => {
  const notFound = await open();
  await notFound.fail(["finance", "empresa", "loans"], 404, "not_found");
  expect(notFound.left()).toEqual([booksKey, ofPersonal, members, contact]);
  const unlisted = await open();
  unlisted.client.setQueryData(booksKey, [personal]);
  await later();
  expect(unlisted.left()).toEqual([booksKey, ofPersonal, members, contact]);
});

it("forgets the reconciliation of the lost book, whichever of the two it is", async () => {
  const { client } = await open();
  const reconciliation = ["finance", "empresa", "reconciliation", "pessoal", { page: 1 }];
  client.setQueryData(reconciliation, "read before");
  client.setQueryData(booksKey, [company]);
  await later();
  expect(client.getQueryData(reconciliation)).toBeUndefined();
  expect(client.getQueryData(ofCompany)).toBe("read before");
});

it.each([company, personal])("forgets a transfer left behind when the new list does not bring $name, and keeps one of other books", async (lost) => {
  const { client } = await open();
  const transfer = ["finance", "transfers", "retirada", "opening"];
  const ofOthers = ["finance", "transfers", "aporte", "opening"];
  client.setQueryData(transfer, { sender: { book: company }, receiver: { book: personal } });
  client.setQueryData(ofOthers, { sender: null, receiver: { book: { id: "filial", name: "Filial Exemplo" } } });
  // Which books this one has is not known yet.
  const pending = ["finance", "transfers", "chegando", "opening"];
  void client.prefetchQuery({ queryKey: pending, queryFn: () => new Promise(() => {}) });
  client.setQueryData(booksKey, [company, personal].filter((book) => book !== lost));
  await later();
  for (const queryKey of [transfer, pending]) expect(client.getQueryCache().find({ queryKey })).toBeUndefined();
  expect(client.getQueryData(ofOthers)).toBeDefined();
  expect(client.getQueryData(lost === company ? ofPersonal : ofCompany)).toBe("read before");
});

it("reads what is on the screen again after a change of access, and not after a refusal", async () => {
  const { change, client, fail } = await open();
  const queryKey = ["finance", "empresa", "entries"];
  let answer = () => Promise.resolve("read before");
  const query = new QueryObserver(client, { queryKey, queryFn: () => answer(), retry: false, staleTime: Infinity });
  onTestFinished(query.subscribe(() => {}));
  await later();
  answer = () => Promise.reject(new ApiError(new Response(null, { status: 404 }), { error: { code: "not_found", field: null, message: "Erro" } }));
  await fail(["finance", "empresa", "loans"], 403, "forbidden");
  expect(query.getCurrentResult()).toMatchObject({ data: "read before", isError: false });
  await change({ role: "assistant" });
  expect(query.getCurrentResult().isError).toBe(true);
});

it.each([
  { what: "Financeiro", to: { permissions: ["customer:read"] as Workspace["permissions"] } },
  { what: "the role", to: { role: "broker" as const } },
])("takes away the notices with an amount when $what is lost, and leaves the ones without data", async ({ to }) => {
  render(<Toaster />);
  const { change } = await open();
  act(() => {
    leavesWithAccess(toast.success("A taxa do mês, R$ 250,00, ficou com você.", lastingNotice));
    toast.warning("O que você digitou não foi salvo.", lastingNotice);
  });
  await change({ permissions: [...permissions, "finance:manage"] as Workspace["permissions"] });
  expect(screen.getByText(/R\$ 250,00/)).toBeInTheDocument();
  await change(to);
  await waitFor(() => expect(screen.queryByText(/R\$ 250,00/)).not.toBeInTheDocument());
  expect(screen.getByText("O que você digitou não foi salvo.")).toBeInTheDocument();
  act(() => void toast.dismiss());
});
