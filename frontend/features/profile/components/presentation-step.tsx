"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm, useWatch } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { TagField } from "@/components/shared/tag-field";
import { allTags, toTags } from "@/components/shared/tags";
import { Textarea } from "@/components/ui/textarea";
import { presentationSchema } from "../schemas/steps";
import { FieldsGroup } from "./fields-group";
import { StepForm, type StepProps } from "./step-form";

const maxLength = 2000;
const nearLimit = 100;

export function PresentationStep({ improveText: ImproveText, ...props }: StepProps) {
  const { public: shown, private: own } = props.profile;
  const form = useForm({
    resolver: zodResolver(presentationSchema),
    defaultValues: {
      presentation: shown.presentation ?? "",
      languages: toTags(shown.languages),
      experience: own.experience ?? "",
    },
  });
  const { control, formState, register } = form;
  const { errors } = formState;
  const presentation = useWatch({ control, name: "presentation" });
  const experience = useWatch({ control, name: "experience" });

  const improved = (field: "presentation" | "experience") => (text: string) =>
    form.setValue(field, text, { shouldDirty: true, shouldValidate: true });

  return (
    <StepForm
      {...props}
      step="presentation"
      form={form}
      change={({ languages, ...values }, version) => ({
        step: "presentation",
        body: { version, ...values, languages: allTags(languages) },
      })}
    >
      <FieldsGroup title="Nos seus anúncios" visibility="public">
        <div className="space-y-1">
          <FormField label="Apresentação" error={errors.presentation?.message}>
            {(field) => <Textarea {...field} {...register("presentation")} className="min-h-32" />}
          </FormField>
          <CharacterCount text={presentation} />
          {ImproveText && <ImproveText field="presentation" text={presentation} onChange={improved("presentation")} />}
        </div>
        <Controller
          control={control}
          name="languages"
          render={({ field, fieldState }) => (
            <TagField {...field} label="Idiomas" error={fieldState.error?.message} />
          )}
        />
      </FieldsGroup>
      <FieldsGroup title="Só para você" visibility="private">
        <div className="space-y-1">
          <FormField label="Experiência" error={errors.experience?.message}>
            {(field) => <Textarea {...field} {...register("experience")} className="min-h-32" />}
          </FormField>
          <CharacterCount text={experience} />
          {ImproveText && <ImproveText field="experience" text={experience} onChange={improved("experience")} />}
        </div>
      </FieldsGroup>
    </StepForm>
  );
}

function CharacterCount({ text }: { text: string }) {
  const count = [...text.trim()].length;
  const left = maxLength - count;
  return (
    <>
      <p aria-hidden className="text-right text-xs text-muted-foreground tabular-nums">
        {count.toLocaleString("pt-BR")} de {maxLength.toLocaleString("pt-BR")}
      </p>
      <p role="status" className="sr-only">
        {left < 0
          ? `Passou do limite de ${maxLength.toLocaleString("pt-BR")} caracteres.`
          : left <= nearLimit && `Restam ${left} caracteres.`}
      </p>
    </>
  );
}
