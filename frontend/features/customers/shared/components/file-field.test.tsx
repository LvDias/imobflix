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
  return <FileField label="Pedido" help="PDF." file={file} onChange={setFile} disabled={false} ref={null} />;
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
