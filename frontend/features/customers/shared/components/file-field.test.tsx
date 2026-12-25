import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { heicDocumentRefused } from "@/components/shared/heic";
import { FileField } from "./file-field";

it("announces the refusal of a file, and does not take it", async () => {
  const onChange = vi.fn();
  render(<FileField label="Arquivo assinado" help="PDF." file={null} onChange={onChange} disabled={false} ref={null} />);
  const heic = new File(["HEIC"], "IMG_1.HEIC");
  await userEvent.setup({ applyAccept: false }).upload(screen.getByLabelText("Arquivo"), heic);
  expect(screen.getByRole("alert")).toHaveTextContent(heicDocumentRefused);
  expect(onChange).not.toHaveBeenCalled();
});
