"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { maybeDone, sendAgain } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useLateFailure, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { useActionId } from "@/components/shared/use-action-id";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { templateKindLabels, useHasExtraFields, type ContractTemplate } from "@/features/customers/shared/api/use-contract-templates";
import { fieldGroups, unknownFields } from "@/features/customers/shared/schemas/template-fields";
import { ApiError } from "@/lib/api/client";
import { useTemplateWrites } from "../api/use-template-writes";
import { copyName, templateSchema } from "../schemas/contract-template";

const kinds = (["contract", "authorization"] as const).map((value) => ({ value, label: templateKindLabels[value] }));
const staleText =
  "Outra pessoa mudou este modelo enquanto você editava. Copie o seu texto antes de recarregar: ele sai da tela.";

export function TemplateForm({
  template,
  isCopy = false,
  onReload,
  onClose,
}: {
  template?: ContractTemplate;
  isCopy?: boolean;
  onReload?: () => Promise<unknown>;
  onClose: () => void;
}) {
  // What was read when the form opened: its version is what the API compares.
  const [opened] = useState(template);
  const edited = isCopy ? undefined : opened;
  const { create, update, refresh } = useTemplateWrites();
  const [failure, setFailure] = useState<Error>();
  const actionId = useActionId();
  const saidLate = useLateFailure(undefined, { recordId: edited?.id });
  const rereadAfter = useRereadAfterDoubt(refresh);
  const textRef = useRef<HTMLTextAreaElement>(null);
  const form = useForm({
    resolver: zodResolver(templateSchema),
    defaultValues: {
      name: opened ? (isCopy ? copyName(opened.name) : opened.name) : "",
      kind: opened?.kind ?? ("contract" as const),
      text: opened?.text ?? "",
    },
  });
  const { errors, isDirty, isSubmitted, isSubmitting } = form.formState;
  const hasExtraFields = useHasExtraFields();
  const unknown = unknownFields(useWatch({ control: form.control, name: "text" }), hasExtraFields);
  const textField = form.register("text");

  function insert(name: string) {
    const area = textRef.current;
    if (!area) return;
    const { selectionStart, selectionEnd, value } = area;
    const field = `{${name}}`;
    form.setValue("text", value.slice(0, selectionStart) + field + value.slice(selectionEnd), {
      shouldDirty: true,
      shouldValidate: isSubmitted,
    });
    area.focus();
    area.setSelectionRange(selectionStart + field.length, selectionStart + field.length);
  }

  const submit = form.handleSubmit(async (values) => {
    setFailure(undefined);
    try {
      if (edited) await update(edited.id, { version: edited.version, ...values });
      else await create({ action_id: actionId(values), ...values });
    } catch (error) {
      rereadAfter(error);
      if (error instanceof ApiError && error.status === 404) void refresh();
      if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success("Modelo salvo.");
    onClose();
  });

  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (!isSubmitting) void submit();
      }}
    >
      {failure && (
        <SaveFailure
          error={failure}
          staleText={staleText}
          unconfirmed={maybeDone(failure, "o modelo foi salvo", sendAgain("Salvar", "ele não será salvo duas vezes"))}
          onReload={onReload}
        />
      )}
      <FormField label="Nome" error={errors.name?.message}>
        {(control) => <Input {...control} {...form.register("name")} autoComplete="off" />}
      </FormField>
      <Controller
        control={form.control}
        name="kind"
        render={({ field }) => (
          <RadioField legend="Tipo" options={kinds} name={field.name} value={field.value} onValueChange={field.onChange} />
        )}
      />
      <FormField
        label="Texto"
        help="Use os campos no lugar dos dados. Não cole aqui o contrato de um cliente."
        error={errors.text?.message}
      >
        {(control) => (
          <Textarea
            {...control}
            {...textField}
            ref={(area) => {
              textField.ref(area);
              textRef.current = area;
            }}
            className="max-h-[60dvh] min-h-60"
          />
        )}
      </FormField>
      <div role="status">
        {unknown.length > 0 && (
          <p className="flex items-start gap-2 text-sm">
            <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
            <span className="min-w-0 wrap-anywhere">
              {`${unknown.length === 1 ? "Este campo não existe e fica" : "Estes campos não existem e ficam"} no texto como você escreveu: ${unknown.join(", ")}`}
            </span>
          </p>
        )}
      </div>
      <section aria-labelledby="campos-do-modelo" className="space-y-4">
        <div className="space-y-1">
          <h3 id="campos-do-modelo" className="text-sm font-semibold">
            Campos
          </h3>
          <p className="text-sm text-muted-foreground">Toque em um para colocar no texto, onde está o cursor.</p>
        </div>
        {fieldGroups(hasExtraFields).map(({ title, fields }) => (
          <div key={title} role="group" aria-label={title} className="space-y-2">
            <p className="text-sm text-muted-foreground" aria-hidden>
              {title}
            </p>
            <div className="flex flex-wrap gap-2">
              {fields.map(({ name, field }) => (
                <Button
                  key={name}
                  type="button"
                  variant="outline"
                  className="h-11 md:h-9"
                  title={`{${name}}`}
                  onClick={() => insert(name)}
                >
                  {field.label}
                </Button>
              ))}
            </div>
          </div>
        ))}
      </section>
      <FormSheetFooter dirty={isDirty} pending={isSubmitting} />
    </form>
  );
}
