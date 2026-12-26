import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import { Activity, useContext } from "react";
import { toast } from "sonner";
import { afterEach, expect, test, vi } from "vitest";
import { ApiError } from "@/lib/api/client";
import { currentUserKey } from "@/lib/session";
import { AreaPage, AreaWatch, forgetMember, useScope, type Area } from "./area-watch";
import { SheetPage } from "./form-sheet";

vi.mock("sonner", () => ({ toast: { warning: vi.fn() } }));
afterEach(() => vi.clearAllMocks());

const refusal = (status: number, code: string) =>
  new ApiError(new Response(null, { status }), { error: { code, field: null, message: "Erro" } });
const user = (role: string, permissions: string[], id = "conta") => ({ workspace: { id, role, permissions } });

function Page({ readingKey, scope, read }: { readingKey: string[]; scope?: string; read: () => Promise<unknown> }) {
  useScope(scope);
  const { data } = useQuery({ queryKey: readingKey, queryFn: read, retry: false });
  const page = useContext(SheetPage);
  if (!data) return <p>Vazio</p>;
  return (
    <>
      <h1 tabIndex={-1}>{String(data)}</h1>
      <div data-slot="form-sheet-footer" data-page={page} data-dirty />
    </>
  );
}

async function open(area: Area, readingKey: string[], { scope, data }: { scope?: string; data?: [string[], unknown][] } = {}) {
  const client = new QueryClient();
  client.setQueryData(currentUserKey, user("owner", ["finance:access", "property:read"]));
  client.setQueryData(["finance", "books"], [{ id: "pessoal" }, { id: "empresa" }]);
  for (const [key, value] of data ?? []) client.setQueryData(key, value);
  const read = vi.fn<() => Promise<unknown>>(async () => "Dado lido");
  const tree = (mode: "visible" | "hidden") => (
    <QueryClientProvider client={client}>
      <AreaWatch />
      <Activity mode={mode}>
        <AreaPage area={area}>
          <Page readingKey={readingKey} scope={scope} read={read} />
        </AreaPage>
      </Activity>
    </QueryClientProvider>
  );
  const { rerender } = render(tree("visible"));
  expect(await screen.findByText("Dado lido")).toBeInTheDocument();
  return {
    client,
    read,
    hide: () => rerender(tree("hidden")),
    show: () => rerender(tree("visible")),
    remove: () => rerender(<QueryClientProvider client={client}><AreaWatch /></QueryClientProvider>),
  };
}
const change = (run: () => unknown) => act(async () => void (await run()));
const refuse = (client: QueryClient, queryKey: string[], error: Error) =>
  change(() => client.fetchQuery({ queryKey, queryFn: () => Promise.reject(error), retry: false }).catch(() => {}));

test.each([
  { name: "another role", next: user("broker", ["finance:access", "property:read"]) },
  { name: "a permission less", next: user("owner", ["property:read"]) },
])("$name: a page left behind forgets what it showed, and says once on the way back what was lost", async ({ next }) => {
  const areas: [Area, string[]][] = [
    ["finance", ["finance", "pessoal", "entries"]],
    ["properties", ["properties", "places"]],
    ["workspace-people", ["workspace-people", "members", "1"]],
  ];
  for (const [area, key] of areas) {
    vi.mocked(toast.warning).mockClear();
    const { client, read, hide, show } = await open(area, key);
    hide();
    read.mockRejectedValue(refusal(500, "internal"));
    await change(() => client.setQueryData(currentUserKey, next));
    expect(client.getQueryData(key)).toBeUndefined();
    await waitFor(() => expect(screen.queryByText("Dado lido")).not.toBeInTheDocument());
    expect(toast.warning).not.toHaveBeenCalled();
    show();
    expect(screen.queryByText("Dado lido")).not.toBeInTheDocument();
    await waitFor(() => expect(toast.warning).toHaveBeenCalledExactlyOnceWith("O que você digitou não foi salvo.", expect.anything()));
    hide();
    show();
    expect(toast.warning).toHaveBeenCalledOnce();
    document.body.replaceChildren();
  }
});

test.each([
  { name: "one more permission", next: user("owner", ["finance:access", "property:read", "member:read"]) },
  { name: "another account, which has its own cleaning", next: user("broker", [], "outra") },
])("$name: nothing is dropped", async ({ next }) => {
  const { client, hide } = await open("finance", ["finance", "pessoal", "entries"]);
  hide();
  await change(() => client.setQueryData(currentUserKey, next));
  expect(client.getQueryData(["finance", "pessoal", "entries"])).toBe("Dado lido");
});

test("a page left behind that goes away for good says what was lost with it", async () => {
  const { client, hide, remove } = await open("finance", ["finance", "pessoal", "entries"]);
  hide();
  await change(() => client.setQueryData(currentUserKey, user("broker", [])));
  remove();
  expect(toast.warning).toHaveBeenCalledOnce();
});

