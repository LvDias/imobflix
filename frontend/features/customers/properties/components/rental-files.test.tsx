import { File as NodeFile } from "node:buffer";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { RecordRows } from "@/components/shared/record-rows";
import { RecordSection } from "@/components/shared/record-section";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import "@/test/nothing-seen";
import { RentalFiles } from "./rental-files";

type RentalFile = components["schemas"]["PropertyRentalFileDto"];
const contract: RentalFile = {
  id: "contrato",
  kind: "contract",
  file_name: "contrato.pdf",
  content_type: "application/pdf",
  size_bytes: 2048,
  created_at: "2026-12-20T12:00:00Z",
  sent_by: null,
};
const path = "*/api/properties/imovel/rentals/locacao/files";

let files: RentalFile[];
let canChange: boolean;

beforeEach(() => {
  files = [contract];
  canChange = true;
  server.use(http.get(path, () => HttpResponse.json({ data: files, can_send: canChange, can_remove: canChange })));
});

const open = () =>
  renderSignedIn(
    <main tabIndex={-1}>
      <RentalFiles propertyId="imovel" rentalId="locacao" />
      <input aria-label="Outro campo" />
      <Toaster />
    </main>,
    ["customer:document", "property:read", "property:write"],
    "individual",
    true,
  );
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const send = async (kind: string, name: string) => {
  await userEvent.selectOptions(await screen.findByLabelText("Tipo do documento"), kind);
  await userEvent.upload(
    screen.getByLabelText("Arquivo", { selector: "input" }),
    new NodeFile(["%PDF"], name, { type: "application/pdf" }) as unknown as File,
  );
};

