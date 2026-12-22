"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";
import type { z } from "zod";
import { DocumentField } from "@/components/shared/document-field";
import { FormField } from "@/components/shared/form-field";
import { OptionSelect } from "@/components/shared/option-select";
import { PhoneField } from "@/components/shared/phone-field";
import { SensitiveField } from "@/components/shared/sensitive-field";
import { Input } from "@/components/ui/input";
import { reveal } from "../api/use-profile";
import { bankDetailsSchema, pixTypes, type PixType } from "../schemas/steps";
import { FieldsGroup } from "./fields-group";
import { purposes } from "./purposes";
import { StepForm, type StepProps } from "./step-form";

const accountTypes = [
  { value: "checking", label: "Conta corrente" },
  { value: "savings", label: "Conta poupança" },
];
const pixLabels: Record<PixType, string> = {
  cpf: "CPF",
  cnpj: "CNPJ",
  email: "E-mail",
  phone: "Celular",
  random: "Chave aleatória",
};
const pixOptions = pixTypes.map((value) => ({ value, label: pixLabels[value] }));

async function revealAccountType() {
  const type = await reveal("bank_account_type");
  return accountTypes.find(({ value }) => value === type)?.label ?? type;
}

const toPixType = (type: string | null | undefined) => pixTypes.find((known) => known === type) ?? "";

export function BankDetailsStep(props: StepProps) {
  const own = props.profile.private;
  const savedPixType = toPixType(own.pix_key?.type);
  const form = useForm<z.infer<typeof bankDetailsSchema>>({
    resolver: zodResolver(bankDetailsSchema),
    defaultValues: {
      bank_name: own.bank_name ? null : "",
      bank_branch: own.bank_branch ? null : "",
      bank_account: own.bank_account ? null : "",
      bank_account_type: own.bank_account_type ? null : "",
      pix_type: savedPixType,
      pix_key: own.pix_key ? null : "",
    },
  });
  const { clearErrors, control, formState, register, setValue } = form;
  const { errors } = formState;
  const values = useWatch({ control });

  type BankField = "bank_name" | "bank_branch" | "bank_account" | "bank_account_type";
  const sensitive = (field: BankField, label: string) => ({
    recordId: "profile",
    label,
    name: field,
    reveal: () => reveal(field),
    saved: own[field],
    editing: values[field] !== null,
    onEdit: () => setValue(field, "", { shouldDirty: true }),
    onCancel: () => {
      setValue(field, null, { shouldDirty: true });
      clearErrors(field);
    },
  });
  const changePix = (type: PixType | "", key: string | null) => {
    setValue("pix_type", type, { shouldDirty: true });
    setValue("pix_key", key, { shouldDirty: true });
    clearErrors("pix_key");
  };

  return (
    <StepForm
      {...props}
      step="bank_details"
      form={form}
      change={({ pix_type, pix_key, ...bank }, version) => ({
        step: "bank_details",
        body: {
          version,
          bank_name: bank.bank_name ?? undefined,
          bank_branch: bank.bank_branch ?? undefined,
          bank_account: bank.bank_account ?? undefined,
          bank_account_type: bank.bank_account_type ?? undefined,
          pix_key: pix_key === null ? undefined : pix_key ? { type: pix_type, value: pix_key } : null,
        },
      })}
    >
      <FieldsGroup title="Só para você" visibility="private" purpose={purposes.bankDetails}>
        <SensitiveField {...sensitive("bank_name", "Banco")}>
          {(autoFocus) => (
            <FormField label="Banco" error={errors.bank_name?.message}>
              {(field) => (
                <Input {...field} {...register("bank_name")} autoComplete="off" autoFocus={autoFocus} />
              )}
            </FormField>
          )}
        </SensitiveField>
        <div className="grid gap-6 lg:grid-cols-2">
          <SensitiveField {...sensitive("bank_branch", "Agência")}>
            {(autoFocus) => (
              <FormField label="Agência" error={errors.bank_branch?.message}>
                {(field) => (
                  <Input {...field} {...register("bank_branch")} autoComplete="off" autoFocus={autoFocus} />
                )}
              </FormField>
            )}
          </SensitiveField>
          <SensitiveField {...sensitive("bank_account", "Conta com dígito")}>
            {(autoFocus) => (
              <FormField label="Conta com dígito" error={errors.bank_account?.message}>
                {(field) => (
                  <Input {...field} {...register("bank_account")} autoComplete="off" autoFocus={autoFocus} />
                )}
              </FormField>
            )}
          </SensitiveField>
        </div>
        <SensitiveField {...sensitive("bank_account_type", "Tipo de conta")} reveal={revealAccountType}>
          {(autoFocus) => (
            <FormField label="Tipo de conta" error={errors.bank_account_type?.message}>
              {(field) => (
                <OptionSelect
                  {...field}
                  {...register("bank_account_type")}
                  options={accountTypes}
                  autoFocus={autoFocus}
                />
              )}
            </FormField>
          )}
        </SensitiveField>
        <SensitiveField
          label={savedPixType ? `Chave Pix (${pixLabels[savedPixType]})` : "Chave Pix"}
          recordId="profile"
          name="pix_key"
          reveal={() => reveal("pix_key")}
          saved={own.pix_key}
          editing={values.pix_key !== null}
          onEdit={() => changePix(savedPixType, "")}
          onCancel={() => changePix(savedPixType, null)}
        >
          {(autoFocus) => (
            <div className="space-y-6">
              <FormField label="Tipo de chave Pix" error={errors.pix_type?.message}>
                {(field) => (
                  <OptionSelect
                    {...field}
                    name="pix_type"
                    options={pixOptions}
                    value={values.pix_type}
                    onChange={(event) => changePix(toPixType(event.target.value), "")}
                    autoFocus={autoFocus}
                  />
                )}
              </FormField>
              {values.pix_type && (
                <FormField label="Chave Pix" error={errors.pix_key?.message}>
                  {(field) => (
                    <PixKeyInput key={values.pix_type} type={values.pix_type} {...field} {...register("pix_key")} />
                  )}
                </FormField>
              )}
            </div>
          )}
        </SensitiveField>
      </FieldsGroup>
    </StepForm>
  );
}

function PixKeyInput({
  type,
  ...props
}: Omit<React.ComponentProps<"input">, "type"> & { type: PixType | "" | undefined }) {
  if (type === "cpf" || type === "cnpj") return <DocumentField {...props} documentType={type} />;
  if (type === "phone") return <PhoneField {...props} autoComplete="off" />;
  return (
    <Input
      {...props}
      type={type === "email" ? "email" : "text"}
      autoComplete="off"
      autoCapitalize="none"
      spellCheck={false}
    />
  );
}
