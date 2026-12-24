"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useId, useRef, useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { z } from "zod";
import { ErrorState } from "@/components/shared/error-state";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { SheetClose } from "@/components/ui/sheet";
import { useAnonymizationPreview } from "@/features/customers/shared/api/use-erasures";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import type { Person } from "@/features/customers/shared/components/privacy-slots";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { anonymizeContact, askAgencyToErase, type ArrivedFrom, type Retention } from "../api/use-privacy";
import { customers, useFinalWrite, type CustomerList } from "./use-final-write";
import { WhatIsErased, type SharedDeal } from "./what-is-erased";

const schema = z.object({ name: z.string().trim().min(1, "O nome não confere."), tells_agency: z.boolean() });

// Nothing is erased here unless the request that the person ticked was sent.
async function tellAgencies(arrivedFrom: ArrivedFrom[]) {
  try {
    await Promise.all(arrivedFrom.map(askAgencyToErase));
  } catch (error) {
    if (!(error instanceof Error)) throw error;
    const reason = isMissing(error) ? "Veja a página da sua saída." : failureText(error);
    return `Não foi possível enviar o pedido à imobiliária, e nada foi anonimizado. ${reason} Tente de novo ou desmarque a caixa.`;
  }
}

const isMissing = (error: unknown) => error instanceof ApiError && error.status === 404;

function retentionText({ closed_on, allowed_on }: Retention) {
  return `Este cliente participou de um negócio fechado em ${formatDay(closed_on)}. Precisamos guardar estes dados até ${formatDay(allowed_on)}.`;
}

type Props = { contact: Person; list?: CustomerList; onExport?: () => void; onAsk?: () => void };

export function AnonymizeSheet({ sheet, ...props }: Props & { sheet: SheetControl["sheet"] }) {
  const busyRef = useRef(false);
  return (
    <FormSheet
      title={`Anonimizar ${props.contact.name}`}
      startsAtTitle
      {...sheet}
      onOpenChange={(open) => {
        if (!busyRef.current) sheet.onOpenChange(open);
      }}
    >
      <Anonymization {...props} busyRef={busyRef} />
    </FormSheet>
  );
}

function Notice({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="space-y-4 text-sm">
      <h3 ref={focusOnMount} tabIndex={-1} className="text-base font-semibold">
        {title}
      </h3>
      <p>{children}</p>
      <SheetClose asChild>
        <Button className="h-11 md:h-9">Entendi</Button>
      </SheetClose>
    </div>
  );
}

function Anonymization({ contact, list = customers, onExport, onAsk, busyRef }: Props & { busyRef: React.RefObject<boolean> }) {
  const query = useAnonymizationPreview(contact.id);
  const [retention, setRetention] = useState<Retention>();

  if (retention) return <Notice title="Ainda não é possível anonimizar">{retentionText(retention)}</Notice>;
  if (isMissing(query.error)) {
    return (
      <Notice title="Não encontramos este cliente">{list.gone}</Notice>
    );
  }
  if (!query.data) {
    if (!query.isError) return <LoadingRows rows={6} />;
    return (
      <ErrorState
        description="Não foi possível carregar os negócios desta pessoa."
        retrying={query.isFetching}
        onRetry={() => void query.refetch()}
      />
    );
  }
  return (
    <AnonymizeForm
      contact={contact}
      list={list}
      deals={query.data.deals_with_other_people}
      arrivedFrom={query.data.arrived_from}
      onExport={onExport}
      onAsk={onAsk}
      onRetained={setRetention}
      busyRef={busyRef}
    />
  );
}

function AnonymizeForm({
  contact,
  list,
  deals,
  arrivedFrom,
  onExport,
  onAsk,
  onRetained,
  busyRef,
}: Props & {
  list: CustomerList;
  deals: SharedDeal[];
  // The agencies this customer came from. Empty for any other customer.
  arrivedFrom: ArrivedFrom[];
  onRetained: (retention: Retention) => void;
  busyRef: React.RefObject<boolean>;
}) {
  const id = useId();
  const { pending, run } = useFinalWrite("Anonimizar", busyRef, list);
  const [failure, setFailure] = useState<Error>();
  const [untold, setUntold] = useState<string>();
  const form = useForm({ resolver: zodResolver(schema), defaultValues: { name: "", tells_agency: false } });
  const { errors, isDirty } = form.formState;
  const fieldRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (errors.name) fieldRef.current?.scrollIntoView({ block: "nearest" });
  }, [errors.name]);

  const submit = form.handleSubmit(({ name, tells_agency }) => {
    setFailure(undefined);
    setUntold(undefined);
    return run(
      { id: contact.id, reason: "anonymized" },
      async () => {
        const failed = tells_agency ? await tellAgencies(arrivedFrom) : undefined;
        if (failed) return { text: failed, show: () => setUntold(failed) };
        const { retention } = await anonymizeContact(contact.id, name);
        if (retention) return { text: retentionText(retention), show: () => onRetained(retention) };
        return { path: list.path, notice: "Dados apagados." };
      },
      (error) => {
        if (!showFieldFailure(form, error)) setFailure(error);
      },
    );
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {failure && (
        <SaveFailure error={failure}>
          {onAsk && failure instanceof ApiError && failure.detail?.code === "refused" && (
            <Button type="button" variant="outline" className="mt-2 h-11 text-foreground md:h-9" onClick={onAsk}>
              Pedir para apagar
            </Button>
          )}
        </SaveFailure>
      )}
      {untold && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{untold}</FormAlert>
        </div>
      )}
      <div className="space-y-4 text-sm">
        <WhatIsErased id={id} deals={deals} />
        <p>Negócios de que esta pessoa já saiu não aparecem aqui e podem ainda citar o nome dela.</p>
        <p id={`${id}-again`}>
          Confira também se a pessoa está em Clientes ou em Removidos com outro cadastro.
        </p>
        <p>
          <strong className="font-semibold">Não dá para desfazer.</strong> Se a pessoa pediu uma cópia, exporte antes.
        </p>
        {onExport && (
          <Button
            type="button"
            variant="link"
            className="h-11 px-0 underline aria-disabled:opacity-50 md:h-9"
            aria-disabled={pending}
            onClick={() => {
              if (!pending) onExport();
            }}
          >
            Exportar dados
          </Button>
        )}
      </div>
      {arrivedFrom.length > 0 && (
        <Controller
          control={form.control}
          name="tells_agency"
          render={({ field: { value, onChange, ...field } }) => (
            <CheckboxRow
              {...field}
              label="O cliente pediu para apagar também na imobiliária"
              hint="A imobiliária recebe um pedido seu para apagar a cópia dela, e decide. O pedido não diz que você tem este cadastro aqui."
              checked={value}
              onCheckedChange={(checked) => {
                if (!pending) onChange(checked === true);
              }}
            />
          )}
        />
      )}
      <div ref={fieldRef}>
        <FormField label={`Digite ${contact.name} para confirmar`} error={errors.name?.message}>
          {(control) => (
            <Input
              {...control}
              {...form.register("name")}
              aria-describedby={[control["aria-describedby"], id, `${id}-again`].filter(Boolean).join(" ")}
              autoComplete="off"
              spellCheck={false}
              readOnly={pending}
            />
          )}
        </FormField>
      </div>
      <FormSheetFooter destructive dirty={isDirty && !pending} pending={pending} pendingLabel="Anonimizando…">
        Anonimizar
      </FormSheetFooter>
    </form>
  );
}
