"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { OptionSelect, StateSelect } from "@/components/shared/option-select";
import { Input } from "@/components/ui/input";
import { creciSchema } from "../schemas/steps";
import { FieldsGroup } from "./fields-group";
import { PhotoField, PrivatePhoto } from "./photo-field";
import { purposes } from "./purposes";
import { StepForm, type StepProps } from "./step-form";
import { inactiveNote, internNote, isInactive, neededToPublish } from "./steps";

const types = [
  { value: "individual", label: "Pessoa física" },
  { value: "company", label: "Pessoa jurídica" },
  { value: "secondary", label: "Secundária" },
  { value: "intern", label: "Estagiário" },
];
const situations = [
  { value: "active", label: "Ativo" },
  { value: "suspended", label: "Suspenso" },
  { value: "cancelled", label: "Cancelado" },
];

export function CreciStep(props: StepProps) {
  const { creci } = props.profile.public;
  const own = props.profile.private;
  const form = useForm({
    resolver: zodResolver(creciSchema),
    defaultValues: {
      number: creci.number ?? "",
      state: creci.state ?? "",
      type: creci.type ?? "",
      status: creci.status ?? "",
      agency: own.agency ?? "",
      position: own.position ?? "",
    },
  });
  const { control, formState, register } = form;
  const { errors } = formState;
  const type = useWatch({ control, name: "type" });
  const status = useWatch({ control, name: "status" });

  return (
    <StepForm
      {...props}
      step="creci"
      form={form}
      change={(values, version) => ({ step: "creci", body: { version, ...values } })}
    >
      <FieldsGroup title="Nos seus anúncios" visibility="public">
        <div className="grid gap-6 lg:grid-cols-2">
          <FormField label="Estado (UF)" help={neededToPublish} error={errors.state?.message}>
            {(field) => <StateSelect {...field} {...register("state")} />}
          </FormField>
          <FormField
            label="Número do CRECI"
            help={`Digite como está na sua carteira. ${neededToPublish}`}
            error={errors.number?.message}
          >
            {(field) => (
              <Input
                {...field}
                {...register("number")}
                autoComplete="off"
                autoCapitalize="characters"
                spellCheck={false}
              />
            )}
          </FormField>
        </div>
        <FormField
          label="Tipo"
          help={
            <>
              {neededToPublish}
              {type === "intern" && <span className="block text-foreground">{internNote}</span>}
            </>
          }
          error={errors.type?.message}
        >
          {(field) => <OptionSelect {...field} {...register("type")} options={types} />}
        </FormField>
        <FormField
          label="Situação"
          help={
            <>
              Informado por você. Ainda não conferimos com o CRECI. {neededToPublish}
              {isInactive(status) && <span className="block text-foreground">{inactiveNote}</span>}
            </>
          }
          error={errors.status?.message}
        >
          {(field) => <OptionSelect {...field} {...register("status")} options={situations} />}
        </FormField>
      </FieldsGroup>
      <FieldsGroup title="Só para você" visibility="private">
        <PhotoField
          kind="creci-card"
          name="creci_card"
          label="Foto da carteira"
          help={purposes.creciCard}
          saved={own.has_creci_card}
        >
          <PrivatePhoto />
        </PhotoField>
        <FormField label="Imobiliária" error={errors.agency?.message}>
          {(field) => <Input {...field} {...register("agency")} autoComplete="organization" />}
        </FormField>
        <FormField label="Cargo" error={errors.position?.message}>
          {(field) => <Input {...field} {...register("position")} autoComplete="organization-title" />}
        </FormField>
      </FieldsGroup>
    </StepForm>
  );
}