test("a reading refused by the API takes the whole area, also on the screen, and only that area", async () => {
  const { client, read } = await open("finance", ["finance", "pessoal", "entries"], {
    data: [[["finance", "empresa", "loans"], "Empréstimo"], [["properties", "places"], "Lugares"]],
  });
  read.mockRejectedValue(refusal(403, "forbidden"));
  await refuse(client, ["finance", "empresa", "summary"], refusal(403, "forbidden"));
  await waitFor(() => expect(screen.getByText("Vazio")).toBeInTheDocument());
  expect(client.getQueryData(["finance", "empresa", "loans"])).toBeUndefined();
  expect(client.getQueryData(["properties", "places"])).toBe("Lugares");
  expect(toast.warning).toHaveBeenCalledOnce();
  expect(read.mock.calls.length).toBeLessThan(5);
});

test.each([
  { name: "new terms", error: refusal(403, "terms_outdated") },
  { name: "a refusal that is not of the API", error: refusal(403, "") },
  { name: "a failure of the server", error: refusal(500, "internal") },
])("$name takes nothing", async ({ error }) => {
  const { client } = await open("finance", ["finance", "pessoal", "entries"]);
  await refuse(client, ["finance", "empresa", "summary"], error);
  expect(screen.getByText("Dado lido")).toBeInTheDocument();
  expect(toast.warning).not.toHaveBeenCalled();
});

test("a new list without the book takes what a page left behind read of it, and not of the other", async () => {
  const other: [string[], unknown] = [["finance", "empresa", "loans"], "Empréstimo"];
  const { client, read, hide, show } = await open("finance", ["finance", "pessoal", "entries"], { scope: "pessoal", data: [other] });
  hide();
  read.mockRejectedValue(refusal(500, "internal"));
  await change(() => client.setQueryData(["finance", "books"], [{ id: "empresa" }]));
  expect(client.getQueryData(["finance", "pessoal", "entries"])).toBeUndefined();
  expect(client.getQueryData(other[0])).toBe("Empréstimo");
  show();
  expect(screen.queryByText("Dado lido")).not.toBeInTheDocument();
  await waitFor(() => expect(toast.warning).toHaveBeenCalledOnce());
});

test("a page of another book keeps what was typed when a book is lost", async () => {
  const { client, hide, show } = await open("finance", ["finance", "pessoal", "entries"], { scope: "pessoal" });
  hide();
  await refuse(client, ["finance", "empresa", "catalog"], refusal(404, "not_found"));
  await change(() => client.setQueryData(["finance", "books"], [{ id: "pessoal" }]));
  show();
  expect(screen.getByText("Dado lido")).toBeInTheDocument();
  expect(toast.warning).not.toHaveBeenCalled();
});

test("a book that is not found leaves the memory, and an invoice that is not found takes nothing else", async () => {
  const { client } = await open("properties", ["properties", "places"], { data: [[["finance", "empresa", "loans"], "Empréstimo"]] });
  await refuse(client, ["finance", "empresa", "invoice"], refusal(404, "not_found"));
  expect(client.getQueryData(["finance", "empresa", "loans"])).toBe("Empréstimo");
  await refuse(client, ["finance", "empresa", "catalog"], refusal(404, "not_found"));
  expect(client.getQueryData(["finance", "empresa", "loans"])).toBeUndefined();
});

test.each([refusal(403, "forbidden"), refusal(404, "not_found")])("a property refused takes its parts: %s", async (error) => {
  const parts = ["property-owners", "property-registry-number", "property-authorizations", "property-files"];
  const { client } = await open("finance", ["finance", "pessoal", "entries"], {
    data: ["imovel", "outro"].flatMap((id) => [
      ...parts.map((part): [string[], unknown] => [["customers", part, id, "x"], "Parte"]),
      [["properties", "record", id], "Imóvel"] as [string[], unknown],
    ]),
  });
  await refuse(client, ["properties", "record", "imovel"], error);
  for (const part of parts) expect(client.getQueryData(["customers", part, "imovel", "x"])).toBeUndefined();
  const isKept = error.status === 404;
  for (const part of parts) expect(client.getQueryData(["customers", part, "outro", "x"])).toBe(isKept ? "Parte" : undefined);
  expect(client.getQueryData(["properties", "record", "outro"])).toBe(isKept ? "Imóvel" : undefined);
});

test("somebody removed leaves the lists of people, in this tab and in the others", async () => {
  const data: [string[], unknown][] = [[["finance", "members"], ["Ana"]], [["workspace-people", "members", "2"], ["Ana"]]];
  const here = await open("finance", ["finance", "pessoal", "entries"], { data });
  await change(() => forgetMember(here.client));
  for (const [key] of data) expect(here.client.getQueryData(key)).toBeUndefined();
  for (const [key, value] of data) here.client.setQueryData(key, value);
  const otherTab = new BroadcastChannel("member-removal");
  otherTab.postMessage(null);
  await waitFor(() => expect(here.client.getQueryData(["finance", "members"])).toBeUndefined());
  otherTab.close();
  expect(screen.getByText("Dado lido")).toBeInTheDocument();
});
