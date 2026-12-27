"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useImperativeHandle, useLayoutEffect, useRef, useState } from "react";
import { FormProvider, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { documentLabels, type DocumentType } from "@/components/shared/document-number";
import { maybeDone } from "@/components/shared/failure-text";
import { FieldProblem } from "@/components/shared/field-problem";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { isUnconfirmed, useSheetPlace, useSheetRefused } from "@/components/shared/form-sheet";
import { dropDoubt, sayDoubt } from "@/components/shared/lasting-notice";
import { staleVersion } from "@/components/shared/messages";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { AddressFields } from "@/features/customers/shared/components/address-fields";
import { useDocumentLock } from "@/features/customers/shared/api/use-ownership";
import { useRefusal } from "@/components/shared/use-refused-record";
import {
  documentLocked,
  RgField,
  RgIssuerField,
  TaxDocumentField,
  useCanSeeDocuments,
} from "@/features/customers/shared/components/identity-fields";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { ApiError } from "@/lib/api/client";
import { findByDocument, useBuyer, useClosingWrites, type Contact, type Missing } from "../api/use-closing";
import { useReadOnReturn } from "../api/use-read-on-return";
import { buyerSchema, type BuyerValues } from "../schemas/closing";
import { RefusedWhileEnding } from "./refused-while-ending";
import { UnreadOnReturn } from "./unread-on-return";
import { lateFailureText } from "./use-ending";

export type BuyerHandle = { focus: () => void; check: () => Promise<void> };
type Field = Missing["contacts"][number]["fields"][number];
type Person = { id: string; name: string };
type BuyerProps = {
  dealId: string;
  name: string;
  fields: Field[];
  participantIds: string[];
  onSaved: () => void;
  onTyping: (contactId: string, dirty: boolean) => void;
  onTyped: (contactId: string, dirty: boolean) => void;
  onReplace: (other: Person) => Promise<void>;
};

const addressParts = ["zip_code", "street", "number", "district", "city", "state"] as const;
const actionClass = "h-auto min-h-11 w-full whitespace-normal wrap-anywhere aria-disabled:opacity-50";
const nothingSaved = { saved: null, reveal: () => Promise.resolve("") };

export function BuyerBlock({
  contactId,
  takeTyped,
  ref,
  ...props
}: BuyerProps & { contactId: string; takeTyped: () => boolean; ref: React.Ref<BuyerHandle> }) {
  const id = useId();
  const { name, fields } = props;
  const headingRef = useRef<HTMLHeadingElement>(null);
  const formRef = useRef<Pick<BuyerHandle, "check">>(null);
  const canSeeDocuments = useCanSeeDocuments();
  const query = useBuyer(contactId);
  const isRefused = Boolean(useRefusal(contactId, query));
  const { isFresh } = useReadOnReturn(query.data, query.dataUpdatedAt);
  const [reloads, setReloads] = useState(0);
  const lock = useDocumentLock(query.data?.origin);
  const asksDocument = fields.includes("document");
  const contact = asksDocument && lock.isPending ? undefined : query.data;
  const lockedByBroker = asksDocument && lock.isLocked;
  const fillable = fields.filter(
    (field) => field === "address" || (canSeeDocuments && !(field === "document" && lockedByBroker)),
  );
  const locked = fields.filter((field) => !fillable.includes(field));

  useImperativeHandle(ref, () => ({
    focus: () => headingRef.current?.focus(),
    async check() {
      if (formRef.current) await formRef.current.check();
      else headingRef.current?.focus();
    },
  }));

  return (
    <section aria-labelledby={id} className="space-y-4 rounded-lg border p-4">
      <h4 id={id} ref={headingRef} tabIndex={-1} className="text-sm font-semibold wrap-anywhere">
        {name}
      </h4>
      {isRefused && <RefusedWhileEnding takeTyped={takeTyped} />}
      {!contact && !query.isError && !isRefused && <LoadingRows />}
      {!query.data && query.isError && !isRefused && (
        <LoadFailure
          retrying={query.isFetching}
          onRetry={() => {
            headingRef.current?.focus();
            void query.refetch();
          }}
        >
          Não foi possível carregar os dados.
        </LoadFailure>
      )}
      {contact && locked.length > 0 && (
        <p className="text-sm">
          Falta:{" "}
          {locked
            .map((field) => (field === "rg" ? "RG" : documentLabels[documentTypeOf(contact)]))
            .join(", ")}
          .{" "}
          <span className="text-muted-foreground">
            {lockedByBroker && `${documentLocked} `}
            {!canSeeDocuments && (!lockedByBroker || locked.length > 1) && "Peça a quem tem acesso aos documentos."}
          </span>
        </p>
      )}
      {contact && fillable.length > 0 && (
        <BuyerForm
          {...props}
          key={reloads}
          ref={formRef}
          contact={contact}
          reading={isFresh ? undefined : query}
          fields={fillable}
          onSaved={() => {
            setReloads((count) => count + 1);
            props.onSaved();
          }}
          onReload={async () => {
            await query.refetch({ throwOnError: true });
            setReloads((count) => count + 1);
          }}
        />
      )}
    </section>
  );
}

function documentTypeOf(contact: Contact | undefined): DocumentType {
  return contact?.contact_type === "company" ? "cnpj" : "cpf";
}

function BuyerForm({
  dealId,
  name,
  fields,
  participantIds,
  contact,
  reading,
  onSaved,
  onTyping,
  onTyped,
  onReplace,
  onReload,
  ref,
}: BuyerProps & {
  contact: Contact;
  // The page came back and the customer was not read again yet.
  reading: ReturnType<typeof useBuyer> | undefined;
  onReload: () => Promise<unknown>;
  ref: React.Ref<Pick<BuyerHandle, "check">>;
}) {
  const [start] = useState(contact);
  const formRef = useRef<HTMLFormElement>(null);
  const { refresh, updateContact } = useClosingWrites(dealId);
  const unsavedId = useId();
  const saveRef = useRef<HTMLButtonElement>(null);
  const afterRedraw = useAfterRedraw();
  const [unsaved, setUnsaved] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const [owner, setOwner] = useState<Person & { document: string }>();
  const [replacing, setReplacing] = useState(false);
  const type = documentTypeOf(start);
  const asks = (field: Field) => fields.includes(field);
  const parts = asks("address") ? addressParts.filter((part) => !start[part]) : [];
  const shownParts = parts.includes("number") && !start.complement ? [...parts, "complement" as const] : parts;
  const shown: string[] = [...shownParts, ...fields, ...(asks("rg") ? ["rg_issuer"] : [])];
  const validate = zodResolver(buyerSchema(type, [...parts, ...fields]));
  const form = useForm<BuyerValues>({
    resolver: (values, ...rest) => {
      const visible = { ...values };
      for (const name of Object.keys(visible) as (keyof typeof visible)[]) {
        if (!shown.includes(name)) visible[name] = "";
      }
      return validate(visible, ...rest);
    },
    defaultValues: {
      document: "",
      rg: "",
      rg_issuer: start.rg_issuer ?? "",
      zip_code: "",
      street: "",
      number: "",
      complement: "",
      district: "",
      city: "",
      state: "",
    },
  });
  const { isDirty, isSubmitting } = form.formState;
  const document = useWatch({ control: form.control, name: "document" });
  const taken = owner && owner.document === document ? owner : undefined;
  const checking = reading?.isFetching ?? false;
  const busy = isSubmitting || replacing || checking;

  useLayoutEffect(() => {
    onTyping(start.id, isDirty);
    return () => onTyping(start.id, false);
  }, [isDirty, onTyping, start.id]);

  useLayoutEffect(() => onTyped(start.id, isDirty), [isDirty, onTyped, start.id]);

  useImperativeHandle(ref, () => ({
    check: () =>
      form.handleSubmit(() => {
        setUnsaved(true);
        // Outside a click the redraw comes later: who moved on meanwhile keeps the focus.
        const from = window.document.activeElement;
        afterRedraw(() => {
          if (window.document.activeElement === from) saveRef.current?.focus();
        });
      })(),
  }));

  const placeOf = useSheetPlace();
  const refused = useSheetRefused();

  async function findOwner(error: unknown) {
    if (!(error instanceof ApiError) || error.status !== 422 || error.detail?.field !== "document") return;
    const typed = form.getValues("document");
    const found = typed ? await findByDocument(typed).catch(() => undefined) : undefined;
    if (typed && found && found.id !== start.id) setOwner({ id: found.id, name: found.name, document: typed });
  }

  // The new version goes only when nothing of what is sent takes the place of something it already has.
  function stillLacks(now: Contact) {
    const isSame = now.contact_type === start.contact_type && now.rg_issuer === start.rg_issuer;
    const parts = [...addressParts, "complement" as const];
    // The parts make one address: a street typed for one city does not go with another.
    const isSameAddress = !asks("address") || parts.every((part) => (now[part] || null) === (start[part] || null));
    return isSame && isSameAddress && !(asks("document") && now.document) && !(asks("rg") && now.rg);
  }

  const doubtKey = `buyer-${start.id}`;
  const submit = () => form.handleSubmit(async (values) => {
    if (reading) return void reading.refetch();
    setFailure(undefined);
    setUnsaved(false);
    try {
      await updateContact(stillLacks(contact) ? contact : start, {
        ...(asks("document") && { document: { type, value: values.document ?? "" } }),
        ...(asks("rg") && { rg: values.rg, rg_issuer: values.rg_issuer || null }),
        ...Object.fromEntries(shownParts.map((part) => [part, values[part] || null])),
      });
    } catch (error) {
      if (error instanceof ApiError && [404, 409].includes(error.status)) dropDoubt(doubtKey);
      if (error instanceof ApiError && error.status === 404) {
        await refresh();
        toast.error("Este cadastro não está mais disponível.");
        return;
      }
      const place = placeOf();
      if (place === "shown") refused();
      if (place !== "shown" && error instanceof Error) {
        const unsure = maybeDone(error, "os dados foram salvos", "confira no negócio antes de repetir");
        if (isUnconfirmed(error)) sayDoubt(doubtKey, unsure);
        else toast.error(lateFailureText(error, staleVersion));
      }
      if (place === "closed") return;
      await findOwner(error);
      if (!showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    dropDoubt(doubtKey);
    onSaved();
  })();

  async function replace(other: Person) {
    if (busy) return;
    setReplacing(true);
    await onReplace(other);
    setReplacing(false);
  }

  const participates = taken && participantIds.includes(taken.id);
  return (
    <FormProvider {...form}>
      <form
        ref={formRef}
        noValidate
        aria-label={`Dados de ${name}`}
        className="space-y-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (!busy) void submit();
        }}
      >
        {failure && <SaveFailure error={failure} onReload={onReload} />}
        {asks("document") && (
          <TaxDocumentField
            {...nothingSaved}
            documentType={type}
            recordId={start.id}
            error={
              taken &&
              `Este ${documentLabels[type]} já está em outro cadastro: ${taken.name}.${participates ? " Esta pessoa já participa do negócio." : ""}`
            }
          />
        )}
        {taken && !participates && (
          <Button
            variant="outline"
            type="button"
            className={actionClass}
            aria-disabled={busy}
            onClick={() => void replace(taken)}
          >
            Usar {taken.name} neste negócio
          </Button>
        )}
        {asks("rg") && (
          <>
            <RgField {...nothingSaved} recordId={start.id} />
            <RgIssuerField />
          </>
        )}
        <AddressFields fields={shownParts} recordedState={start.state ?? undefined} />
        {reading && (
          <UnreadOnReturn
            query={reading}
            onRetry={() => {
              saveRef.current?.focus();
              void reading.refetch();
            }}
          />
        )}
        {unsaved && <FieldProblem id={unsavedId}>Salve os dados de {name} para fechar o negócio.</FieldProblem>}
        <Button
          ref={saveRef}
          variant="outline"
          type="submit"
          className={actionClass}
          aria-disabled={busy}
          aria-describedby={unsaved ? unsavedId : undefined}
        >
          {checking ? "Verificando…" : isSubmitting ? "Salvando…" : `Salvar dados de ${name}`}
        </Button>
      </form>
    </FormProvider>
  );
}
