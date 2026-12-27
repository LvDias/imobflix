"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import type { z } from "zod";
import { FieldProblem } from "@/components/shared/field-problem";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useLateFailure, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { InternationalPhoneField } from "@/components/shared/international-phone-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { findMatches, searchContacts } from "@/features/customers/shared/api/contacts";
import { ContactSearch } from "@/features/customers/shared/components/contact-search";
import { OwnershipField, useOwnershipStart } from "@/features/customers/shared/components/ownership-field";
import {
  maybeCustomer,
  maybeCustomerLate,
  PossibleMatches,
  usePossibleMatches,
} from "@/features/customers/shared/components/possible-matches";
import { toOwnership } from "@/features/customers/shared/schemas/ownership";
import { ApiError } from "@/lib/api/client";
import { useContactWrites } from "../api/use-contacts";
import { useReferralWrites, type Referral, type Referred } from "../api/use-referral";
import { referralSchema, type Customer } from "../schemas/referral";
import { ofWhat } from "./referral-reason-form";

export function ReferralForm({
  referred,
  referral,
  registered,
  onRegistered,
  onSaved,
  onReload,
}: {
  referred: Referred;
  referral: Referral | undefined;
  registered: Customer | null;
  onRegistered: (customer: Customer) => void;
  onSaved: () => void;
  onReload: () => Promise<unknown>;
}) {
  const { create } = useContactWrites();
  const { save, reload } = useReferralWrites(referred);
  const formRef = useRef<HTMLFormElement>(null);
  const confirmedNew = useRef(false);
  const afterRedraw = useAfterRedraw();
  const [failure, setFailure] = useState<{ error: Error; unconfirmed?: string }>();
  const saidLate = useLateFailure(undefined, { recordId: referred.id });
  const rereadAfter = useRereadAfterDoubt(reload);
  const { matches, clear, isNew } = usePossibleMatches(findMatches);
  const noOwnership = useOwnershipStart();
  const before = referral?.referrer;
  const isChange = (contact: Customer | null) => Boolean(before) && (!contact || contact.id !== before?.id);
  const schema = referralSchema(referred.id, isChange);
  const form = useForm<z.input<typeof schema>, unknown, z.output<typeof schema>>({
    resolver: zodResolver(schema),
    defaultValues: {
      contact: registered ?? (before?.id ? { id: before.id, name: before.name } : null),
      registering: false,
      name: "",
      whatsapp: "",
      ownership: noOwnership,
      note: referral?.note ?? "",
      reason: "",
    },
  });
  const { control, formState, register, setFocus, setValue } = form;
  const { errors, isDirty, isSubmitting } = formState;
  const [contact, registering] = useWatch({ control, name: ["contact", "registering"] });
  const changes = isChange(contact);

  function personChanged() {
    confirmedNew.current = false;
    clear();
  }

  function choose(next: { contact: Customer | null; registering: boolean }) {
    personChanged();
    setValue("contact", next.contact, { shouldDirty: true });
    setValue("registering", next.registering, { shouldDirty: true });
    setValue("ownership", noOwnership);
    form.clearErrors(["contact", "name", "whatsapp", "ownership", "reason"]);
  }

  const focusLater = (name: "contact" | "name" | "whatsapp" | "note") => afterRedraw(() => setFocus(name));

  async function submit({ contact, name, whatsapp, ownership, note, reason }: z.output<typeof schema>) {
    setFailure(undefined);
    let isRegistering = !contact;
    try {
      let referrer = contact;
      if (!referrer) {
        if (!confirmedNew.current && !(await isNew({ name, whatsapp }))) return;
        const { id } = await create({ name, whatsapp, ownership: toOwnership(ownership) }).catch((error) => {
          // After a lost answer the person may already be there: the next try looks again.
          personChanged();
          throw error;
        });
        isRegistering = false;
        referrer = { id, name };
        choose({ contact: referrer, registering: false });
        onRegistered(referrer);
      }
      await save({
        referrer_id: referrer.id,
        note: note || null,
        version: referral?.version,
        reason: isChange(referrer) ? reason : null,
      });
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) void reload().catch(() => {});
      rereadAfter(error);
      if (saidLate(error, isRegistering ? maybeCustomerLate : undefined)) return;
      if (showFieldFailure(form, error, { referrer_id: "contact" }) || !(error instanceof Error)) return;
      setFailure({ error, unconfirmed: isRegistering ? maybeCustomer(error) : undefined });
      return;
    }
    saidLate.answered();
    toast.success("Indicação salva.");
    onSaved();
  }

  return (
    <form ref={formRef} noValidate className="space-y-6" onSubmit={(event) => void form.handleSubmit(submit)(event)}>
      {failure && <SaveFailure {...failure} onReload={onReload} />}
      {contact && (
        <div className="space-y-2">
          <p className="text-sm">
            Quem indicou
            <span className="block text-base font-semibold wrap-anywhere">{contact.name}</span>
          </p>
          {contact.id === registered?.id && (
            <p className="text-sm text-muted-foreground">Este cadastro já está em Clientes. Falta salvar a indicação.</p>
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
            Trocar quem indicou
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
              participantIds={[referred.id]}
              participantText="É este cliente"
              error={errors.contact?.message}
              onPick={({ id, name }) => {
                choose({ contact: { id, name }, registering: false });
                focusLater("note");
              }}
              onCreate={(typed) => {
                choose({ contact: null, registering: true });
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
      <FormField label="Observação (opcional)" error={errors.note?.message}>
        {(field) => <Textarea {...field} {...register("note")} />}
      </FormField>
      {changes && (
        <FormField
          label="Motivo da troca"
          help={`Hoje quem indicou é ${before?.name}. O histórico do ${ofWhat[referred.kind]} guarda quem trocou e quando, sem os nomes.`}
          error={errors.reason?.message}
        >
          {(field) => <Textarea {...field} {...register("reason")} />}
        </FormField>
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
      <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
        {changes ? "Trocar quem indicou" : "Salvar"}
      </FormSheetFooter>
    </form>
  );
}
