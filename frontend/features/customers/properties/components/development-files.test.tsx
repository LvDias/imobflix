import { File as NodeFile } from "node:buffer";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import "@/test/nothing-seen";
import { DevelopmentFiles } from "./development-files";

type DevelopmentFile = components["schemas"]["DevelopmentFileDto"];
const book: DevelopmentFile = {
  id: "book",
  kind: "book",
  file_name: "book.pdf",
  content_type: "application/pdf",
  size_bytes: 2048,
  created_at: "2026-12-20T12:00:00Z",
};
const path = "*/api/developments/inventado/files";
let files: DevelopmentFile[];

beforeEach(() => {
  files = [book];
  server.use(http.get(path, () => HttpResponse.json({ data: files })));
});

const open = (permissions = ["property:read", "property:write"]) =>
  renderSignedIn(
    <>
      <DevelopmentFiles id="arquivos" title="Arquivos" development={{ id: "inventado" }} />
      <Toaster />
    </>,
    permissions,
    "individual",
    true,
    true,
  );
const choose = async (kind: string, name: string) => {
  await userEvent.selectOptions(await screen.findByLabelText("Tipo do documento"), kind);
  await userEvent.upload(
    screen.getByLabelText("Arquivo", { selector: "input" }),
    new NodeFile(["%PDF"], name, { type: "application/pdf" }) as unknown as File,
  );
};

describe("the files of a development", () => {
  it("shows and opens them for who only reads, without the permission for documents of customers", async () => {
    const replace = vi.fn();
    vi.spyOn(window, "open").mockReturnValue({ location: { replace }, close: vi.fn() } as unknown as Window);
    server.use(http.post(`${path}/book/reveals`, () => HttpResponse.json({ data: { url: "https://arquivos.test/x" } })));
    open(["property:read"]);
    expect(await screen.findByText("Book")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Abrir/ }));
    await waitFor(() => expect(replace).toHaveBeenCalledWith("https://arquivos.test/x"));
    expect(screen.queryByRole("button", { name: /^Remover/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Escolher arquivo" })).not.toBeInTheDocument();
    expect(screen.queryByText(/^Só material da construtora/)).not.toBeInTheDocument();
  });

  it("sends one with its kind, its name out of the address, after saying what it is for", async () => {
    files = [];
    const sent: { kind: string | null; address: string; name: string | null }[] = [];
    server.use(
      http.post(path, ({ request }) => {
        const kind = new URL(request.url).searchParams.get("kind");
        sent.push({ kind, address: request.url, name: request.headers.get("X-File-Name") });
        files = [{ ...book, id: "tabela", kind: "price_list", file_name: "tabela março.pdf" }];
        return HttpResponse.json({ data: files[0] }, { status: 201 });
      }),
    );
    open();
    expect(await screen.findByText("Nenhum arquivo.")).toBeInTheDocument();
    expect(screen.getByText(/^Só material da construtora\. Proposta, contrato/)).toBeInTheDocument();
    expect(screen.getByText("Se enviou um por engano, remova aqui: apagar o cliente não apaga este arquivo.")).toBeInTheDocument();
    expect(screen.getByText(/^A tabela em PDF não muda os preços daqui/)).toBeInTheDocument();
    const options = within(screen.getByLabelText("Tipo do documento")).getAllByRole("option");
    expect(options.map(({ textContent }) => textContent).slice(-4)).toEqual(["Book", "Tabela de preços", "Memorial descritivo", "Outro"]);
    await choose("Tabela de preços", "tabela março.pdf");
    expect(await screen.findByText("tabela março.pdf", { selector: "p" })).toBeInTheDocument();
    expect(sent).toEqual([{ kind: "price_list", address: expect.not.stringContaining("tabela"), name: "tabela%20mar%C3%A7o.pdf" }]);
  });

  it("says the limit with the words of the server", async () => {
    files = Array.from({ length: 50 }, (_, index) => ({ ...book, id: String(index) }));
    open();
    expect(await screen.findByText("Já são 50 arquivos neste empreendimento. Remova algum antes de enviar outro.")).toBeInTheDocument();
  });

  it("reads the development again when it takes no more files", async () => {
    const message = "Este empreendimento foi removido e não recebe mais arquivos.";
    server.use(http.post(path, () => HttpResponse.json({ error: { code: "refused", field: null, message } }, { status: 409 })));
    const { client } = open();
    const record = ["properties", "developments", "record", "inventado"];
    client.setQueryData(record, {});
    await choose("Outro", "a.pdf");
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(client.getQueryState(record)?.isInvalidated).toBe(true);
  });

  it("removes one after a question, also when the answer is lost, and lands on the title", async () => {
    server.use(
      http.delete(`${path}/book`, () => {
        files = [];
        return HttpResponse.error();
      }),
    );
    open();
    await userEvent.click(await screen.findByRole("button", { name: /^Remover/ }));
    const question = within(await screen.findByRole("alertdialog", { name: "Remover este arquivo?" }));
    await userEvent.click(question.getByRole("button", { name: "Remover" }));
    expect(await screen.findByText("Arquivo removido.")).toBeInTheDocument();
    expect(await screen.findByText("Nenhum arquivo.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Arquivos" })).toHaveFocus());
  });
});
