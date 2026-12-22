import { zodResolver } from "@hookform/resolvers/zod";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { FormProvider, useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { addressSchema, documentSchema, rgIssuerSchema, rgSchema } from "../schemas/identity";
import { AddressFields } from "./address-fields";
import { RgField, RgIssuerField, TaxDocumentField } from "./identity-fields";
import { refusal, renderSignedIn } from "./test-support";

const schema = addressSchema.extend({ document: documentSchema("cpf"), rg: rgSchema, rg_issuer: rgIssuerSchema });
const emptyAddress = { zip_code: "", street: "", number: "", complement: "", district: "", city: "", state: "" };

function Person({ saved, onSave = vi.fn(), reveal = vi.fn() }: {
  saved?: { type: string | null; ending: string };
  onSave?: (values: unknown) => void;
  reveal?: () => Promise<string>;
}) {
  const form = useForm({
    resolver: zodResolver(schema),
    defaultValues: { ...emptyAddress, document: saved ? null : "", rg: saved ? null : "", rg_issuer: "" },
  });
  return (
    <FormProvider {...form}>
      <form noValidate onSubmit={form.handleSubmit((values) => onSave(values))}>
        <TaxDocumentField documentType="cpf" recordId="bia" saved={saved} reveal={reveal} />
        <RgField recordId="bia" saved={saved && { ...saved, type: null }} reveal={reveal} />
        <RgIssuerField />
        <AddressFields />
        <button>Salvar</button>
      </form>
    </FormProvider>
  );
}

const save = () => userEvent.click(screen.getByRole("button", { name: "Salvar" }));

describe("identity and address fields", () => {
  it("explains what is wrong", async () => {
    const onSave = vi.fn();
    renderSignedIn(<Person onSave={onSave} />);
    await userEvent.type(screen.getByLabelText("CPF"), "52998224724");
    await userEvent.type(screen.getByLabelText("RG"), "SSP");
    await userEvent.type(screen.getByLabelText("CEP"), "7400");
    await save();
    expect(await screen.findByText("CPF inválido. Confira os números.")).toBeInTheDocument();
    expect(screen.getByText("RG inválido. Confira os caracteres.")).toBeInTheDocument();
    expect(screen.getByText("CEP inválido. Informe os 8 números.")).toBeInTheDocument();
    expect(onSave).not.toHaveBeenCalled();
  });

  it("formats and sends what was typed", async () => {
    const onSave = vi.fn();
    renderSignedIn(<Person onSave={onSave} />);
    await userEvent.type(screen.getByLabelText("CPF"), "52998224725");
    await userEvent.type(screen.getByLabelText("RG"), "12.345-x");
    await userEvent.type(screen.getByLabelText("CEP"), "74000000");
    await userEvent.selectOptions(screen.getByLabelText("Estado (UF)"), "GO");
    await save();
    await waitFor(() => expect(onSave).toHaveBeenCalledOnce());
    expect(onSave.mock.calls[0][0]).toMatchObject({
      document: "529.982.247-25",
      rg: "12.345-x",
      zip_code: "74000-000",
      state: "GO",
    });
  });

  it("keeps a saved document out of the form until it is changed", async () => {
    const onSave = vi.fn();
    renderSignedIn(<Person saved={{ type: "cpf", ending: "25" }} onSave={onSave} />);
    await save();
    await waitFor(() => expect(onSave).toHaveBeenCalledOnce());
    expect(onSave.mock.calls[0][0]).toMatchObject({ document: null, rg: null });
    await userEvent.click(screen.getByRole("button", { name: "Alterar CPF" }));
    expect(screen.getByLabelText("CPF")).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar a alteração de CPF" }));
    expect(screen.getByRole("button", { name: "Alterar CPF" })).toHaveFocus();
  });

  it("says how long to wait after too many reveals", async () => {
    const reveal = () => Promise.reject(refusal(429, null, "Muitas", 90));
    renderSignedIn(<Person saved={{ type: "cpf", ending: "25" }} reveal={reveal} />);
    await userEvent.click(screen.getByRole("button", { name: "Mostrar CPF" }));
    expect(
      await screen.findByText("Você consultou muitos documentos. Tente de novo em 2 minutos."),
    ).toBeInTheDocument();
  });

  it("shows only the masked value without access to documents", () => {
    renderSignedIn(<Person saved={{ type: "cpf", ending: "25" }} />, ["customer:read"]);
    expect(screen.getAllByText("terminado em 25")).toHaveLength(2);
    expect(screen.getAllByText("Você não tem acesso aos documentos.")).toHaveLength(2);
    expect(screen.queryByRole("button", { name: /Mostrar|Alterar/ })).not.toBeInTheDocument();
    expect(screen.queryByLabelText("CPF")).not.toBeInTheDocument();
  });
});
