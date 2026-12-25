"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { FormField } from "@/components/shared/form-field";
import { Textarea } from "@/components/ui/textarea";
import { tooLong } from "../../shared/text";
import { RecordForm, type RecordFormProps } from "./record-form";

const textSchema = (max: number) =>
  z.object({
    text: z.string().superRefine((text, context) => {
      const message = tooLong(text, max);
      if (message) context.addIssue({ code: "custom", message });
    }),
  });

export function LongText({ children }: { children: string | null | undefined }) {
  if (!children) return <p className="text-sm text-muted-foreground">Não informado</p>;
  return <p className="text-sm whitespace-pre-wrap wrap-anywhere">{children}</p>;
}

export function LongTextForm({
  name,
  label,
  help,
  max,
  saved,
  warnsOfPrice = false,
  save,
  ...props
}: Omit<RecordFormProps<unknown>, "record"> & {
  // The field of the API, for its refusals.
  name: string;
  label: string;
  help: string;
  max: number;
  saved: string | null | undefined;
  warnsOfPrice?: boolean;
  save: (text: string | null) => Promise<unknown>;
  onGone: () => void;
}) {
  const [schema] = useState(() => textSchema(max));
  const form = useForm({ resolver: zodResolver(schema), defaultValues: { text: saved ?? "" } });
  const text = useWatch({ control: form.control, name: "text" });
  return (
    <RecordForm
      {...props}
      field={props.field && "text"}
      form={form}
      fieldNames={{ [name]: "text" }}
      save={({ text }) => save(text.trim() || null)}
    >
      <FormField label={label} help={help} error={form.formState.errors.text?.message}>
        {(aria) => <Textarea {...aria} {...form.register("text")} className={warnsOfPrice ? "min-h-40" : "min-h-32"} />}
      </FormField>
      {warnsOfPrice && (
        <p role="status" className="flex items-start gap-1.5 text-sm empty:sr-only">
          {/R\$\s*\d/i.test(text) && (
            <>
              <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden />
              A descrição cita um preço. Se o preço mudar, ela fica desatualizada.
            </>
          )}
        </p>
      )}
    </RecordForm>
  );
}
