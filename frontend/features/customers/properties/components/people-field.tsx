"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useImperativeHandle, useRef, useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { FieldProblem } from "@/components/shared/field-problem";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { InternationalPhoneField } from "@/components/shared/international-phone-field";
import { invalidWhatsapp, isValidInternationalPhone } from "@/components/shared/international-phone";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { findMatches, searchContacts } from "@/features/customers/shared/api/contacts";
import { ContactSearch, type TypedPerson } from "@/features/customers/shared/components/contact-search";
import { PossibleMatches, usePossibleMatches } from "@/features/customers/shared/components/possible-matches";
import { text } from "@/features/customers/shared/schemas/text";
import { useCurrentUser } from "@/lib/session";
import { registerOwner } from "../api/use-property";
import type { Customer } from "../schemas/property";
import { maxPeople } from "../schemas/rental";

type Texts = { legend: string; help: string; add: string; full: string };

// Customers chosen for a form, one after the other, or registered right there.
export function PeopleField({
  texts: { legend, help, add, full },
  people,
  onChange,
  isNew,
  onNew,
  takenIds = [],
  takenText,
  error,
  ref,
}: {
  texts: Texts;
  people: Customer[];
  onChange: (people: Customer[]) => void;
  // Registering somebody: kept by the form, which does not go on without the end of it.
  isNew: boolean;
  onNew: (isNew: boolean) => void;
  // Who cannot be chosen, besides the ones already in the list.
  takenIds?: string[];
  takenText?: string;
  error?: string;
  ref?: React.Ref<HTMLElement>;
}) {
  const canRegister = useCurrentUser().data?.workspace?.permissions.includes("customer:write");
  const boxRef = useRef<HTMLFieldSetElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const afterRedraw = useAfterRedraw();
  const [isSearching, setIsSearching] = useState(false);
  const [typed, setTyped] = useState<TypedPerson>({ name: "", whatsapp: "" });
  const chosen = people.map(({ id }) => id);
  const showsSearch = !isNew && people.length < maxPeople && (isSearching || people.length === 0);

  useImperativeHandle<HTMLElement | null, HTMLElement | null>(ref, () => boxRef.current);
  const focusBox = () => afterRedraw(() => boxRef.current?.focus());

  function include(person: Customer) {
    setIsSearching(false);
    onNew(false);
    if (!chosen.includes(person.id)) onChange([...people, person]);
    focusBox();
  }

  return (
    <fieldset ref={boxRef} tabIndex={-1} data-problem={error ? "" : undefined} className="space-y-3">
      <legend className="text-sm font-medium">{legend}</legend>
      <p className="text-sm text-muted-foreground">{help}</p>
      {people.length > 0 && (
        <ul className="divide-y rounded-md border">
          {people.map(({ id, name }) => (
            <li key={id} className="flex min-h-11 items-center justify-between gap-3 px-3 py-1 text-sm">
              <span className="min-w-0 font-semibold wrap-anywhere">{name}</span>
              <Button
                variant="outline"
                type="button"
                className="h-11 md:h-9"
                onClick={() => {
                  onChange(people.filter((person) => person.id !== id));
                  focusBox();
                }}
              >
                Tirar<span className="sr-only">: {name}</span>
              </Button>
            </li>
          ))}
        </ul>
      )}
      {error && <FieldProblem>{error}</FieldProblem>}
      {showsSearch && (
        <ContactSearch
          ref={searchRef}
          search={searchContacts}
          participantIds={[...chosen, ...takenIds]}
          participantText={takenIds.length > 0 ? takenText : "Já está na lista"}
          onPick={({ id, name }) => include({ id, name })}
          onCreate={
            canRegister
              ? (person) => {
                  setTyped(person);
                  onNew(true);
                }
              : undefined
          }
        />
      )}
      {isNew && (
        <NewPerson
          start={typed}
          onRegistered={include}
          onCancel={() => {
            onNew(false);
            setIsSearching(true);
            afterRedraw(() => searchRef.current?.focus());
          }}
        />
      )}
      {!isNew && !showsSearch && people.length < maxPeople && (
        <Button
          variant="outline"
          type="button"
          className="h-11 md:h-9"
          onClick={() => {
            setIsSearching(true);
            afterRedraw(() => searchRef.current?.focus());
          }}
        >
          {add}
        </Button>
      )}
      {people.length >= maxPeople && <p className="text-sm text-muted-foreground">{full}</p>}
    </fieldset>
  );
}

const personSchema = z.object({
  name: text(120).refine(Boolean, "Informe o nome."),
  whatsapp: z.string().refine(isValidInternationalPhone, invalidWhatsapp),
});

// Inside another form, so without a <form> of its own: Enter registers the person instead of sending the outer one.
function NewPerson({
  start,
  onRegistered,
  onCancel,
}: {
  start: TypedPerson;
  onRegistered: (person: Customer) => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const boxRef = useRef<HTMLDivElement>(null);
  const confirmedNew = useRef(false);
  const { matches, clear, isNew } = usePossibleMatches(findMatches);
  const [failure, setFailure] = useState<Error>();
  const form = useForm({ resolver: zodResolver(personSchema), defaultValues: start });
  const { control, formState, register, setFocus } = form;
  const { errors, isSubmitting } = formState;

  useEffect(() => setFocus(start.name ? "whatsapp" : "name"), [setFocus, start.name]);

  function personChanged() {
    confirmedNew.current = false;
    clear();
  }

  const submit = form.handleSubmit(async ({ name, whatsapp }) => {
    setFailure(undefined);
    try {
      if (!confirmedNew.current && !(await isNew({ name, whatsapp }))) return;
      if (!boxRef.current) return;
      const { id } = await registerOwner({ name, whatsapp, source: null });
      void queryClient.invalidateQueries({ queryKey: ["customers"], refetchType: "none" });
      if (boxRef.current) onRegistered({ id, name });
      else toast.info(`O cadastro de ${name} ficou em Clientes.`);
    } catch (error) {
      // After a lost answer the person may already be there: the next try looks again.
      confirmedNew.current = false;
      if (!showFieldFailure(form, error) && error instanceof Error) setFailure(error);
    }
  });
  const send = () => {
    if (!isSubmitting) void submit();
  };

  return (
    <div
      ref={boxRef}
      className="space-y-4 rounded-lg border p-4"
      onKeyDown={(event) => {
        if (event.key !== "Enter" || !(event.target instanceof HTMLInputElement)) return;
        event.preventDefault();
        send();
      }}
    >
      {failure && <SaveFailure error={failure} />}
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
      <PossibleMatches
        matches={matches}
        pending={isSubmitting}
        onUse={({ id, name }) => onRegistered({ id, name })}
        onCreateAnyway={() => {
          confirmedNew.current = true;
          send();
        }}
      />
      <div className="flex flex-wrap gap-2">
        <Button type="button" className="h-11 aria-disabled:opacity-50 md:h-9" aria-disabled={isSubmitting} onClick={send}>
          {isSubmitting ? "Cadastrando…" : "Cadastrar e incluir"}
        </Button>
        <Button variant="outline" type="button" className="h-11 md:h-9" onClick={onCancel}>
          Buscar cliente cadastrado
        </Button>
      </div>
    </div>
  );
}
