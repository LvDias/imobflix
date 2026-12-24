"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";
import { FormField } from "@/components/shared/form-field";
import { Textarea } from "@/components/ui/textarea";
import { usePropertyWrites } from "../../shared/api/use-properties";
import { tooLong } from "../../shared/text";
import { EditableSection, type SectionProps } from "./editable-section";
import { PropertyForm, type PropertyFormProps } from "./property-form";

const textSchema = (max: number) =>
  z.object({
    text: z.string().superRefine((text, context) => {
      const message = tooLong(text, max);
      if (message) context.addIssue({ code: "custom", message });
    }),
  });
const descriptionSchema = textSchema(5_000);
const notesSchema = textSchema(2_000);

function LongText({ children }: { children: string | null | undefined }) {
  if (!children) return <p className="text-sm text-muted-foreground">Não informado</p>;
  return <p className="text-sm whitespace-pre-wrap wrap-anywhere">{children}</p>;
}

export function DescriptionSection(props: SectionProps) {
  return (
    <EditableSection {...props} Form={DescriptionForm}>
      <LongText>{props.property.description}</LongText>
    </EditableSection>
  );
}

function DescriptionForm(props: PropertyFormProps) {
  const { property } = props;
  const { update } = usePropertyWrites();
  const form = useForm({ resolver: zodResolver(descriptionSchema), defaultValues: { text: property.description ?? "" } });
  const text = useWatch({ control: form.control, name: "text" });
  return (
    <PropertyForm
      {...props}
      field={props.field && "text"}
      form={form}
      fieldNames={{ description: "text" }}
      save={({ text }) => update(property, { description: text.trim() || null })}
    >
      <FormField
        label="Descrição"
        help="Não escreva nome, telefone nem o número do imóvel."
        error={form.formState.errors.text?.message}
      >
        {(aria) => <Textarea {...aria} {...form.register("text")} className="min-h-40" />}
      </FormField>
      <p role="status" className="flex items-start gap-1.5 text-sm empty:sr-only">
        {/R\$\s*\d/i.test(text) && (
          <>
            <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden />
            A descrição cita um preço. Se o preço mudar, ela fica desatualizada.
          </>
        )}
      </p>
    </PropertyForm>
  );
}

export function NotesSection(props: SectionProps) {
  return (
    <EditableSection {...props} Form={NotesForm}>
      <p className="text-sm text-muted-foreground">Só quem pode editar os imóveis desta conta lê.</p>
      <LongText>{props.property.private_notes}</LongText>
    </EditableSection>
  );
}

function NotesForm(props: PropertyFormProps) {
  const { property } = props;
  const { update } = usePropertyWrites();
  const form = useForm({ resolver: zodResolver(notesSchema), defaultValues: { text: property.private_notes ?? "" } });
  return (
    <PropertyForm
      {...props}
      form={form}
      fieldNames={{ private_notes: "text" }}
      save={({ text }) => update(property, { private_notes: text.trim() || null })}
    >
      <FormField
        label="Anotações internas"
        help="Não escreva senhas nem códigos de alarme aqui. Só quem pode editar os imóveis desta conta lê."
        error={form.formState.errors.text?.message}
      >
        {(aria) => <Textarea {...aria} {...form.register("text")} className="min-h-32" />}
      </FormField>
    </PropertyForm>
  );
}