describe("the files of a rental", () => {
  it.each([
    [false, "Locação Falta o contrato assinado"],
    [true, "Locação"],
  ])("says it in the closed row, only of a rental in force (ended: %s)", async (hasEnded, name) => {
    files = [];
    const { client } = renderSignedIn(
      <RecordRows>
        <RecordSection id="locacao" title="Locação">
          <RentalFiles propertyId="imovel" rentalId="locacao" hasEnded={hasEnded} />
        </RecordSection>
      </RecordRows>,
      ["customer:document", "property:read", "property:write"],
      "individual",
      true,
    );
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(await screen.findByRole("button", { name, expanded: false })).toBeInTheDocument();
  });

  it("says that the contract is missing until it is sent, with its name out of the address", async () => {
    files = [];
    const sent: { address: string; name: string | null }[] = [];
    server.use(
      http.post(path, ({ request }) => {
        sent.push({ address: new URL(request.url).search, name: request.headers.get("X-File-Name") });
        files = [contract];
        return HttpResponse.json({ data: contract }, { status: 201 });
      }),
    );
    open();
    expect(await screen.findByText("Falta o contrato assinado.")).toBeInTheDocument();
    expect(screen.queryByText(/^Para trocar um arquivo/)).not.toBeInTheDocument();
    await send("Contrato", "contrato novo.pdf");
    expect(await screen.findByText("contrato.pdf", { selector: "p" })).toBeInTheDocument();
    expect(sent).toEqual([{ address: "?kind=contract", name: "contrato%20novo.pdf" }]);
    expect(screen.queryByText("Falta o contrato assinado.")).not.toBeInTheDocument();
    expect(screen.getByText("Para trocar um arquivo, envie o novo e depois remova o antigo.")).toBeInTheDocument();
  });

  it("only opens them when the API takes no change", async () => {
    canChange = false;
    const replace = vi.fn();
    vi.spyOn(window, "open").mockReturnValue({ location: { replace }, close: vi.fn() } as unknown as Window);
    server.use(http.post(`${path}/contrato/reveals`, () => HttpResponse.json({ data: { url: "https://arquivos.test/x" } })));
    open();
    await press(/^Arquivos/);
    await press(/^Abrir/);
    await waitFor(() => expect(replace).toHaveBeenCalledWith("https://arquivos.test/x"));
    expect(screen.queryByRole("button", { name: /^(Remover|Escolher)/ })).not.toBeInTheDocument();
  });

  it("keeps the reason, with the focus, when the refusal takes the sending away", async () => {
    server.use(
      http.post(path, () => {
        canChange = false;
        return HttpResponse.json(
          { error: { code: "refused", field: null, message: "Esta locação não recebe mais arquivos." } },
          { status: 409 },
        );
      }),
    );
    open();
    await press(/^Arquivos/);
    await send("Vistoria", "vistoria.pdf");
    const reason = await screen.findByText("Esta locação não recebe mais arquivos.");
    await waitFor(() => expect(document.activeElement).toContainElement(reason));
    expect(screen.queryByRole("button", { name: "Escolher arquivo" })).not.toBeInTheDocument();
  });

  it("says in both closed lines that a file is on its way, and then that it was not sent", async () => {
    let refuse = () => {};
    const waiting = new Promise<void>((resolve) => (refuse = resolve));
    server.use(
      http.post(path, async () => {
        await waiting;
        canChange = false;
        return HttpResponse.json(
          { error: { code: "refused", field: null, message: "Esta locação não recebe mais arquivos." } },
          { status: 409 },
        );
      }),
    );
    renderSignedIn(
      <RecordRows>
        <RecordSection id="locacao" title="Locação">
          <RentalFiles propertyId="imovel" rentalId="locacao" />
        </RecordSection>
      </RecordRows>,
      ["customer:document", "property:read", "property:write"],
      "individual",
      true,
    );
    await press("Locação");
    await press(/^Arquivos/);
    await send("Vistoria", "vistoria.pdf");
    await press("Arquivos");
    expect(
      await screen.findByRole("button", { name: "Arquivos Enviando 1 arquivo · 1 arquivo, com o contrato assinado" }),
    ).toBeInTheDocument();
    await press("Locação");
    expect(await screen.findByRole("button", { name: "Locação Enviando 1 arquivo" })).toBeInTheDocument();
    refuse();
    // The refusal takes the sending away, and the row still says it.
    await userEvent.click(await screen.findByRole("button", { name: "Locação 1 arquivo não foi enviado" }));
    await press("Arquivos 1 arquivo não foi enviado · 1 arquivo, com o contrato assinado");
    expect(await screen.findByText("Esta locação não recebe mais arquivos.")).toBeInTheDocument();
  });

  it("says in the closed line that a file was refused before it left the device, until another one is sent", async () => {
    server.use(http.post(path, () => HttpResponse.json({ data: contract }, { status: 201 })));
    open();
    await press(/^Arquivos/);
    await userEvent.selectOptions(await screen.findByLabelText("Tipo do documento"), "Vistoria");
    await userEvent.setup({ applyAccept: false }).upload(
      screen.getByLabelText("Arquivo", { selector: "input" }),
      new File(["HEIC"], "IMG_1.HEIC"),
    );
    await press("Arquivos");
    await press("Arquivos 1 arquivo não foi enviado · 1 arquivo, com o contrato assinado");
    await send("Vistoria", "vistoria.pdf");
    expect(await screen.findByText("Arquivo enviado.")).toBeInTheDocument();
    await press("Arquivos");
    expect(screen.getByRole("button", { name: "Arquivos 1 arquivo, com o contrato assinado" })).toBeInTheDocument();
  });

  // A click in Safari leaves the focus on what is around the button.
  it.each([
    ["leaves the focus with who went on to another field before the refusal", () => screen.getByLabelText("Outro campo"), false],
    ["brings the reason to who is still around the files", () => screen.getByRole("main"), true],
  ])("%s", async (_, place, isBrought) => {
    let refuse = () => {};
    const waiting = new Promise<void>((resolve) => (refuse = resolve));
    server.use(
      http.post(path, async () => {
        await waiting;
        canChange = false;
        return HttpResponse.json(
          { error: { code: "refused", field: null, message: "Esta locação não recebe mais arquivos." } },
          { status: 409 },
        );
      }),
    );
    open();
    await press(/^Arquivos/);
    await send("Vistoria", "vistoria.pdf");
    place().focus();
    refuse();
    const reason = await screen.findByText("Esta locação não recebe mais arquivos.");
    if (isBrought) await waitFor(() => expect(reason.closest("[tabindex]")).toHaveFocus());
    else expect(place()).toHaveFocus();
  });

  it.each([
    ["counts as removed when it is gone from the list", true],
    ["says that it may have been removed when it is still there", false],
  ])("a removal without an answer %s", async (_, works) => {
    server.use(
      http.delete(`${path}/contrato`, () => {
        if (works) files = [];
        return HttpResponse.error();
      }),
    );
    open();
    await press(/^Arquivos/);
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
        "Não deu para confirmar se o arquivo “contrato.pdf” foi removido. Verifique sua conexão e confira a lista de arquivos antes de repetir.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Remover/ })).toBeInTheDocument();
  });

  it("removes one after a question, and lands on the title when it was the last", async () => {
    server.use(
      http.delete(`${path}/contrato`, () => {
        files = [];
        return new HttpResponse(null, { status: 204 });
      }),
    );
    open();
    await press(/^Arquivos/);
    await press(/^Remover/);
    const question = within(await screen.findByRole("alertdialog", { name: "Remover este arquivo?" }));
    await userEvent.click(question.getByRole("button", { name: "Remover" }));
    expect(await screen.findByText("Arquivo removido.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Arquivos" })).toHaveFocus());
  });

  it("starts closed with the contract there, and says so in its line", async () => {
    open();
    const line = await screen.findByRole("button", { name: "Arquivos 1 arquivo, com o contrato assinado", expanded: false });
    expect(screen.queryByRole("group", { name: "Arquivos da locação" })).not.toBeInTheDocument();
    await userEvent.click(line);
    expect(within(screen.getByRole("group", { name: "Arquivos da locação" })).getByText("contrato.pdf", { selector: "p" })).toBeInTheDocument();
  });

  it("says that the files are loading, and then that they did not come, never what is missing or there", async () => {
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.get(path, async () => {
        await waiting;
        return new HttpResponse(null, { status: 400 });
      }),
    );
    open();
    expect(screen.getByRole("button", { name: "Arquivos Carregando…", expanded: false })).toBeInTheDocument();
    answer();
    await userEvent.click(await screen.findByRole("button", { name: "Arquivos Não foi possível carregar", expanded: false }));
    expect(screen.getByRole("button", { name: "Tentar novamente" })).toBeInTheDocument();
    expect(screen.queryByText(/contrato assinado/)).not.toBeInTheDocument();
  });

  it("asks for the files of an ended rental only when somebody opens them", async () => {
    const { client } = renderSignedIn(
      <RentalFiles propertyId="imovel" rentalId="locacao" hasEnded />,
      ["customer:document", "property:read"],
      "individual",
      true,
    );
    const line = screen.getByRole("button", { name: "Arquivos Abra para ver", expanded: false });
    expect(client.getQueryState(["customers", "property-rental-files", "imovel", "locacao"])?.fetchStatus).toBe("idle");
    await userEvent.click(line);
    expect(await screen.findByText("contrato.pdf", { selector: "p" })).toBeInTheDocument();
  });
});
