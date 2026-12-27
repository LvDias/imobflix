"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId } from "react";
import { FormProvider, useFieldArray, useForm } from "react-hook-form";
import type { z } from "zod";
import { ClosedGroup } from "@/components/shared/closed-group";
import { focusField } from "@/components/shared/focus-field";
import { FormField } from "@/components/shared/form-field";
import { formatInput } from "@/components/shared/format-input";
import { StateSelect } from "@/components/shared/option-select";
import { formatPhone, PhoneField } from "@/components/shared/phone-field";
import { nothingYet } from "@/components/shared/record-rows";
import { formatZipCode } from "@/components/shared/zip-code";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { contactSchema } from "../schemas/steps";
import { FieldsGroup } from "./fields-group";
import { purposes } from "./purposes";
import { StepForm, type StepProps } from "./step-form";

const maxPhones = 5;
const maxSocialLinks = 10;

type ContactValues = z.input<typeof contactSchema>;

function moreSummary({ phones, social_links, website }: ContactValues) {
  const numbers = phones.map(({ number }) => number.trim()).filter(Boolean);
  const networks = social_links.map(({ address, network }) => network.trim() || address.trim()).filter(Boolean);
  return [...numbers, website.trim(), ...networks].filter(Boolean).join(" · ") || nothingYet;
}

