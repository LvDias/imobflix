"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown } from "lucide-react";
import { useId, useState } from "react";
import { flushSync } from "react-dom";
import { Controller, FormProvider, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import type { z } from "zod";
import { maybeDone } from "@/components/shared/failure-text";
import { FormSheetFooter, isUnconfirmed, useAfterSuccess, useLateFailure } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { mayBeSaved } from "@/components/shared/text-loss";
import { Button } from "@/components/ui/button";
import { findMatches } from "@/features/customers/shared/api/contacts";
import { OwnershipField, useOwnershipStart } from "@/features/customers/shared/components/ownership-field";
import { PossibleMatches, usePossibleMatches } from "@/features/customers/shared/components/possible-matches";
import { toOwnership } from "@/features/customers/shared/schemas/ownership";
import { useContactWrites } from "../api/use-contacts";
import { newContactSchema } from "../schemas/contact";
import { EmailField, NameField, WhatsappField } from "./person-fields";
import { LabelsField, NotesField, ProfilesField, SourceField } from "./profile-fields";

const types = [
  { value: "person", label: "Pessoa física" },
  { value: "company", label: "Pessoa jurídica" },
];

export function NewContactForm({
  onCreated,
  onClose,
  onUse,
}: {
  onCreated: (id: string) => void;
  onClose: () => void;
  onUse: (id: string) => void;
}) {
  const id = useId();
  const [more, setMore] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(mayBeSaved("Novo cliente", "Confira em Clientes antes de repetir."));
  const afterSuccess = useAfterSuccess();
  const { create, changeLabels } = useContactWrites();
  const { matches, clear, isNew } = usePossibleMatches(findMatches);
  const form = useForm<z.input<typeof newContactSchema>>({
    resolver: zodResolver(newContactSchema),
    defaultValues: {
      contact_type: "person",
      name: "",
      whatsapp: "",
      email: "",
      ownership: useOwnershipStart(),
      profiles: [],
      labels: [],
      source: "",
      notes: "",
    },
  });
  const { control, formState, getValues } = form;
  const company = useWatch({ control, name: "contact_type" }) === "company";

  const save = (knownToBeNew: boolean) =>
    form.handleSubmit(async ({ email, source, notes, labels, ownership, ...values }) => {
      setFailure(undefined);
      try {
        if (!knownToBeNew && !(await isNew({ ...values, email }))) return;
        const contact = await create({
          ...values,
          email: email || null,
          ownership: toOwnership(ownership),
          source: source || null,
          notes: notes || null,
        });
        const labelsSaved =
          labels.length === 0 ||
          (await changeLabels(contact.id, { add: labels, remove: [] }).then(
            () => true,
            () => false,
          ));
        if (labelsSaved) toast.success("Cliente cadastrado.");
        else toast.warning("Cliente cadastrado, mas sem as etiquetas. Adicione em Perfil e origem.");
        afterSuccess(() => onCreated(contact.id), onClose);
      } catch (error) {
        // The next try looks again for the person, who may have been registered now.
        if (error instanceof Error && isUnconfirmed(error)) clear();
        if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      }
    });

  function showFilled() {
    if (getValues("email") || getValues("notes")) flushSync(() => setMore(true));
  }

  return (
    <FormProvider {...form}>
      <form
        noValidate
        className="space-y-6"
        onSubmit={(event) => {
          event.preventDefault();
          if (formState.isSubmitting) return;
          showFilled();
          void save(false)();
        }}
      >
        {failure && (
          <SaveFailure
            error={failure}
            unconfirmed={maybeDone(failure, "o cliente foi cadastrado", "em Clientes antes de repetir")}
          />
        )}
        <Controller
          control={control}
          name="contact_type"
          render={({ field: { onChange, ...field } }) => (
            <RadioField {...field} legend="Tipo" options={types} onValueChange={onChange} className="gap-0" />
          )}
        />
        <NameField company={company} onChanged={clear} />
        <WhatsappField onChanged={clear} />
        <OwnershipField control={control} />
        <div className="space-y-6">
          <Button
            variant="outline"
            type="button"
            className="h-11 md:h-9"
            aria-expanded={more}
            aria-controls={id}
            onClick={() => setMore(!more)}
          >
            Mais dados
            <ChevronDown className={more ? "rotate-180" : undefined} aria-hidden />
          </Button>
          <div id={id} hidden={!more} className="space-y-6">
            <EmailField onChanged={clear} />
            <ProfilesField />
            <LabelsField />
            <SourceField />
            <NotesField />
          </div>
        </div>
        <PossibleMatches
          matches={matches}
          pending={formState.isSubmitting}
          onUse={(match) => onUse(match.id)}
          onCreateAnyway={() => {
            showFilled();
            void save(true)();
          }}
        />
        <FormSheetFooter dirty={formState.isDirty} pending={formState.isSubmitting} />
      </form>
    </FormProvider>
  );
}
