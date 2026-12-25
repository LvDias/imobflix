import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it } from "vitest";
import { heicDocumentRefused } from "@/components/shared/heic";
import { FileField } from "./file-field";

const heic = new File(["HEIC"], "IMG_1.HEIC");
const pdf = new File(["%PDF-"], "pedido.pdf", { type: "application/pdf" });
const user = userEvent.setup({ applyAccept: false });
const choose = (file: File) => user.upload(screen.getByLabelText("Arquivo"), file);

function Form() {
  const [file, setFile] = useState<File | null>(null);
  const [error, setError] = useState<string>();
  return (
    <>
      <FileField label="Pedido" help="PDF." file={file} error={error} onChange={setFile} disabled={false} ref={null} />
      <button onClick={() => setFile(null)}>Esvaziar</button>
      <button onClick={() => setError("O arquivo foi recusado.")}>Enviar</button>
    </>
  );
}

it("announces the refusal of a file, and again when the next one is refused too", async () => {
  render(<Form />);
  await choose(heic);
  const first = screen.getByRole("alert");
  expect(first.textContent).toBe(heicDocumentRefused);
  await choose(heic);
  expect(screen.getByRole("alert")).not.toBe(first);
  expect(screen.queryByText(/^IMG_1/)).not.toBeInTheDocument();
});

it("says which file was refused when another one stays, until that one is taken out", async () => {
  render(<Form />);
  await choose(pdf);
  await choose(heic);
  expect(screen.getByRole("alert")).toHaveTextContent(`IMG_1.HEIC não entrou, e o arquivo de antes continua. ${heicDocumentRefused}`);
  expect(screen.getByText(/^pedido.pdf/)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Tirar arquivo" }));
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});

it("does not say that a file stays after the form empties it", async () => {
  render(<Form />);
  await choose(pdf);
  await choose(heic);
  await user.click(screen.getByRole("button", { name: "Esvaziar" }));
  expect(screen.queryByText(/o arquivo de antes continua/)).not.toBeInTheDocument();
});

it("gives its place to the refusal of the file that was sent, and takes it back for the next one", async () => {
  render(<Form />);
  await choose(pdf);
  await choose(heic);
  await user.click(screen.getByRole("button", { name: "Enviar" }));
  expect(screen.getByText("O arquivo foi recusado.")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  await choose(heic);
  expect(screen.getByRole("alert")).toHaveTextContent(heicDocumentRefused);
});
