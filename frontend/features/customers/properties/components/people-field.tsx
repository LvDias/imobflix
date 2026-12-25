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
import { ContactSearch } from "@/features/customers/shared/components/contact-search";
import { PossibleMatches, usePossibleMatches } from "@/features/customers/shared/components/possible-matches";
import { text } from "@/features/customers/shared/schemas/text";
import { useCurrentUser } from "@/lib/session";
import { registerOwner } from "../api/use-property";
import type { Customer } from "../schemas/property";
import { maxPeople, type PersonDraft } from "../schemas/rental";

type Texts = { legend: string; help: string; add: string; full: string };

// Customers chosen for a form, one after the other, or registered right there.
export function PeopleField({
  texts: { legend, help, add, full },
  people,
  onChange,
  draft,
  onDraft,
  takenIds = [],
  takenText,
  error,
  ref,
}: {
  texts: Texts;
  people: Customer[];
  // Over the list of the moment: a registration that answers late must not bring back who left meanwhile.
  onChange: (update: (people: Customer[]) => Customer[]) => void;
  // Kept by the form, which does not go on without the end of it.
  draft: PersonDraft;
  onDraft: (draft: PersonDraft) => void;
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
  const [takesFocus, setTakesFocus] = useState(false);
  const isNew = draft.isOpen;
  const chosen = people.map(({ id }) => id);
  const showsSearch = !isNew && people.length < maxPeople && (isSearching || people.length === 0);

  useImperativeHandle<HTMLElement | null, HTMLElement | null>(ref, () => boxRef.current);
  const focusBox = () => afterRedraw(() => boxRef.current?.focus());

  function include(person: Customer) {
    setIsSearching(false);
    onDraft({ isOpen: false, name: "", whatsapp: "" });
    onChange((now) => (now.some(({ id }) => id === person.id) ? now : [...now, person]));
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
                  onChange((now) => now.filter((person) => person.id !== id));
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
                  setTakesFocus(true);
                  // The search only takes the place of what it brings.
                  onDraft({
                    isOpen: true,
                    name: person.name || draft.name,
                    whatsapp: person.whatsapp || draft.whatsapp,
                  });
                }
              : undefined
          }
        />
      )}
      {isNew && (
        <NewPerson
          start={draft}
          takesFocus={takesFocus}
          onTyped={(typed) => onDraft({ isOpen: true, ...typed })}
          onRegistered={include}
          onCancel={() => {
            onDraft({ ...draft, isOpen: false });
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
  start: { name, whatsapp },
  takesFocus,
  onTyped,
  onRegistered,
  onCancel,
}: {
  start: PersonDraft;
  // Not when the group around it is only opened again.
  takesFocus: boolean;
  onTyped: (typed: Omit<PersonDraft, "isOpen">) => void;
  onRegistered: (person: Customer) => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const boxRef = useRef<HTMLDivElement>(null);
  const confirmedNew = useRef(false);
  const { matches, clear, isNew } = usePossibleMatches(findMatches);
  const [failure, setFailure] = useState<Error>();
  const form = useForm({ resolver: zodResolver(personSchema), defaultValues: { name, whatsapp } });
  const { control, formState, getValues, register, setFocus } = form;
  const { errors, isSubmitting } = formState;

  const firstEmpty = useRef<"name" | "whatsapp">(name ? "whatsapp" : "name");
  useEffect(() => {
    if (takesFocus) setFocus(firstEmpty.current);
  }, [setFocus, takesFocus]);

  function personChanged() {
    confirmedNew.current = false;
    clear();
    onTyped(getValues());
  }

  async function save({ name, whatsapp }: z.output<typeof personSchema>) {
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
  }
  // Made on the click: during a render it would hold the refs that the save reads.
  const send = () => {
    if (!isSubmitting) void form.handleSubmit(save)();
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
              onChange(phone);
              personChanged();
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
