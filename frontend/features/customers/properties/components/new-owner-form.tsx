"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import type { z } from "zod";
import { maybeDone } from "@/components/shared/failure-text";
import { FieldProblem } from "@/components/shared/field-problem";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { FormField } from "@/components/shared/form-field";
import { InternationalPhoneField } from "@/components/shared/international-phone-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { findMatches, searchContacts } from "@/features/customers/shared/api/contacts";
import { ContactSearch } from "@/features/customers/shared/components/contact-search";
import { sourceLabels } from "@/features/customers/shared/components/lead-sources";
import { PossibleMatches, usePossibleMatches } from "@/features/customers/shared/components/possible-matches";
import { toOwnership } from "@/features/customers/shared/schemas/ownership";
import { registerOwner, type Property } from "../api/use-property";
import { newOwnerSchema, type Customer } from "../schemas/property";
import { OriginField, useNewPersonOrigin } from "./new-person-origin";
import { PropertyForm, type PropertyFormProps } from "./property-form";

const sources = Object.entries(sourceLabels).filter(([source]) => source !== "site");

export function NewOwnerForm({
  property,
  ownerIds,
  registered,
  onRegistered,
  onAdd,
  landingOf,
  onSaved,
  ...props
}: Omit<PropertyFormProps<unknown>, "start"> & {
  property: Property;
  ownerIds: string[];
  // Kept outside: a reload after a conflict must not register the same person twice.
  registered: Customer | null;
  onRegistered: (customer: Customer) => void;
  onAdd: (contactId: string) => Promise<void>;
  landingOf: (contactId: string) => HTMLElement | null;
}) {
  const origin = useNewPersonOrigin(property);
  const formRef = useRef<HTMLFormElement>(null);
  const confirmedNew = useRef(false);
  const linking = useRef<Customer>(null);
  const afterRedraw = useAfterRedraw();
  const [start] = useState(registered);
  const { matches, clear, isNew } = usePossibleMatches(findMatches);
  const schema = newOwnerSchema(ownerIds);
  const form = useForm<z.input<typeof schema>, unknown, z.output<typeof schema>>({
    resolver: zodResolver(schema),
    defaultValues: { contact: start, registering: false, name: "", whatsapp: "", ownership: origin.start, source: "capture" },
  });
  const { control, formState, register, setFocus, setValue } = form;
  const { errors, isSubmitting } = formState;
  const [contact, registering] = useWatch({ control, name: ["contact", "registering"] });

  function personChanged() {
    confirmedNew.current = false;
    clear();
  }

  function choose(next: { contact: Customer | null; registering: boolean }) {
    personChanged();
    setValue("contact", next.contact, { shouldDirty: true });
    setValue("registering", next.registering, { shouldDirty: true });
    setValue("ownership", origin.start);
    form.clearErrors(["contact", "name", "whatsapp", "ownership"]);
  }

  const focusLater = (name: "contact" | "name" | "whatsapp") => afterRedraw(() => setFocus(name));

  return (
    <PropertyForm
      {...props}
      form={form}
      formRef={formRef}
      fieldNames={{ contact_ids: "contact" }}
      notice="Proprietário adicionado."
      onSaved={() => onSaved(() => (linking.current ? landingOf(linking.current.id) : null))}
      before={async ({ contact, name, whatsapp }) =>
        contact !== null || confirmedNew.current || (await isNew({ name, whatsapp }))
      }
      unconfirmed={(error) =>
        linking.current
          ? "Não deu para confirmar se o proprietário entrou neste imóvel. Confira em Proprietários."
          : maybeDone(error, "o cliente foi cadastrado", "em Clientes antes de repetir")
      }
      save={async ({ contact, name, whatsapp, ownership, source }, isLeaving) => {
        let customer = contact;
        linking.current = null;
        const isOpen = () => Boolean(formRef.current);
        const isNewHere = !contact || contact.id === registered?.id;
        const tellWhereItIs = (name: string) => toast.info(`O cadastro de ${name} ficou em Clientes, mas não entrou neste imóvel.`);
        if (!customer) {
          const person = { name, whatsapp, ownership: toOwnership(ownership), source: source || null };
          const { id } = await registerOwner(person).catch((error) => {
            // After a lost answer the person may already be there: the next try looks again.
            personChanged();
            throw error;
          });
          customer = { id, name };
          if (isOpen()) {
            choose({ contact: customer, registering: false });
            onRegistered(customer);
          }
          if (isLeaving()) {
            tellWhereItIs(name);
            return false;
          }
        }
        linking.current = customer;
        try {
          await onAdd(customer.id);
        } catch (error) {
          const isRefused = error instanceof Error && !isUnconfirmed(error);
          if (isNewHere && isRefused && !isOpen()) tellWhereItIs(customer.name);
          throw error;
        }
      }}
    >
      <p className="text-sm text-muted-foreground">O proprietário entra em Clientes. Isso não cria um negócio.</p>
      {contact && (
        <div className="space-y-2">
          <p className="text-sm">
            Cliente
            <span className="block text-base font-semibold wrap-anywhere">{contact.name}</span>
          </p>
          {contact.id === registered?.id && (
            <p className="text-sm text-muted-foreground">
              Este cadastro já está em Clientes. Falta salvar para entrar neste imóvel.
            </p>
          )}
          {errors.contact && <FieldProblem>{errors.contact.message}</FieldProblem>}
          <Button
            variant="outline"
            type="button"
            className="h-11 md:h-9"
            onClick={() => {
              choose({ contact: null, registering: false });
              focusLater("contact");
            }}
          >
            Trocar cliente
          </Button>
        </div>
      )}
      {!contact && !registering && (
        <Controller
          control={control}
          name="contact"
          render={({ field: { ref } }) => (
            <ContactSearch
              ref={ref}
              search={searchContacts}
              participantIds={ownerIds}
              participantText="Já é proprietário"
              error={errors.contact?.message}
              onPick={({ id, name }) => {
                choose({ contact: { id, name }, registering: false });
                afterRedraw(() => formRef.current?.querySelector<HTMLElement>("[type=submit]")?.focus());
              }}
              onCreate={
                origin.canRegister
                  ? (typed) => {
                      choose({ contact: null, registering: true });
                      if (typed.name) setValue("name", typed.name, { shouldDirty: true });
                      if (typed.whatsapp) setValue("whatsapp", typed.whatsapp, { shouldDirty: true });
                      focusLater(typed.name ? "whatsapp" : "name");
                    }
                  : undefined
              }
            />
          )}
        />
      )}
      {!contact && registering && (
        <>
          <FormField label="Nome" error={errors.name?.message}>
            {(field) => <Input {...field} {...register("name", { onChange: personChanged })} autoComplete="off" />}
          </FormField>
          <Controller
            control={control}
            name="whatsapp"
            render={({ field: { onChange, ...field } }) => (
              <InternationalPhoneField
                {...field}
                error={errors.whatsapp?.message}
                onChange={(phone) => {
                  personChanged();
                  onChange(phone);
                }}
              />
            )}
          />
          <OriginField control={control} origin={origin} />
          <FormField label="Origem (opcional)" error={errors.source?.message}>
            {(field) => (
              <NativeSelect {...field} {...register("source")}>
                <NativeSelectOption value="">Não informada</NativeSelectOption>
                {sources.map(([source, label]) => (
                  <NativeSelectOption key={source} value={source}>
                    {label}
                  </NativeSelectOption>
                ))}
              </NativeSelect>
            )}
          </FormField>
          <Button
            variant="outline"
            type="button"
            className="h-11 md:h-9"
            onClick={() => {
              choose({ contact: null, registering: false });
              focusLater("contact");
            }}
          >
            Buscar cliente cadastrado
          </Button>
        </>
      )}
      <PossibleMatches
        matches={matches}
        pending={isSubmitting}
        onUse={({ id, name }) => {
          choose({ contact: { id, name }, registering: false });
          formRef.current?.requestSubmit();
        }}
        onCreateAnyway={() => {
          confirmedNew.current = true;
          formRef.current?.requestSubmit();
        }}
      />
    </PropertyForm>
  );
}
