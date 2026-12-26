"use client";

import { ChevronDown } from "lucide-react";
import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import type { z } from "zod";
import { maybeDone } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useLateFailure, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { TagField } from "@/components/shared/tag-field";
import { toTags } from "@/components/shared/tags";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { useLeadFormWrites, type LeadForm } from "../api/use-lead-forms";
import { intentLabels, leadFormSchema, siteProblem, suggestedConsent, toSite } from "../schemas/lead-form";

// A new one has no code against repeating: a second one would have another key. An edition is held by its version.
const unsure = (error: unknown) => maybeDone(error, "o formulário foi salvo", "confira a lista antes de repetir");

const intentOptions = Object.entries(intentLabels).map(([value, label]) => ({ value, label }));

export function LeadFormEditor({
  leadForm,
  onSaved,
  onReload,
}: {
  leadForm: LeadForm | undefined;
  onSaved: (saved: LeadForm) => void;
  onReload: () => Promise<unknown>;
}) {
  const { create, update, reload } = useLeadFormWrites();
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(undefined, { recordId: leadForm?.id });
  const rereadAfter = useRereadAfterDoubt(async () => leadForm && reload(leadForm.id));
  const form = useForm<z.input<typeof leadFormSchema>, unknown, z.output<typeof leadFormSchema>>({
    resolver: zodResolver(leadFormSchema),
    defaultValues: {
      name: leadForm?.name ?? "",
      intent: leadForm?.intent ?? "buy",
      sites: toTags(leadForm?.sites ?? []),
      consent_text: leadForm?.consent_text ?? suggestedConsent,
      policy_url: leadForm?.policy_url ?? "",
    },
  });
  const { control, register } = form;
  const consent = useWatch({ control, name: "consent_text" });
  const { errors, isDirty, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async (values) => {
    setFailure(undefined);
    try {
      const saved = await (leadForm ? update(leadForm, values) : create(values));
      saidLate.answered();
      onSaved(saved);
    } catch (error) {
      rereadAfter(error);
      if (!saidLate(error, leadForm ? undefined : unsure(error)) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
    }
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
      {failure && <SaveFailure error={failure} unconfirmed={leadForm ? undefined : unsure(failure)} onReload={onReload} />}
      <FormField label="Nome" help="Quem visita o site não vê este nome." error={errors.name?.message}>
        {(field) => <Input {...field} {...register("name")} autoComplete="off" />}
      </FormField>
      <Controller
        control={control}
        name="intent"
        render={({ field: { onChange, ...field }, fieldState }) => (
          <RadioField
            {...field}
            legend="O que a pessoa quer?"
            options={intentOptions}
            error={fieldState.error?.message}
            onValueChange={onChange}
            className="gap-0"
          />
        )}
      />
      <Controller
        control={control}
        name="sites"
        render={({ field, fieldState }) => (
          <TagField
            {...field}
            label="Endereços do site"
            help="Exemplo: https://www.seusite.com.br. Inclua com e sem www, se os dois funcionarem."
            format={toSite}
            problemOf={siteProblem}
            error={fieldState.error?.message}
          />
        )}
      />
      <FormField
        label="Texto de autorização"
        help="Diga quem vai usar os dados e para quê. Confira o texto com quem cuida da parte jurídica."
        error={errors.consent_text?.message}
      >
        {(field) => <Textarea {...field} {...register("consent_text")} />}
      </FormField>
      {leadForm && consent !== suggestedConsent && (
        <SuggestedConsent
          onUse={() => {
            form.setValue("consent_text", suggestedConsent, { shouldDirty: true });
            form.setFocus("consent_text");
          }}
        />
      )}
      <FormField
        label="Link da sua política de privacidade (opcional)"
        help="Aparece no formulário, para quem for preencher."
        error={errors.policy_url?.message}
      >
        {(field) => (
          <Input {...field} {...register("policy_url")} type="url" autoComplete="off" autoCapitalize="none" spellCheck={false} />
        )}
      </FormField>
      <FormSheetFooter dirty={isDirty} pending={isSubmitting} />
    </form>
  );
}

function SuggestedConsent({ onUse }: { onUse: () => void }) {
  const id = useId();
  const [open, setOpen] = useState(false);
  return (
    <div className="space-y-2">
      <Button
        type="button"
        variant="outline"
        className="h-11 md:h-9"
        aria-expanded={open}
        aria-controls={id}
        onClick={() => setOpen(!open)}
      >
        Texto sugerido
        <ChevronDown className={open ? "rotate-180" : undefined} aria-hidden />
      </Button>
      <div id={id} hidden={!open} className="space-y-2 rounded-md border p-3 text-sm">
        <p>{suggestedConsent}</p>
        <Button type="button" variant="outline" className="h-11 md:h-9" onClick={onUse}>
          Usar este texto
        </Button>
      </div>
    </div>
  );
}
