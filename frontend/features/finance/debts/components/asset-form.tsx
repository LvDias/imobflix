"use client";

import { useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm } from "react-hook-form";
import type { z } from "zod";
import { businessDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Textarea } from "@/components/ui/textarea";
import { ExternalReference } from "../../shared/components/external-reference";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { SelectField } from "../../shared/components/select-field";
import { TextField } from "../../shared/components/text-field";
import { useActionId } from "../../shared/components/use-action-id";
import { removeAsset, saveAsset, type Asset, type AssetFields } from "../api/net-worth";
import { assetSchema } from "../schemas/debts";
import { assetKinds } from "../texts";

export function AssetForm({
  bookId,
  asset,
  headingRef,
  onClose,
}: {
  bookId: string;
  asset?: Asset;
  headingRef: HeadingRef;
  onClose: () => void;
}) {
  const [opened] = useState(asset);
  const actionId = useActionId();
  const form = useForm<z.input<typeof assetSchema>, unknown, AssetFields>({
    resolver: zodResolver(assetSchema),
    defaultValues: {
      name: opened?.name ?? "",
      kind: opened?.kind ?? "",
      value: opened ? formatMoney(opened.value) : "",
      valued_on: opened?.valued_on ?? businessDate(),
      note: opened?.note ?? "",
    },
  });
  const { errors } = form.formState;
  return (
    <RecordForm
      form={form}
      recordId={opened?.id}
      onSave={(fields) => saveAsset(bookId, opened, fields, actionId(fields))}
      done="Bem salvo."
      removal={
        opened && {
          label: "Excluir bem",
          title: "Excluir o bem?",
          description: "Ele sai do patrimônio. Os lançamentos não mudam.",
          confirmLabel: "Excluir bem",
          done: "Bem excluído.",
          run: () => removeAsset(bookId, opened),
        }
      }
      headingRef={headingRef}
      onClose={onClose}
    >
      <TextField form={form} name="name" label="Nome do bem" />
      <SelectField
        form={form}
        name="kind"
        label="Tipo"
        options={Object.entries(assetKinds).map(([value, label]) => ({ value, label }))}
      />
      <FormField
        label="Valor estimado em reais"
        help="Quanto você acha que vale hoje. Tem financiamento? Cadastre-o em Dívidas. Aqui entra o valor cheio do bem."
        error={errors.value?.message}
      >
        {(control) => <MoneyField {...control} {...form.register("value")} />}
      </FormField>
      <Controller
        control={form.control}
        name="valued_on"
        render={({ field, fieldState }) => (
          <DateField {...field} label="Data da avaliação" error={fieldState.error?.message} />
        )}
      />
      <FormField label="Observação (opcional)" error={errors.note?.message}>
        {(control) => <Textarea {...control} {...form.register("note")} />}
      </FormField>
      <ExternalReference text={opened?.external_reference} />
    </RecordForm>
  );
}
