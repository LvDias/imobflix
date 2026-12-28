"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import type { z } from "zod";
import { FieldProblem } from "@/components/shared/field-problem";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { InternationalPhoneField } from "@/components/shared/international-phone-field";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { findMatches, searchContacts } from "@/features/customers/shared/api/contacts";
import { ContactSearch } from "@/features/customers/shared/components/contact-search";
import { roleLabelsOf } from "@/features/customers/shared/components/history-text";
import { OwnershipField, useOwnershipStart } from "@/features/customers/shared/components/ownership-field";
import { maybeCustomer, maybeCustomerLate, PossibleMatches, usePossibleMatches } from "@/features/customers/shared/components/possible-matches";
import { toOwnership } from "@/features/customers/shared/schemas/ownership";
import { registerCustomer, useDealWrites, type DealParty } from "../api/use-deal";
import { newPartySchema, partyRoleSchema } from "../schemas/deal";
import { DealForm, type DealFormProps } from "./deal-sheet";

export type Customer = { id: string; name: string };

const roleOptionsOf = (deal: DealFormProps["deal"]) =>
  Object.entries(roleLabelsOf(deal)).map(([value, label]) => ({ value, label }));

export const toPartyBody = (parties: DealParty[]) => parties.map(({ contact_id, role }) => ({ contact_id, role }));

export function PartyRoleForm({ contactId, ...props }: DealFormProps & { contactId: string }) {
  const { deal } = props;
  const { update } = useDealWrites(deal.id);
  const form = useForm({
    resolver: zodResolver(partyRoleSchema(deal.parties, contactId)),
    defaultValues: { role: deal.parties.find(({ contact_id }) => contact_id === contactId)?.role ?? "buyer" },
  });
  return (
    <DealForm
      {...props}
      form={form}
      recordId={`${deal.id}-${contactId}`}
      fieldNames={() => ({ parties: "role" })}
      save={({ role }) =>
        update(deal.version, {
          parties: toPartyBody(deal.parties).map((party) =>
            party.contact_id === contactId ? { ...party, role } : party,
          ),
        })
      }
    >
      <Controller
        control={form.control}
        name="role"
        render={({ field: { onChange, ...field }, fieldState }) => (
          <RadioField
            {...field}
            legend="Papel no negócio"
            options={roleOptionsOf(deal)}
            onValueChange={onChange}
            error={fieldState.error?.message}
            className="gap-0"
          />
        )}
      />
    </DealForm>
  );
}

export function NewPartyForm({
  registered,
  onRegistered,
  onAdded,
  ...props
}: DealFormProps & {
  registered: Customer | null;
  onRegistered: (customer: Customer) => void;
  onAdded: (contactId: string) => void;
}) {
  const { deal } = props;
  const formRef = useRef<HTMLFormElement>(null);
  const confirmedNew = useRef(false);
  const isRegistering = useRef(false);
  const afterRedraw = useAfterRedraw();
  const [start] = useState(registered);
  const { update } = useDealWrites(deal.id);
  const { matches, clear, isNew } = usePossibleMatches(findMatches);
  const noOwnership = useOwnershipStart();
  const schema = newPartySchema(deal.parties);
  const form = useForm<z.input<typeof schema>, unknown, z.output<typeof schema>>({
    resolver: zodResolver(schema),
    defaultValues: { contact: start, registering: false, name: "", whatsapp: "", ownership: noOwnership, role: "buyer" },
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
    setValue("ownership", noOwnership);
    form.clearErrors(["contact", "name", "whatsapp", "ownership"]);
  }

  const focusLater = (name: "contact" | "name" | "whatsapp" | "role") => afterRedraw(() => setFocus(name));

  return (
    <DealForm
      {...props}
      form={form}
      formRef={formRef}
      fieldNames={() => ({ parties: "role" })}
      before={async ({ contact, name, whatsapp }) =>
        contact !== null || confirmedNew.current || (await isNew({ name, whatsapp }))
      }
      unconfirmed={(error, hasLeft) => {
        if (!isRegistering.current) return undefined;
        return hasLeft ? maybeCustomerLate : maybeCustomer(error);
      }}
      save={async ({ contact, name, whatsapp, ownership, role }) => {
        let customer = contact;
        isRegistering.current = !contact;
        if (!customer) {
          const { id } = await registerCustomer({ name, whatsapp, ownership: toOwnership(ownership) }).catch((error) => {
            // After a lost answer the person may already be there: the next try looks again.
            personChanged();
            throw error;
          });
          isRegistering.current = false;
          customer = { id, name };
          choose({ contact: customer, registering: false });
          onRegistered(customer);
        }
        await update(deal.version, { parties: [...toPartyBody(deal.parties), { contact_id: customer.id, role }] });
        onAdded(customer.id);
      }}
    >
      {contact && (
        <div className="space-y-2">
          <p className="text-sm">
            Cliente
            <span className="block text-base font-semibold wrap-anywhere">{contact.name}</span>
          </p>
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
              participantIds={deal.parties.map(({ contact_id }) => contact_id)}
              error={errors.contact?.message}
              onPick={({ id, name }) => {
                choose({ contact: { id, name }, registering: false });
                focusLater("role");
              }}
              onCreate={(typed) => {
                choose({ contact: null, registering: true });
                // Coming back from the search with nothing there keeps what was typed here.
                if (typed.name) setValue("name", typed.name, { shouldDirty: true });
                if (typed.whatsapp) setValue("whatsapp", typed.whatsapp, { shouldDirty: true });
                focusLater(typed.name ? "whatsapp" : "name");
              }}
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
          <OwnershipField control={control} />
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
      <Controller
        control={control}
        name="role"
        render={({ field: { onChange, ...field } }) => (
          <RadioField
            {...field}
            legend="Papel no negócio"
            options={roleOptionsOf(deal)}
            onValueChange={onChange}
            error={errors.role?.message}
            className="gap-0"
          />
        )}
      />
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
    </DealForm>
  );
}
