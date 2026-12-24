"use client";

import { useEffect, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { searchDepartedCustomers, type FoundCustomer } from "../api/use-record";
import { Section } from "./held-deals";
import { RecordRequestSheet } from "./record-request-sheet";
import { titleRef } from "./title-ref";

const buttonClass = "h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-auto";
const whereTheyWent = ({ broker_name, left_on }: FoundCustomer) =>
  `Os dados foram para ${broker_name ?? "o corretor"} em ${formatDay(left_on)}.`;

// The answer is all that the agency learns: nothing here depends on whether the customer arrived or waits.
export function DepartedCustomerSearch() {
  const form = useForm({ defaultValues: { number: "" } });
  const { reset } = form;
  const { errors, isSubmitting } = form.formState;
  const [found, setFound] = useState<FoundCustomer[]>();
  const [chosen, setChosen] = useState<FoundCustomer>();
  const [recorded, setRecorded] = useState<string>();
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

  async function search({ number }: { number: string }) {
    const { current } = visit;
    setFound(undefined);
    setRecorded(undefined);
    setFailure(undefined);
    try {
      const people = await searchDepartedCustomers(number.trim());
      if (visit.current === current) setFound(people);
    } catch (error) {
      if (visit.current !== current || showFieldFailure(form, error)) return;
      if (error instanceof Error) setFailure(error);
    }
  }

  return (
    <Section title="Procurar cliente que saiu">
      <p className="text-sm">
        Use quando a própria pessoa pedir para corrigir ou apagar os dados dela. A busca fica registrada.
      </p>
      <p ref={recordedRef} role="status" tabIndex={-1} className="text-sm font-medium wrap-anywhere empty:sr-only">
        {recorded}
      </p>
      {failure && <SaveFailure error={failure} />}
      <form noValidate className="space-y-4 md:max-w-md" onSubmit={(event) => void form.handleSubmit(search)(event)}>
        <FormField label="CPF, CNPJ ou WhatsApp inteiro" error={errors.number?.message}>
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
        {found?.length === 0 && "Nenhum cliente que saiu tem este número."}
        {found && found.length > 0 && <span className="sr-only">Cliente encontrado.</span>}
      </p>
      {found && found.length > 0 && (
        <Card className="py-0">
          <ul className="divide-y px-4">
            {found.map((customer) => (
              <li key={`${customer.departure_id}-${customer.contact_id}`} className="space-y-3 py-4 text-sm wrap-anywhere">
                <p>{whereTheyWent(customer)}</p>
                <Button
                  variant="outline"
                  className={buttonClass}
                  aria-label={`Registrar pedido: cliente que saiu com ${customer.broker_name ?? "o corretor"} em ${formatDay(customer.left_on)}`}
                  onClick={({ currentTarget }) => {
                    setRecorded(undefined);
                    setChosen(customer);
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
          key={`${chosen.departure_id}-${chosen.contact_id}`}
          customer={chosen}
          intro={whereTheyWent(chosen)}
          sheet={sheet}
          onDone={() => {
            reset();
            setFound(undefined);
            setRecorded("Pedido registrado. O corretor responde na página da saída dele.");
            landOn(() => recordedRef.current);
            sheet.onOpenChange(false);
          }}
        />
      )}
    </Section>
  );
}
