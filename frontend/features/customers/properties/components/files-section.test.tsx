import { File as NodeFile } from "node:buffer";
import { onlineManager } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { dropNoticesWithData } from "@/components/shared/lasting-notice";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import "@/test/nothing-seen";
import { FilesSection } from "./files-section";

type PropertyFile = components["schemas"]["PropertyDocumentDto"];
const everything = ["customer:document", "property:read", "property:write"];
const deed: PropertyFile = {
  id: "escritura",
  kind: "registry_record",
  file_name: "matricula.pdf",
  content_type: "application/pdf",
  size_bytes: 2048,
  created_at: "2026-12-20T12:00:00Z",
};
const path = "*/api/properties/imovel/documents";

let files: PropertyFile[];
let reads: number;

beforeEach(() => {
  files = [deed];
  reads = 0;
  server.use(
    http.get(path, () => {
      reads++;
      return HttpResponse.json({ data: files });
    }),
  );
});

const open = (permissions = everything) =>
  renderSignedIn(
    <>
      <FilesSection id="arquivos" title="Arquivos" property={{ id: "imovel", version: 1 }} />
      <Toaster />
    </>,
    permissions,
    "individual",
    true,
  );
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));

describe("the files of a property", () => {
  it("is neither shown nor read without the permission for documents", async () => {
    const { client } = open(["property:read", "property:write"]);
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(screen.queryByRole("region", { name: "Arquivos" })).not.toBeInTheDocument();
    expect(reads).toBe(0);
  });

  it.each([
    ["counts as removed when it is gone from the list", true],
    ["says that it may have been removed when it is still there", false],
  ])("a removal without an answer %s", async (_, works) => {
    server.use(
      http.delete(`${path}/:document_id`, () => {
        if (works) files = [];
        return HttpResponse.error();
      }),
    );
    open();
    await press(/^Remover/);
    const question = within(await screen.findByRole("alertdialog", { name: "Remover este arquivo?" }));
    await userEvent.click(question.getByRole("button", { name: "Remover" }));
    if (works) {
      expect(await screen.findByText("Arquivo removido.")).toBeInTheDocument();
      expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument();
      return;
    }
    expect(
      await screen.findByText(
        "Não deu para confirmar se o arquivo “matricula.pdf” foi removido. Verifique sua conexão e confira a lista de arquivos antes de repetir.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Remover/ })).toBeInTheDocument();
    // It says the name of the file.
    act(() => dropNoticesWithData());
    await waitFor(() => expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument());
  });

  it("only opens them for who does not change the property", async () => {
    open(["customer:document", "property:read"]);
    expect(await screen.findByRole("button", { name: /^Abrir/ })).toBeInTheDocument();
    expect(screen.getByText("Matrícula")).toBeInTheDocument();
    expect(screen.getByText("Cada abertura e cada prévia ficam registradas na auditoria.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Remover/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Escolher arquivo" })).not.toBeInTheDocument();
  });

  it("says that a file may have been sent without waiting for the network to come back", async () => {
    files = [];
    const { client } = open();
    server.use(
      http.post(path, () => {
        files = [{ ...deed, file_name: "chegou.pdf" }];
        return HttpResponse.error();
      }),
    );
    await screen.findByText("Nenhum arquivo.");
    const back = loseNetworkIn(client, path);
    await userEvent.selectOptions(await screen.findByLabelText("Tipo do documento"), "Matrícula");
    await userEvent.upload(
      screen.getByLabelText("Arquivo", { selector: "input" }),
      new NodeFile(["%PDF"], "chegou.pdf", { type: "application/pdf" }) as unknown as File,
    );
    expect(await screen.findByText(/^Não deu para confirmar se o arquivo foi enviado\./)).toBeInTheDocument();
    expect(onlineManager.isOnline()).toBe(false);
    expect(screen.queryByRole("button", { name: "Cancelar envio" })).not.toBeInTheDocument();
    back();
    expect(await screen.findByText("chegou.pdf", { selector: "p" })).toBeInTheDocument();
  });

  it("sends a file with its kind, its name out of the address, and shows it", async () => {
    files = [];
    const sent: { kind: string | null; address: string; name: string | null }[] = [];
    server.use(
      http.post(path, ({ request }) => {
        const url = new URL(request.url);
        sent.push({ kind: url.searchParams.get("kind"), address: request.url, name: request.headers.get("X-File-Name") });
        files = [{ ...deed, id: "planta", kind: "floor_plan", file_name: "planta térrea.pdf" }];
        return HttpResponse.json({ data: files[0] }, { status: 201 });
      }),
    );
    open();
    expect(await screen.findByText("Nenhum arquivo.")).toBeInTheDocument();
    const kind = screen.getByLabelText("Tipo do documento");
    expect(within(kind).getAllByRole("option").map(({ textContent }) => textContent).slice(-4)).toEqual([
      "Matrícula",
      "IPTU",
      "Planta",
      "Outro",
    ]);
    await userEvent.selectOptions(kind, "Planta");
    await userEvent.upload(
      screen.getByLabelText("Arquivo", { selector: "input" }),
      new NodeFile(["%PDF"], "planta térrea.pdf", { type: "application/pdf" }) as unknown as File,
    );
    expect(await screen.findByText("planta térrea.pdf", { selector: "p" })).toBeInTheDocument();
    expect(sent).toEqual([{ kind: "floor_plan", address: expect.not.stringContaining("planta"), name: "planta%20t%C3%A9rrea.pdf" }]);
  });

  it("says outside that the file was not sent when the property is gone too", async () => {
    const gone = () => HttpResponse.json({ error: { code: "not_found", field: null, message: "Erro" } }, { status: 404 });
    server.use(http.post(path, gone));
    const { client } = open();
    client.setQueryDefaults(["properties", "record", "imovel"], {
      queryFn: () => Promise.reject(new ApiError(new Response(null, { status: 404 }), { error: { code: "not_found", field: null, message: "Erro" } })),
    });
    client.setQueryData(["properties", "record", "imovel"], {});
    await userEvent.selectOptions(await screen.findByLabelText("Tipo do documento"), "Planta");
    await userEvent.upload(
      screen.getByLabelText("Arquivo", { selector: "input" }),
      new NodeFile(["%PDF"], "planta.pdf", { type: "application/pdf" }) as unknown as File,
    );
    // Here nothing takes the section away, so it is said in both places.
    await waitFor(() => expect(screen.getAllByText(/^O arquivo não foi enviado\. Não encontramos o registro/)).toHaveLength(2));
  });

  it("reads the property again when it takes no more files", async () => {
    server.use(
      http.post(path, () =>
        HttpResponse.json({ error: { code: "refused", field: null, message: "Este imóvel foi removido." } }, { status: 409 }),
      ),
    );
    const { client } = open();
    client.setQueryData(["properties", "imovel"], {});
    await userEvent.selectOptions(await screen.findByLabelText("Tipo do documento"), "Planta");
    await userEvent.upload(
      screen.getByLabelText("Arquivo", { selector: "input" }),
      new NodeFile(["%PDF"], "planta.pdf", { type: "application/pdf" }) as unknown as File,
    );
    expect(await screen.findByText("Este imóvel foi removido.")).toBeInTheDocument();
    expect(client.getQueryState(["properties", "imovel"])?.isInvalidated).toBe(true);
  });

  it("opens the address of the file of this property", async () => {
    const replace = vi.fn();
    vi.spyOn(window, "open").mockReturnValue({ location: { replace }, close: vi.fn() } as unknown as Window);
    server.use(http.post(`${path}/escritura/reveals`, () => HttpResponse.json({ data: { url: "https://arquivos.test/x" } })));
    open();
    await press(/^Abrir/);
    await waitFor(() => expect(replace).toHaveBeenCalledWith("https://arquivos.test/x"));
  });

  it("removes one after a question, and lands on the title when it was the last", async () => {
    server.use(
      http.delete(`${path}/escritura`, () => {
        files = [];
        return new HttpResponse(null, { status: 204 });
      }),
    );
    open();
    await press(/^Remover/);
    const question = within(await screen.findByRole("alertdialog", { name: "Remover este arquivo?" }));
    await userEvent.click(question.getByRole("button", { name: "Remover" }));
    expect(await screen.findByText("Arquivo removido.")).toBeInTheDocument();
    expect(await screen.findByText("Nenhum arquivo.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Arquivos" })).toHaveFocus());
  });
});
