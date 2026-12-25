"use client";

import { useEffect, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import type { SearchedCustomer } from "../api/use-record";
import { Section } from "./held-deals";
import { RecordRequestSheet, type RecordRequestProps } from "./record-request-sheet";
import { titleRef } from "./title-ref";

const buttonClass = "h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-auto";

type RequestOf = Omit<RecordRequestProps, "contactId" | "onDone">;

type Props<Found> = {
  title: string;
  intro: string;
  nobody: string;
  // Always the same words, whatever happened to the customer.
  recordedText: React.ReactNode;
  // Of an erasure, when recording it already erases something.
  erasureRecordedText?: React.ReactNode;
  numberHelp?: string;
  // Two people may use the same WhatsApp: the name of who asks tells them apart.
  nameHelp?: string;
  search: (searched: SearchedCustomer) => Promise<Found[]>;
  // The text of a found customer, and what its button says of it to who does not see the list.
  textOf: (customer: Found) => string;
  labelOf: (customer: Found) => string;
  // What was typed is only read here, never kept with the request.
  requestOf: (customer: Found, searched: SearchedCustomer) => RequestOf;
};

// A customer by a whole number, to record what they asked for.
export function CustomerSearch<Found extends { contact_id: string }>({
  title,
  intro,
  nobody,
  recordedText,
  erasureRecordedText = recordedText,
  numberHelp,
  nameHelp,
  search: read,
  textOf,
  labelOf,
  requestOf,
}: Props<Found>) {
  const form = useForm({ defaultValues: { number: "", name: "" } });
  const { reset } = form;
  const { errors, isSubmitting } = form.formState;
  const [found, setFound] = useState<Found[]>();
  const [chosen, setChosen] = useState<{ key: string; contactId: string; request: RequestOf }>();
  const [recorded, setRecorded] = useState<Parameters<RecordRequestProps["onDone"]>[0]>();
  const [failure, setFailure] = useState<Error>();
  const recordedRef = useRef<HTMLParagraphElement>(null);
  const visit = useRef(0);
  const { sheet, show, landOn } = useSheet(titleRef);

  // Next keeps the page hidden after the person leaves: the number and what it found must not wait there.
  useEffect(
    () => () => {
      visit.current += 1;
      reset();
      setFound(undefined);
      setChosen(undefined);
      setRecorded(undefined);
      setFailure(undefined);
    },
    [reset],
  );

  async function search({ number, name }: SearchedCustomer) {
    const { current } = visit;
    setFound(undefined);
    setRecorded(undefined);
    setFailure(undefined);
    try {
      const people = await read({ number: number.trim(), name: name.trim() });
      if (visit.current === current) setFound(people);
    } catch (error) {
      if (visit.current !== current || showFieldFailure(form, error)) return;
      if (error instanceof Error) setFailure(error);
    }
  }

  return (
    <Section title={title}>
      <p className="text-sm">{intro}</p>
      <p ref={recordedRef} role="status" tabIndex={-1} className="text-sm font-medium wrap-anywhere empty:sr-only">
        {recorded && (recorded === "erasure" ? erasureRecordedText : recordedText)}
      </p>
      {failure && <SaveFailure error={failure} />}
      <form noValidate className="space-y-4 md:max-w-md" onSubmit={(event) => void form.handleSubmit(search)(event)}>
        <FormField label="CPF, CNPJ ou WhatsApp inteiro" help={numberHelp} error={errors.number?.message}>
          {(control) => (
            <Input
              {...control}
              {...form.register("number", {
                validate: (number) => number.trim() !== "" || "Digite o número inteiro.",
                // What was found is about another number.
                onChange: () => setFound(undefined),
              })}
              autoComplete="off"
              data-not-kept
              readOnly={isSubmitting}
              className="h-11"
            />
          )}
        </FormField>
        {nameHelp && (
          <FormField label="Nome de quem está pedindo" help={nameHelp} error={errors.name?.message}>
            {(control) => (
              <Input
                {...control}
                {...form.register("name", { onChange: () => setFound(undefined) })}
                autoComplete="off"
                data-not-kept
                readOnly={isSubmitting}
                className="h-11"
              />
            )}
          </FormField>
        )}
        <Button
          type="submit"
          className={buttonClass}
          aria-disabled={isSubmitting}
          onClick={(event) => {
            if (isSubmitting) event.preventDefault();
          }}
        >
          {isSubmitting ? "Procurando…" : "Procurar"}
        </Button>
      </form>
      <p role="status" className="text-sm empty:sr-only">
        {found?.length === 0 && nobody}
        {found && found.length > 0 && <span className="sr-only">Cliente encontrado.</span>}
      </p>
      {found && found.length > 0 && (
        <Card className="py-0">
          <ul className="divide-y px-4">
            {found.map((customer, index) => (
              <li key={index} className="space-y-3 py-4 text-sm wrap-anywhere">
                <p>{textOf(customer)}</p>
                <Button
                  variant="outline"
                  className={buttonClass}
                  aria-label={`Registrar pedido: ${labelOf(customer)}`}
                  onClick={({ currentTarget }) => {
                    setRecorded(undefined);
                    setChosen({
                      contactId: customer.contact_id,
                      key: `${customer.contact_id} ${labelOf(customer)}`,
                      request: requestOf(customer, form.getValues()),
                    });
                    show(currentTarget);
                  }}
                >
                  Registrar pedido
                </Button>
              </li>
            ))}
          </ul>
        </Card>
      )}
      {chosen && (
        <RecordRequestSheet
          key={chosen.key}
          {...chosen.request}
          contactId={chosen.contactId}
          sheet={sheet}
          onDone={(kind) => {
            reset();
            setFound(undefined);
            setRecorded(kind);
            landOn(() => recordedRef.current);
            sheet.onOpenChange(false);
          }}
        />
      )}
    </Section>
  );
}
