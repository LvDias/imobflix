"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { cn } from "cn";
import { Check } from "lucide-react";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useLateFailure, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { LabelBadge, labelColors } from "@/features/customers/shared/components/label-badge";
import { ApiError } from "@/lib/api/client";
import { useLabelWrites, type Label } from "../api/use-label-writes";
import { colorOptions, labelSchema } from "../schemas/label";

export function LabelForm({
  label,
  onReload,
  onClose,
}: {
  label: Label | undefined;
  onReload: () => Promise<unknown>;
  onClose: () => void;
}) {
  const [opened] = useState(label);
  const { create, update, refresh } = useLabelWrites();
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(undefined, { recordId: opened?.id });
  const rereadAfter = useRereadAfterDoubt(refresh);
  const form = useForm({
    resolver: zodResolver(labelSchema),
    defaultValues: { name: opened?.name ?? "", color: opened?.color ?? "gray" },
  });
  const { errors, isDirty, isSubmitting } = form.formState;
  const [name, color] = useWatch({ control: form.control, name: ["name", "color"] });

  const submit = form.handleSubmit(async (values) => {
    setFailure(undefined);
    try {
      if (opened) {
        await update(opened.id, {
          ...(values.name !== opened.name && { name: values.name }),
          ...(values.color !== opened.color && { color: values.color }),
        });
      } else await create(values);
    } catch (error) {
      rereadAfter(error);
      if (error instanceof ApiError && error.status === 404) {
        saidLate.answered();
        toast.error("Esta etiqueta já foi removida.");
        await refresh();
        onClose();
      } else if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success("Etiqueta salva.");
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
      {failure && <SaveFailure error={failure} onReload={onReload} />}
      <FormField label="Nome" error={errors.name?.message}>
        {(control) => <Input {...control} {...form.register("name")} autoComplete="off" />}
      </FormField>
      <FieldSet className="gap-2">
        <FieldLegend variant="label" className="mb-3">
          Cor
        </FieldLegend>
        <div className="grid grid-cols-4 gap-x-2 gap-y-4 large-text:grid-cols-2">
          {colorOptions.map((option) => (
            <label key={option} className="relative flex flex-col items-center gap-2 text-sm">
              <input type="radio" value={option} className="peer sr-only" {...form.register("color")} />
              <span
                className={cn(
                  "grid size-11 place-items-center rounded-md text-label-foreground outline-offset-2 peer-checked:outline-2 peer-checked:outline-foreground peer-focus-visible:outline-4 peer-focus-visible:outline-ring peer-checked:[&>svg]:block",
                  labelColors[option].className,
                )}
              >
                <Check className="hidden size-5" aria-hidden />
              </span>
              {labelColors[option].name}
            </label>
          ))}
        </div>
      </FieldSet>
      <div className="space-y-2 text-sm">
        <p className="font-semibold">Como vai aparecer</p>
        <LabelBadge label={{ name: name.trim() || "Nome da etiqueta", color }} />
      </div>
      <FormSheetFooter dirty={isDirty} pending={isSubmitting} />
    </form>
  );
}
