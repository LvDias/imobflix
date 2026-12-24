"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useId, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter } from "@/components/shared/form-sheet";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { SheetClose } from "@/components/ui/sheet";
import { useAnonymizationPreview } from "@/features/customers/shared/api/use-erasures";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import type { Person } from "@/features/customers/shared/components/privacy-slots";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { anonymizeContact, type AnonymizationPreview, type Retention } from "../api/use-privacy";
import { customers, useFinalWrite, type CustomerList } from "./use-final-write";
import { WhatHappensToProperties } from "./what-happens-to-properties";
import { WhatIsErased } from "./what-is-erased";

const schema = z.object({ name: z.string().trim().min(1, "O nome não confere.") });
const changed = "O que será apagado mudou, e nada foi apagado ainda. Confira a lista e digite o nome de novo.";
const unread =
  "O que será apagado mudou, e nada foi apagado ainda. Não foi possível carregar a lista nova: digite o nome e tente de novo.";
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
      preview={query.data}
      onExport={onExport}
      onAsk={onAsk}
      onRetained={setRetention}
      onReread={async () => {
        const { data, isSuccess } = await query.refetch();
        return isSuccess ? data : undefined;
      }}
      busyRef={busyRef}
    />
  );
}

function AnonymizeForm({
  contact,
  list,
  preview: opened,
  onExport,
  onAsk,
  onRetained,
  onReread,
  busyRef,
}: Props & {
  list: CustomerList;
  preview: AnonymizationPreview;
  onRetained: (retention: Retention) => void;
  onReread: () => Promise<AnonymizationPreview | undefined>;
  busyRef: React.RefObject<boolean>;
}) {
  const id = useId();
  const { pending, run } = useFinalWrite("Anonimizar", busyRef, list);
  // What the person read. A later read only takes its place together with the notice that it changed.
  const [preview, setPreview] = useState(opened);
  const [change, setChange] = useState<string>();
  const [failure, setFailure] = useState<Error>();
  const form = useForm({ resolver: zodResolver(schema), defaultValues: { name: "" } });
  const { errors, isDirty } = form.formState;
  const erasesProperties = preview.properties.some(({ has_other_owners }) => !has_other_owners);
  const { canRead } = usePropertyAccess();
  const hasAuthorizations = preview.erased_property_authorizations.length + preview.kept_property_authorizations.length > 0;
  const keepsFiles = preview.kept_property_files.length + preview.kept_property_photos.length > 0;
  const fieldRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (errors.name) fieldRef.current?.scrollIntoView({ block: "nearest" });
  }, [errors.name]);

  const submit = form.handleSubmit(({ name }) => {
    setFailure(undefined);
    setChange(undefined);
    return run(
      { id: contact.id, reason: "anonymized" },
      async () => {
        const { retention } = await anonymizeContact(contact.id, name, preview);
        if (retention) return { text: retentionText(retention), show: () => onRetained(retention) };
        return { path: list.path, notice: "Dados apagados." };
      },
      async (error) => {
        if (error instanceof ApiError && error.status === 409 && error.detail?.code === "conflict") {
          const fresh = await onReread();
          if (fresh) setPreview(fresh);
          form.reset();
          setChange(fresh ? changed : unread);
          return;
        }
        if (!showFieldFailure(form, error)) setFailure(error);
      },
    );
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {change && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{change}</FormAlert>
        </div>
      )}
      {failure && (
        <SaveFailure error={failure}>
          {onAsk && failure instanceof ApiError && failure.detail?.code === "refused" && (
            <Button type="button" variant="outline" className="mt-2 h-11 text-foreground md:h-9" onClick={onAsk}>
              Pedir para apagar
            </Button>
          )}
        </SaveFailure>
      )}
      <div className="space-y-4 text-sm">
        <WhatIsErased id={id} deals={preview.deals_with_other_people} />
        <WhatHappensToProperties id={`${id}-properties`} preview={preview} />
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
              aria-describedby={[control["aria-describedby"], id, erasesProperties && `${id}-properties`, hasAuthorizations && `${id}-properties-authorizations`, keepsFiles && `${id}-properties-files`, canRead && `${id}-properties-former`, `${id}-again`].filter(Boolean).join(" ")}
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
