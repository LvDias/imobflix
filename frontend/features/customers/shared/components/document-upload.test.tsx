import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { RecordRows } from "@/components/shared/record-rows";
import { RecordSection } from "@/components/shared/record-section";
import { ApiError } from "@/lib/api/client";
import { DocumentUpload, documentKindLabels, type UploadDocument } from "./document-upload";
import { refusal, renderSignedIn } from "./test-support";

const pdf = new File(["%PDF"], "documento.pdf", { type: "application/pdf" });
const input = () => screen.getByLabelText<HTMLInputElement>("Arquivo", { selector: "input" });
const chooseKind = () => userEvent.selectOptions(screen.getByLabelText("Tipo do documento"), "RG ou CNH");

const coded = (status: number, code: string, message: string) =>
  new ApiError(new Response(null, { status }), { error: { code, field: null, message } });

function sized(size: number) {
  const file = new File(["%PDF"], "grande.pdf", { type: "application/pdf" });
  Object.defineProperty(file, "size", { value: size });
  return file;
}

describe("DocumentUpload", () => {
  it("asks for the kind before the file", async () => {
    renderSignedIn(<DocumentUpload kinds={documentKindLabels} savedCount={0} upload={vi.fn()} />);
    const button = screen.getByRole("button", { name: "Escolher arquivo" });
    expect(button).toHaveAccessibleDescription(
      "Escolha o tipo e depois o arquivo: o envio começa na hora. PDF, JPG, PNG ou WebP, até 20 MB.",
    );
    await userEvent.click(button);
    expect(screen.getByText("Escolha o tipo do documento.")).toBeInTheDocument();
    expect(screen.getByLabelText("Tipo do documento")).toHaveFocus();
  });

  it("sends one file with its kind and shows the progress", async () => {
    let finish = () => {};
    const upload = vi.fn<UploadDocument>((_document, { onProgress }) => {
      onProgress(0.426);
      return new Promise<void>((resolve) => (finish = resolve));
    });
    renderSignedIn(<DocumentUpload kinds={documentKindLabels} savedCount={49} upload={upload} />);
    await chooseKind();
    await userEvent.upload(input(), pdf);
    expect(await screen.findByText("Enviando… 42%")).toBeInTheDocument();
    expect(upload.mock.calls[0][0]).toEqual({ file: pdf, kind: "identity" });
    expect(screen.getByRole("button", { name: "Escolher arquivo" })).toHaveAttribute("aria-disabled", "true");
    finish();
    expect(await screen.findByText("Arquivo enviado.")).toBeInTheDocument();
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
  });

  it("cancels the request itself", async () => {
    let signal: AbortSignal | undefined;
    const upload: UploadDocument = (_document, options) =>
      new Promise((_resolve, reject) => {
        signal = options.signal;
        options.signal.addEventListener("abort", () => reject(options.signal.reason));
      });
    renderSignedIn(<DocumentUpload kinds={documentKindLabels} savedCount={0} upload={upload} />);
    await chooseKind();
    await userEvent.upload(input(), pdf);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar envio" }));
    expect(signal?.aborted).toBe(true);
    expect(await screen.findByText("Envio cancelado.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Escolher arquivo" })).toHaveFocus();
    expect(screen.queryByText(/O envio falhou/)).not.toBeInTheDocument();
  });

  it("shows which file was chosen, until it is cancelled or another one is refused", async () => {
    const upload: UploadDocument = (_document, { signal }) =>
      new Promise((_resolve, reject) => signal.addEventListener("abort", () => reject(signal.reason)));
    renderSignedIn(<DocumentUpload kinds={documentKindLabels} savedCount={0} upload={upload} />);
    await chooseKind();
    await userEvent.upload(input(), pdf);
    expect(await screen.findByText("documento.pdf")).toBeInTheDocument();
    expect(screen.getByText("1 KB")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar envio" }));
    expect(screen.queryByText("documento.pdf")).not.toBeInTheDocument();
    await userEvent.upload(input(), pdf);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar envio" }));
    await userEvent.setup({ applyAccept: false }).upload(input(), new File(["GIF"], "foto.gif", { type: "image/gif" }));
    expect(await screen.findByText("Este arquivo não é PDF, JPG, PNG ou WebP.")).toBeInTheDocument();
    expect(screen.queryByText("foto.gif")).not.toBeInTheDocument();
  });

  it.each(["refused", "server_full"])("says why the API refused: %s", async (code) => {
    const error = new ApiError(new Response(null, { status: 409 }), {
      error: { code, field: null, message: "Este imóvel foi removido." },
    });
    renderSignedIn(<DocumentUpload kinds={documentKindLabels} savedCount={0} upload={() => Promise.reject(error)} />);
    await chooseKind();
    await userEvent.upload(input(), pdf);
    expect(await screen.findByText("Este imóvel foi removido.")).toBeInTheDocument();
  });

  it.each([
    [new File(["GIF"], "foto.gif", { type: "image/gif" }), "Este arquivo não é PDF, JPG, PNG ou WebP."],
    [new File(["HEIC"], "IMG_1.HEIC"), "Fotos HEIC ainda não são aceitas. Envie o documento em PDF, ou a foto em JPG. No iPhone, o app Notas escaneia em PDF."],
    [sized(20 * 1024 * 1024 + 1), "O arquivo passa de 20 MB. Envie uma versão menor."],
  ])("refuses %o before sending", async (file, problem) => {
    const upload = vi.fn();
    renderSignedIn(<DocumentUpload kinds={documentKindLabels} savedCount={0} upload={upload} />);
    await chooseKind();
    await userEvent.setup({ applyAccept: false }).upload(input(), file);
    expect(await screen.findByText(problem)).toBeInTheDocument();
    expect(upload).not.toHaveBeenCalled();
  });

  it.each([
    [refusal(422, "file", "Este arquivo não é PDF, JPG, PNG ou WebP."), "Este arquivo não é PDF, JPG, PNG ou WebP."],
    [refusal(400, null, "Erro"), "O envio falhou. Tente de novo."],
    [
      refusal(404, null, "Erro"),
      "O arquivo não foi enviado. Não encontramos o registro onde ele ficaria: pode ter saído da sua lista.",
    ],
    [coded(503, "server_busy", "Muitos envios ao mesmo tempo."), "Muitos envios ao mesmo tempo."],
    [refusal(500, null, "Erro"), "Não deu para confirmar se o arquivo foi enviado. Confira a lista antes de repetir."],
    [
      new Error("rede"),
      "Não deu para confirmar se o arquivo foi enviado. Verifique sua conexão e confira a lista antes de repetir.",
    ],
  ])("explains a refusal: %s", async (error, problem) => {
    renderSignedIn(<DocumentUpload kinds={documentKindLabels} savedCount={0} upload={() => Promise.reject(error)} />);
    await chooseKind();
    await userEvent.upload(input(), sized(20 * 1024 * 1024));
    expect(await screen.findByText(problem)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("progressbar")).not.toBeInTheDocument());
  });

  it("brings a refusal into view, and announces the same one again", async () => {
    // jsdom has neither this nor a layout: the button is said to be on the screen.
    const scrolled = vi.fn();
    Element.prototype.scrollIntoView = scrolled;
    renderSignedIn(<DocumentUpload kinds={documentKindLabels} savedCount={0} upload={vi.fn()} />);
    await chooseKind();
    const button = screen.getByRole("button", { name: "Escolher arquivo" });
    vi.spyOn(button, "getBoundingClientRect").mockReturnValue({ top: 10, bottom: 50 } as DOMRect);
    const refuse = async () => {
      await userEvent.click(button);
      await userEvent.setup({ applyAccept: false }).upload(input(), new File(["HEIC"], "IMG_1.HEIC"));
      button.focus();
      return screen.findByRole("alert");
    };
    const first = await refuse();
    const second = await refuse();
    expect(second).not.toBe(first);
    expect(scrolled.mock.contexts.some((element) => element === second.parentElement)).toBe(true);
    Reflect.deleteProperty(Element.prototype, "scrollIntoView");
  });

  it("says in the closed row that a file is on its way or was not sent, without its name or kind", async () => {
    let settle: { resolve: () => void; reject: (error: Error) => void };
    const upload: UploadDocument = (_document, { signal }) =>
      new Promise<void>((resolve, reject) => {
        settle = { resolve, reject };
        signal.addEventListener("abort", () => reject(signal.reason));
      });
    const inRow = (savedCount: number) => (
      <RecordRows>
        <RecordSection id="arquivos" title="Arquivos">
          <DocumentUpload kinds={documentKindLabels} savedCount={savedCount} upload={upload} />
        </RecordSection>
      </RecordRows>
    );
    renderSignedIn(inRow(0));
    const row = (name: string, expanded = false) => screen.findByRole("button", { name, expanded });
    const send = async () => {
      await userEvent.click(await screen.findByRole("button", { name: /^Arquivos/, expanded: false }));
      await chooseKind();
      await userEvent.upload(input(), pdf);
      await userEvent.click(await row("Arquivos", true));
    };
    await send();
    expect(await row("Arquivos Enviando 1 arquivo")).toBeInTheDocument();
    settle!.reject(new Error("rede"));
    expect(await row("Arquivos Confira se o arquivo foi enviado")).toBeInTheDocument();
    await send();
    settle!.reject(refusal(422, "file", "Este arquivo não é PDF, JPG, PNG ou WebP."));
    expect(await row("Arquivos 1 arquivo não foi enviado")).toBeInTheDocument();
    await send();
    settle!.resolve();
    expect(await row("Arquivos")).toBeInTheDocument();
    await send();
    await userEvent.click(await row("Arquivos Enviando 1 arquivo"));
    await userEvent.click(screen.getByRole("button", { name: "Cancelar envio" }));
    await userEvent.click(await row("Arquivos", true));
    expect(await row("Arquivos")).toBeInTheDocument();
  });

  it("does not take a full list for a file that was not sent", async () => {
    renderSignedIn(
      <RecordRows>
        <RecordSection id="arquivos" title="Arquivos">
          <DocumentUpload kinds={documentKindLabels} savedCount={50} upload={vi.fn()} />
        </RecordSection>
      </RecordRows>,
    );
    expect(await screen.findByRole("button", { name: "Arquivos", expanded: false })).toBeInTheDocument();
  });

  it("stops at 50 files", async () => {
    renderSignedIn(<DocumentUpload kinds={documentKindLabels} savedCount={50} upload={vi.fn()} />);
    expect(screen.getByText("Já são 50 arquivos aqui. Remova algum antes de enviar outro.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Escolher arquivo" })).toHaveAttribute("aria-disabled", "true");
  });
});
