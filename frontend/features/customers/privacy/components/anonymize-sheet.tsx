"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useId, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { SheetClose } from "@/components/ui/sheet";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import type { Person } from "@/features/customers/shared/components/privacy-slots";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { anonymizeContact, useAnonymizationPreview, type Retention } from "../api/use-privacy";
import { DealTabLink } from "./deal-tab-link";
import { customers, useFinalWrite, type CustomerList } from "./use-final-write";

type SharedDeal = components["schemas"]["SharedDealDto"];

const schema = z.object({ name: z.string().trim().min(1, "O nome não confere.") });
const isMissing = (error: unknown) => error instanceof ApiError && error.status === 404;

function retentionText({ closed_on, allowed_on }: Retention) {
  return `Este cliente participou de um negócio fechado em ${formatDay(closed_on)}. Precisamos guardar estes dados até ${formatDay(allowed_on)}.`;
}

type Props = { contact: Person; list?: CustomerList; onExport?: () => void };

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

function Anonymization({ contact, list = customers, onExport, busyRef }: Props & { busyRef: React.RefObject<boolean> }) {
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
      onExport={onExport}
      onRetained={setRetention}
      busyRef={busyRef}
    />
  );
}

function AnonymizeForm({
  contact,
  list,
  deals,
  onExport,
  onRetained,
  busyRef,
}: Props & {
  list: CustomerList;
  deals: SharedDeal[];
  onRetained: (retention: Retention) => void;
  busyRef: React.RefObject<boolean>;
}) {
  const id = useId();
  const { pending, run } = useFinalWrite("Anonimizar", busyRef, list);
  const [failure, setFailure] = useState<Error>();
  const form = useForm({ resolver: zodResolver(schema), defaultValues: { name: "" } });
  const { errors, isDirty } = form.formState;
  const fieldRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (errors.name) fieldRef.current?.scrollIntoView({ block: "nearest" });
  }, [errors.name]);

  const live = deals.filter(({ is_removed }) => !is_removed);
  const removed = deals.filter(({ is_removed }) => is_removed);

  const submit = form.handleSubmit(({ name }) => {
    setFailure(undefined);
    return run(
      { id: contact.id, reason: "anonymized" },
      async () => {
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
      {failure && <SaveFailure error={failure} />}
      <div className="space-y-4 text-sm">
        <div id={id} className="space-y-4">
          <p>
            <strong className="font-semibold">Apaga de vez:</strong> nome, contatos, documentos, endereço, nascimento,
            anotações, arquivos, dados do interesse e o texto da linha do tempo e dos follow-ups.
          </p>
          <p>
            <strong className="font-semibold">Continua:</strong> os negócios, com valor, datas e etapa, em nome de
            “Pessoa removida”. A descrição, o checklist e os comentários também são apagados quando não há outra pessoa
            no negócio.
          </p>
        </div>
        {live.length > 0 && (
          <div className="space-y-2">
            <p id={`${id}-live`}>
              Nestes negócios há outra pessoa. Textos e arquivos ficam; confira se citam quem pediu.
            </p>
            <ul aria-labelledby={`${id}-live`} className="list-disc space-y-2 pl-5">
              {live.map((deal) => (
                <li key={deal.id}>
                  <DealTabLink deal={deal} />
                </li>
              ))}
            </ul>
          </div>
        )}
        {removed.length > 0 && (
          <div className="space-y-2">
            <p id={`${id}-removed`}>Estes negócios removidos serão apagados, mesmo com outra pessoa neles.</p>
            <ul aria-labelledby={`${id}-removed`} className="list-disc space-y-2 pl-5">
              {removed.map((deal) => (
                <li key={deal.id} className="wrap-anywhere">
                  {deal.property_title || "Negócio"}
                </li>
              ))}
            </ul>
          </div>
        )}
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