export function ContactStep(props: StepProps) {
  const own = props.profile.private;
  const form = useForm({
    resolver: zodResolver(contactSchema),
    defaultValues: {
      zip_code: formatZipCode(own.zip_code ?? ""),
      street: own.street ?? "",
      number: own.number ?? "",
      complement: own.complement ?? "",
      district: own.district ?? "",
      city: own.city ?? "",
      state: own.state ?? "",
      phones: own.phones.map((phone) => ({ number: formatPhone(phone) })),
      website: own.website ?? "",
      social_links: own.social_links.map(({ network = "", address = "" }) => ({ network, address })),
    },
  });
  const { control, formState, register } = form;
  const { errors } = formState;
  const phones = useFieldArray({ control, name: "phones" });
  const links = useFieldArray({ control, name: "social_links" });
  const zipCode = register("zip_code");
  const addressHelpId = useId();

  return (
    <FormProvider {...form}>
      <StepForm
        {...props}
        step="contact"
        form={form}
        change={({ phones, ...values }, version) => ({
          step: "contact",
          body: { version, ...values, phones: phones.map(({ number }) => number) },
        })}
      >
        <FieldsGroup title="Só para você" visibility="private">
          {/* Said once for all of them, that they are needed to publish. */}
          <FieldSet aria-describedby={addressHelpId}>
            <FieldLegend>Endereço</FieldLegend>
            <p id={addressHelpId} className="text-sm text-muted-foreground">{purposes.address}</p>
            <FormField label="CEP" error={errors.zip_code?.message}>
              {(field) => (
                <Input
                  {...field}
                  {...zipCode}
                  inputMode="numeric"
                  autoComplete="postal-code"
                  className="tabular-nums lg:max-w-48"
                  onChange={(event) => {
                    formatInput(event.currentTarget, formatZipCode);
                    void zipCode.onChange(event);
                  }}
                />
              )}
            </FormField>
            <FormField label="Rua" error={errors.street?.message}>
              {(field) => <Input {...field} {...register("street")} autoComplete="address-line1" />}
            </FormField>
            <div className="grid gap-6 lg:grid-cols-2">
              <FormField label="Número" error={errors.number?.message}>
                {(field) => <Input {...field} {...register("number")} autoComplete="off" />}
              </FormField>
              <FormField label="Complemento (opcional)" error={errors.complement?.message}>
                {(field) => <Input {...field} {...register("complement")} autoComplete="address-line2" />}
              </FormField>
            </div>
            <FormField label="Bairro" error={errors.district?.message}>
              {(field) => <Input {...field} {...register("district")} autoComplete="address-level3" />}
            </FormField>
            <div className="grid gap-6 lg:grid-cols-2">
              <FormField label="Cidade" error={errors.city?.message}>
                {(field) => <Input {...field} {...register("city")} autoComplete="address-level2" />}
              </FormField>
              <FormField label="Estado (UF)" error={errors.state?.message}>
                {(field) => <StateSelect {...field} {...register("state")} autoComplete="address-level1" />}
              </FormField>
            </div>
          </FieldSet>
          <ClosedGroup<ContactValues>
            title="Outros telefones, site e redes sociais"
            optional
            startsOpen={own.phones.length > 0 || Boolean(own.website) || own.social_links.length > 0}
            names={["phones", "website", "social_links"]}
            summary={moreSummary}
          >
            <FieldSet className="gap-4">
              <FieldLegend>Outros telefones</FieldLegend>
              <p className="text-sm text-muted-foreground">
                {purposes.phones} O celular do seu acesso é alterado em Segurança.
              </p>
              {phones.fields.map(({ id }, index) => (
                <div key={id} className="space-y-2">
                  <FormField label={`Telefone ${index + 1} com DDD`} error={errors.phones?.[index]?.number?.message}>
                    {(field) => <PhoneField {...field} {...register(`phones.${index}.number`)} />}
                  </FormField>
                  <RemoveButton
                    label={`o telefone ${index + 1}`}
                    onRemove={(formElement) => {
                      phones.remove(index);
                      focusField(formElement, "add_phone");
                    }}
                  />
                </div>
              ))}
              <AddButton
                name="add_phone"
                full={phones.fields.length >= maxPhones}
                max={maxPhones}
                onAdd={() => phones.append({ number: "" })}
              >
                Adicionar telefone
              </AddButton>
            </FieldSet>
            <FormField label="Site" error={errors.website?.message}>
              {(field) => (
                <Input
                  {...field}
                  {...register("website")}
                  type="url"
                  autoComplete="url"
                  autoCapitalize="none"
                  spellCheck={false}
                />
              )}
            </FormField>
            <FieldSet className="gap-4">
              <FieldLegend>Redes sociais</FieldLegend>
              {links.fields.map(({ id }, index) => (
                <FieldSet key={id} className="gap-2">
                  <FieldLegend variant="label">Rede social {index + 1}</FieldLegend>
                  <div className="grid gap-4 lg:grid-cols-2">
                    <FormField
                      label="Rede"
                      help="Exemplo: Instagram."
                      error={errors.social_links?.[index]?.network?.message}
                    >
                      {(field) => (
                        <Input {...field} {...register(`social_links.${index}.network`)} autoComplete="off" />
                      )}
                    </FormField>
                    <FormField
                      label="Endereço do perfil"
                      help="Link ou nome do perfil."
                      error={errors.social_links?.[index]?.address?.message}
                    >
                      {(field) => (
                        <Input
                          {...field}
                          {...register(`social_links.${index}.address`)}
                          autoComplete="off"
                          autoCapitalize="none"
                          spellCheck={false}
                        />
                      )}
                    </FormField>
                  </div>
                  <RemoveButton
                    label={`a rede social ${index + 1}`}
                    onRemove={(formElement) => {
                      links.remove(index);
                      focusField(formElement, "add_social_link");
                    }}
                  />
                </FieldSet>
              ))}
              <AddButton
                name="add_social_link"
                full={links.fields.length >= maxSocialLinks}
                max={maxSocialLinks}
                onAdd={() => links.append({ network: "", address: "" })}
              >
                Adicionar rede social
              </AddButton>
            </FieldSet>
          </ClosedGroup>
        </FieldsGroup>
      </StepForm>
    </FormProvider>
  );
}

function RemoveButton({
  label,
  onRemove,
}: {
  label: string;
  onRemove: (form: HTMLFormElement | null) => void;
}) {
  return (
    <Button
      variant="outline"
      type="button"
      className="h-11 w-fit md:h-9"
      onClick={(event) => onRemove(event.currentTarget.form)}
    >
      Remover{" "}<span className="sr-only">{label}</span>
    </Button>
  );
}

function AddButton({
  name,
  full,
  max,
  onAdd,
  children,
}: {
  name: string;
  full: boolean;
  max: number;
  onAdd: () => void;
  children: React.ReactNode;
}) {
  return (
    <div className="space-y-2">
      <Button
        variant="outline"
        type="button"
        name={name}
        aria-disabled={full}
        className="h-11 aria-disabled:opacity-50 md:h-9"
        onClick={full ? undefined : onAdd}
      >
        {children}
      </Button>
      {full && <p className="text-sm text-muted-foreground">Você pode ter no máximo {max}.</p>}
    </div>
  );
}
