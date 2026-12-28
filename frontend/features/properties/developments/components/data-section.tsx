"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { readSoon } from "@/components/shared/as-asked";
import { ClosedGroup } from "@/components/shared/closed-group";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { isUnconfirmed, useLateFailure } from "@/components/shared/form-sheet";
import { changeNotSaved } from "@/components/shared/messages";
import { RadioField } from "@/components/shared/radio-field";
import { nothingYet } from "@/components/shared/record-rows";
import { Value, Values } from "@/components/shared/values";
import { Button } from "@/components/ui/button";
import { FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { RecordForm } from "../../record/components/record-form";
import { CategorySelect } from "../../shared/components/category-select";
import { categoryLabels, keysOf } from "../../shared/options";
import { sameNameOf, useDevelopmentWrites } from "../api/use-developments";
import { formatMonth, worksLabels } from "../format";
import { dataSchema, differentialFields, toData, toDataChange, type DataValues } from "../schemas/development";
import { DeveloperField } from "./developer-field";
import { EditableSection, type DevelopmentFormProps, type SectionProps } from "./editable-section";
import { useSameName } from "./use-same-name";

const works = [
  ...keysOf(worksLabels).map((value) => ({ value, label: worksLabels[value] })),
  { value: "unknown", label: "Não informada" },
];

export function DataSection(props: SectionProps) {
  const { category, delivery_month, developer, differentials, name, registration_number, works } = props.development;
  return (
    <EditableSection {...props} Form={DataForm} summary={categoryLabels[category]}>
      <Values>
        <Value label="Nome">{name}</Value>
        <Value label="Construtora">{developer.name}</Value>
        <Value label="Categoria principal">{categoryLabels[category]}</Value>
        <Value label="Obra">{works && worksLabels[works]}</Value>
        <Value label="Entrega prevista">{delivery_month && formatMonth(delivery_month)}</Value>
        <Value label="Registro de incorporação ou do loteamento">{registration_number}</Value>
        <Value label="Diferenciais" wide>
          {differentials.length > 0 && (
            <ul>
              {differentials.map((differential, index) => (
                <li key={index}>{differential}</li>
              ))}
            </ul>
          )}
        </Value>
      </Values>
    </EditableSection>
  );
}

function DataForm({ record, ...props }: DevelopmentFormProps) {
  const { reload, update } = useDevelopmentWrites();
  const sameName = useSameName();
  const form = useForm<DataValues>({ resolver: zodResolver(dataSchema), defaultValues: toData(record) });
  const { control, formState, register } = form;
  const { dirtyFields, errors } = formState;
  const { state, city } = record;
  const name = useWatch({ control, name: "name" });

  return (
    <RecordForm
      {...props}
      {...sameName.questionFor({ name, state, city })}
      form={form}
      fieldNames={{ delivery_month: "delivery", differentials: differentialFields[0] }}
      isHandled={(error) => Boolean(sameNameOf(error))}
      onGone={() => void reload(record.id).catch(() => {})}
      save={(values) =>
        sameName.save({ name: values.name, state, city }, (accepts) =>
          update(record, {
            ...toDataChange(values),
            // Sent as it was read, it would bring back a name that somebody corrected meanwhile, as another developer.
            ...(dirtyFields.developer_name && { developer_name: values.developer_name.trim() }),
            ...accepts,
          }),
        )
      }
    >
      <FormField label="Nome do empreendimento" error={errors.name?.message}>
        {(field) => <Input {...field} {...register("name")} autoComplete="off" />}
      </FormField>
      <div className="space-y-2">
        <DeveloperField {...register("developer_name")} error={errors.developer_name?.message} />
        <RenameDeveloper form={form} record={record} />
      </div>
      <FormField label="Categoria principal" error={errors.category?.message}>
        {(field) => <CategorySelect {...field} {...register("category")} />}
      </FormField>
      <Controller
        control={control}
        name="works"
        render={({ field: { onChange, ...field } }) => (
          <RadioField
            {...field}
            legend="Obra"
            options={works}
            error={errors.works?.message}
            onValueChange={onChange}
            className="gap-0"
          />
        )}
      />
      <FormField
        label="Entrega prevista"
        help="Informe o mês e o ano, como 12/2028."
        error={errors.delivery?.message}
      >
        {(field) => (
          <Input {...field} {...register("delivery")} autoComplete="off" placeholder="MM/AAAA" className="tabular-nums" />
        )}
      </FormField>
      <FormField
        label="Registro de incorporação ou do loteamento"
        help="É o número no Registro de Imóveis. A construtora informa."
        error={errors.registration_number?.message}
      >
        {(field) => <Input {...field} {...register("registration_number")} autoComplete="off" />}
      </FormField>
      <ClosedGroup<DataValues>
        title="Diferenciais"
        optional
        startsOpen={record.differentials.length > 0}
        names={differentialFields}
        summary={(values) => differentialFields.map((field) => values[field].trim()).filter(Boolean).join(" · ") || nothingYet}
      >
        <FieldSet aria-label="Diferenciais" className="gap-4">
          {differentialFields.map((field, index) => (
            <FormField
              key={field}
              label={`Diferencial ${index + 1}`}
              help={index === 0 ? "Exemplo: piscina aquecida" : undefined}
              error={errors[field]?.message}
            >
              {(aria) => <Input {...aria} {...register(field)} autoComplete="off" />}
            </FormField>
          ))}
        </FieldSet>
      </ClosedGroup>
    </RecordForm>
  );
}

// The field alone chooses another developer for this development. This corrects the name in all of the same one.
function RenameDeveloper({
  form,
  record: { id, developer },
}: {
  form: ReturnType<typeof useForm<DataValues>>;
  record: DevelopmentFormProps["record"];
}) {
  const { reload, renameDeveloper } = useDevelopmentWrites();
  const saidLate = useLateFailure(undefined, { recordId: developer.id });
  const [saved, setSaved] = useState(developer);
  const [renaming, setRenaming] = useState(false);
  const headingRef = useRef<HTMLElement>(null);
  const typed = useWatch({ control: form.control, name: "developer_name" }).trim();
  if (!typed || typed === saved.name || [...typed].length > 120) return null;

  async function rename() {
    setRenaming(true);
    form.clearErrors("developer_name");
    const done = (renamed: typeof saved) => {
      setSaved(renamed);
      form.resetField("developer_name", { defaultValue: renamed.name });
      form.setFocus("developer_name");
      saidLate.answered();
      toast.success("Nome da construtora alterado.");
    };
    try {
      done(await renameDeveloper(saved, typed));
    } catch (error) {
      if (saidLate(error) || !(error instanceof Error)) return;
      const isStale = error instanceof ApiError && error.detail?.code === "conflict";
      const isLost = isUnconfirmed(error);
      if (isStale || isLost) {
        // The question of the next try shows the name of now, and goes with its version.
        const current = await readSoon(() => reload(id)).catch(() => undefined);
        // As asked: the conflict may come from the try whose answer was lost.
        if (current?.developer.name === typed) return done(current.developer);
        if (current) setSaved(current.developer);
      }
      const doubt = isLost && maybeDone(error, "o nome da construtora mudou", "confira o nome antes de repetir");
      form.setError("developer_name", { message: doubt || (isStale ? changeNotSaved : failureText(error)) }, { shouldFocus: true });
    } finally {
      setRenaming(false);
    }
  }

  return (
    <ConfirmDialog
      trigger={
        <Button
          type="button"
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={renaming}
          onClick={(event) => {
            if (renaming) event.preventDefault();
          }}
        >
          {renaming ? "Mudando…" : "Mudar o nome em todos"}
        </Button>
      }
      title={`Mudar “${saved.name}” para “${typed}”?`}
      description={`Muda em todos os empreendimentos dela (${saved.developments_count}). Os negócios continuam com o texto que já têm.`}
      confirmLabel="Mudar"
      destructive={false}
      onConfirm={() => void rename()}
      headingRef={headingRef}
    />
  );
}
