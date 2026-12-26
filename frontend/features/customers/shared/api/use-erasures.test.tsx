import { File as NodeFile } from "node:buffer";
import { onlineManager } from "@tanstack/react-query";
import { screen, waitFor } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "@/lib/api/client";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import { renderSignedIn } from "../components/test-support";
import { erasureDocumentAddress, useErasures, useErasureWrites } from "./use-erasures";

const contact = "0193e0a0-0000-7000-8000-0000000000b1";
const sending = () => {};
// Vitest cannot send the bytes of a file of jsdom.
const file = new NodeFile(["%PDF-1.7 pedido"], "pedido.pdf", { type: "application/pdf" }) as unknown as File;

function fieldsOf(form: string) {
  const parts = form.matchAll(/ name="(\w+)"[^]*?\r\n\r\n([^]*?)\r\n--/g);
  return Object.fromEntries([...parts].map(([, name, value]) => [name, value]));
}

let writes: ReturnType<typeof useErasureWrites>;
let asked: string[];

function Probe() {
  const { data } = useErasures({ contact_id: contact, status: "open" });
  // eslint-disable-next-line react-hooks/globals -- the test calls what the screen would call
  writes = useErasureWrites();
  return <p>{data ? `${data.meta.total} pedidos` : "Lendo"}</p>;
}
const open = (kind: "agency" | "individual" = "agency") => renderSignedIn(<Probe />, ["customer:read"], kind);
const refuse = (status: number, field: string | null = null) =>
  HttpResponse.json({ error: { code: "refused", message: "Recusado.", field } }, { status });

beforeEach(async () => {
  const native = await new Response(new URLSearchParams("a=b")).formData();
  vi.stubGlobal("FormData", native.constructor);
  asked = [];
  server.use(
    http.get("*/api/erasure-requests", ({ request }) => {
      asked.push(new URL(request.url).search);
      return HttpResponse.json({ data: [], meta: { page: 1, per_page: 20, total: 2 } });
    }),
  );
});

afterEach(() => vi.unstubAllGlobals());

describe("requests to erase", () => {
  it("reads the ones of a customer, and nothing in an individual account", async () => {
    const { unmount } = open();
    expect(await screen.findByText("2 pedidos")).toBeInTheDocument();
    expect(asked).toEqual([`?contact_id=${contact}&status=open&page=1&per_page=20`]);
    unmount();
    open("individual");
    expect(screen.getByText("Lendo")).toBeInTheDocument();
    expect(asked).toHaveLength(1);
  });

  it.each([
    ["the whole customer", undefined, undefined, {}],
    ["one block, with the file", { block: "rg" } as const, file, { block: "rg", file: "%PDF-1.7 pedido" }],
    ["one file", { document_id: "arquivo" }, undefined, { document_id: "arquivo" }],
  ])("asks for %s as a form, and reads the list again", async (_, target, attached, extra) => {
    let sent: object = {};
    let type: string | null = null;
    server.use(
      http.post(`*/api/contacts/${contact}/erasure-requests`, async ({ request }) => {
        type = request.headers.get("Content-Type");
        sent = fieldsOf(await request.text());
        return HttpResponse.json({ data: { id: "pedido" } }, { status: 201 });
      }),
    );
    open();
    await screen.findByText("2 pedidos");
    const values = { reason: "Pediu por e-mail", password: "senha inventada", target, file: attached };
    expect(await writes.ask(contact, values, sending)).toEqual({ id: "pedido" });
    expect(type).toMatch(/^multipart\/form-data; boundary=/);
    expect(sent).toEqual({ reason: "Pediu por e-mail", current_password: "senha inventada", ...extra });
    await waitFor(() => expect(asked).toHaveLength(2));
  });

  it("tells apart data that a closed deal keeps from a request that was made", async () => {
    const retained = { closed_on: "2026-03-10", allowed_on: "2031-03-10", of_rental: false };
    server.use(http.post("*/api/contacts/:id/erasure-requests", () => HttpResponse.json({ data: retained })));
    open();
    expect(await writes.ask(contact, { reason: "x", password: "y" }, sending)).toEqual({ retained });
  });

  it("says that a request may have been made without waiting for the network to come back", async () => {
    server.use(http.post("*/api/contacts/:id/erasure-requests", () => HttpResponse.error()));
    const { client } = open();
    await screen.findByText("2 pedidos");
    loseNetworkIn(client, "*/api/erasure-requests");
    await expect(writes.ask(contact, { reason: "x", password: "y" }, sending)).rejects.toThrow();
    await waitFor(() => expect(onlineManager.isOnline()).toBe(false));
  });

  it("keeps the field of a refusal", async () => {
    server.use(http.post("*/api/contacts/:id/erasure-requests", () => refuse(422, "current_password")));
    open();
    const error = await writes.ask(contact, { reason: "x", password: "y" }, sending).catch((error) => error);
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 422, detail: { field: "current_password" } });
  });

  it("attaches the file with the password, contests what was read and cancels", async () => {
    const sent: unknown[] = [];
    server.use(
      http.post("*/api/erasure-requests/pedido/:action", async ({ params, request }) => {
        const type = request.headers.get("Content-Type")?.split(";")[0];
        const body = await request.text();
        sent.push([params.action, type, type === "multipart/form-data" ? fieldsOf(body) : body]);
        return new HttpResponse(null, { status: 204 });
      }),
    );
    open();
    await screen.findByText("2 pedidos");
    await writes.attach("pedido", { file, password: "senha inventada" }, sending);
    await writes.contest("pedido", { reason: "Ainda atendo", is_attached: false });
    await writes.cancel("pedido");
    expect(sent).toEqual([
      ["attachment", "multipart/form-data", { file: "%PDF-1.7 pedido", current_password: "senha inventada" }],
      ["contest", "application/json", '{"reason":"Ainda atendo","is_attached":false}'],
      ["cancel", undefined, ""],
    ]);
  });

  it("reads the list again also after a refusal", async () => {
    server.use(http.post("*/api/erasure-requests/:id/contest", () => refuse(409)));
    open();
    await screen.findByText("2 pedidos");
    await expect(writes.contest("pedido", { reason: "x", is_attached: true })).rejects.toMatchObject({ status: 409 });
    await waitFor(() => expect(asked).toHaveLength(2));
  });

  it("gives the address of the document", async () => {
    server.use(
      http.post("*/api/erasure-requests/pedido/attachment/reveals", () =>
        HttpResponse.json({ data: { url: "https://arquivos.exemplo.com/pedido" } }),
      ),
    );
    expect(await erasureDocumentAddress("pedido")).toBe("https://arquivos.exemplo.com/pedido");
  });
});
