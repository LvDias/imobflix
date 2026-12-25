"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { FormProvider, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { AddressFields } from "@/components/shared/address-fields";
import { maybeDone, sendAgain } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useAfterSuccess, useLateFailure } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { mayBeSaved } from "@/components/shared/text-loss";
import { useActionId } from "@/components/shared/use-action-id";
import { Input } from "@/components/ui/input";
import { CategorySelect } from "../../shared/components/category-select";
import { usePlaceSuggestions } from "../../shared/components/place-suggestions";
import { sameNameOf, useDevelopmentPlaces, useDevelopmentWrites, type Development } from "../api/use-developments";
import { emptyDevelopment, newDevelopmentSchema, toNewDevelopment, type NewDevelopmentValues } from "../schemas/development";
import { DeveloperField } from "./developer-field";
import { useSameName } from "./use-same-name";

const checkFirst = "Confira em Empreendimentos antes de salvar de novo.";

export function NewDevelopmentForm({
  onCreated,
  onClose,
}: {
  onCreated: (development: Development) => void;
  onClose: () => void;
}) {
  const actionIdOf = useActionId();
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(mayBeSaved("Cadastrar empreendimento", checkFirst));
  const afterSuccess = useAfterSuccess();
  const sameName = useSameName();
  const { register: registerDevelopment } = useDevelopmentWrites();
  const form = useForm<NewDevelopmentValues>({
    resolver: zodResolver(newDevelopmentSchema),
    defaultValues: emptyDevelopment,
  });
  const { control, formState, register } = form;
  const { errors, isDirty, isSubmitting } = formState;
  const [name, state, city] = useWatch({ control, name: ["name", "state", "city"] });
  const { suggestions, lists } = usePlaceSuggestions(useDevelopmentPlaces().data, state, city);
  const { notice, saveLabel } = sameName.questionFor({ name, state, city });

  const submit = form.handleSubmit(async (values) => {
    setFailure(undefined);
    const body = toNewDevelopment(values, actionIdOf(values));
    if (!body) return;
    try {
      const development = await sameName.save(values, (accepts) => registerDevelopment({ ...body, ...accepts }));
      toast.success("Empreendimento cadastrado.");
      afterSuccess(() => onCreated(development), onClose);
    } catch (error) {
      if (saidLate(error) || sameNameOf(error) || showFieldFailure(form, error)) return;
      if (error instanceof Error) setFailure(error);
    }
  });

  return (
    <FormProvider {...form}>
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
            unconfirmed={maybeDone(
              failure,
              "o empreendimento foi cadastrado",
              sendAgain(saveLabel ?? "Salvar", "ele não será cadastrado duas vezes"),
            )}
          />
        )}
        <FormField label="Nome do empreendimento" error={errors.name?.message}>
          {(field) => <Input {...field} {...register("name")} autoComplete="off" />}
        </FormField>
        <DeveloperField {...register("developer_name")} error={errors.developer_name?.message} />
        <FormField label="Categoria principal" error={errors.category?.message}>
          {(field) => <CategorySelect {...field} {...register("category")} empty="Escolha" />}
        </FormField>
        <AddressFields fields={["state"]} />
        <AddressFields fields={["city"]} suggestions={suggestions} />
        <AddressFields fields={["district"]} suggestions={suggestions} />
        {lists}
        <p className="text-sm text-muted-foreground">O resto você completa depois.</p>
        {notice}
        <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
          {saveLabel}
        </FormSheetFooter>
      </form>
    </FormProvider>
  );
}
