"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm, useWatch } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { OptionSelect, StateSelect } from "@/components/shared/option-select";
import { Input } from "@/components/ui/input";
import { creciSchema } from "../schemas/steps";
import { lossOf } from "./creci-check";
import { CreciCheckCard } from "./creci-check-card";
import { FieldsGroup } from "./fields-group";
import { PhotoField, PrivatePhoto } from "./photo-field";
import { purposes } from "./purposes";
import { StepForm, type StepProps } from "./step-form";
import { inactiveNote, internNote, isInactive, neededToPublish, situations } from "./steps";

const types = [
  { value: "individual", label: "Pessoa física" },
  { value: "company", label: "Pessoa jurídica" },
  { value: "secondary", label: "Secundária" },
  { value: "intern", label: "Estagiário" },
];

export function CreciStep(props: StepProps) {
  const { creci } = props.profile.public;
  const { private: own, creci_check: check } = props.profile;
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
  const whatToSend =
    type === "company"
      ? "Envie o certificado de inscrição da empresa."
      : "Só a frente. O verso pode ter CPF, RG e o nome dos seus pais.";

  return (
    <>
      {check && (
        <CreciCheckCard
          profile={props.profile}
          check={check}
          dirty={formState.isDirty}
          onReload={props.onReload}
          onOpen={props.onOpen}
        />
      )}
      <StepForm
        {...props}
        step="creci"
        form={form}
        compared={["number", "state", "type"]}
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
                Informado por você. {!check && "Ainda não conferimos com o CRECI. "}
                {neededToPublish}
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
            help={check ? `${purposes.creciCardChecked} ${whatToSend}` : purposes.creciCard}
            saved={own.has_creci_card}
            loss={check?.state === "waiting" ? lossOf(check) : undefined}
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
    </>
  );
}
