"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import Link from "next/link";
import { useEffect, useId, useRef, useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { z } from "zod";
import { ErrorState } from "@/components/shared/error-state";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, isUnconfirmed } from "@/components/shared/form-sheet";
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
import { leftTheAgency, useTellsOfFormerOwners, WhatHappensToProperties } from "@/features/customers/shared/components/what-happens-to-properties";
import { ApiError } from "@/lib/api/client";
import { anonymizeContact, askAgencyToErase, type AnonymizationPreview, type ArrivedFrom, type Retention } from "../api/use-privacy";
import { customers, useFinalWrite, type CustomerList } from "./use-final-write";
import { useFreshOnReturn } from "./use-fresh-on-return";
import { WhatIsErased } from "./what-is-erased";

const otherName = "O nome não confere.";
const schema = z.object({ name: z.string().trim().min(1, otherName), tells_agency: z.boolean() });

// Nothing is erased here unless the request that the person ticked was sent.
async function tellAgencies(arrivedFrom: ArrivedFrom[]) {
  const results = await Promise.allSettled(arrivedFrom.map(askAgencyToErase));
  const failures = results.filter((result) => result.status === "rejected");
  if (failures.length === 0) return;
  const text = whyUntold(failures[0]!.reason);
  return failures.length < results.length ? `${text} Uma das imobiliárias já recebeu o pedido.` : text;
}

function whyUntold(error: unknown) {
  if (!(error instanceof Error)) throw error;
  const status = error instanceof ApiError ? error.status : undefined;
  if (isUnconfirmed(error)) {
    return "Não deu para confirmar se o pedido chegou à imobiliária. Nada foi anonimizado aqui. Pode tentar de novo: o pedido não se repete.";
  }
  if (status === 409) {
    return "A imobiliária já tem um pedido para apagar este cliente. Para continuar, desmarque a caixa.";
  }
  const reason = status === 404 ? "Veja a página da sua saída." : failureText(error);
  const isBusy = status === 429 || status === 503;
  const next = isBusy ? "Tente de novo ou desmarque a caixa." : "Para continuar, desmarque a caixa.";
  return `Não foi possível enviar o pedido à imobiliária, e nada foi anonimizado. ${reason} ${next}`;
}

// As `customers.search_key` compares it: no request goes to the agency for a name that the API would refuse.
const nameKey = (name: string) =>
  name
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/\s+/g, " ")
    .trim();

const wasTold = "O pedido à imobiliária já foi enviado.";
const nothingErased = "Os dados daqui ainda não foram apagados.";

const changed = "O que será apagado mudou, e nada foi apagado ainda. Confira a lista e digite o nome de novo.";
const unread =
  "O que será apagado mudou, e nada foi apagado ainda. Não foi possível carregar a lista nova: digite o nome e tente de novo.";
const isMissing = (error: unknown) => error instanceof ApiError && error.status === 404;

function retentionText({ closed_on, allowed_on, as_owner, of_rental }: Retention) {
  if (of_rental) {
    return `Esta pessoa estava em uma locação encerrada em ${formatDay(closed_on)}. Os dados que provam o contrato ficam guardados até ${formatDay(allowed_on)}.`;
  }
  const reason = as_owner
    ? "Esta pessoa era proprietária do imóvel de um negócio fechado em"
    : "Este cliente participou de um negócio fechado em";
  return `${reason} ${formatDay(closed_on)}. Precisamos guardar estes dados até ${formatDay(allowed_on)}.`;
}

type Props = { contact: Person; list?: CustomerList; onExport?: () => void; onAsk?: () => void };
type FormProps = Props & { busyRef: React.RefObject<boolean>; isTold: boolean; onTold: () => void };

export function AnonymizeSheet({ sheet, ...props }: Props & { sheet: SheetControl["sheet"] }) {
  const busyRef = useRef(false);
  const opening = useFreshOnReturn(busyRef);
  // Out of the form, which starts again when the person leaves the page: the request was sent all the same.
  const [toldAbout, setToldAbout] = useState<string>();
  const { id } = props.contact;
  return (
    <FormSheet
      title={`Anonimizar ${props.contact.name}`}
      startsAtTitle
      {...sheet}
      onOpenChange={(open) => {
        if (!busyRef.current) sheet.onOpenChange(open);
      }}
    >
      <Anonymization key={opening} {...props} busyRef={busyRef} isTold={toldAbout === id} onTold={() => setToldAbout(id)} />
    </FormSheet>
  );
}

function Notice({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="space-y-4 text-sm">
      <h3 ref={focusOnMount} tabIndex={-1} className="text-base font-semibold">
        {title}
      </h3>
      <div className="space-y-4">{children}</div>
      <SheetClose asChild>
        <Button className="h-11 md:h-9">Entendi</Button>
      </SheetClose>
    </div>
  );
}

function Anonymization({ contact, list = customers, onExport, onAsk, busyRef, isTold, onTold }: FormProps) {
  const query = useAnonymizationPreview(contact.id);
  const [retention, setRetention] = useState<string>();

  if (retention) return <Notice title="Ainda não é possível anonimizar">{retention}</Notice>;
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
  const { rentals, kept_until, waits_for_rental } = query.data;
  if (rentals.length > 0 || kept_until || waits_for_rental) {
    return (
      <Notice title="Ainda não é possível anonimizar">
        <HoldingRentals preview={query.data} isRemoved={list !== customers} />
      </Notice>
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
      isTold={isTold}
      onTold={onTold}
    />
  );
}

const whileItLasts = "Os dados dela só podem ser apagados depois que a locação acabar.";

type HoldingRental = AnonymizationPreview["rentals"][number];

// Without the area there is no rental to end: it says only until when the person is held.
function holdingText(rental: HoldingRental, canRead: boolean) {
  const { allowed_on, ended_on, ends_on, has_end_passed, has_left } = rental;
  const code = has_left ? `${rental.code} (${leftTheAgency})` : rental.code;
  const canEnd = canRead && !has_left;
  if (ended_on) {
    const kept = allowed_on ? ` Os dados que provam o contrato ficam guardados até ${formatDay(allowed_on)}.` : "";
    return `Esta pessoa estava na locação do imóvel ${code}, encerrada em ${formatDay(ended_on)}.${kept}`;
  }
  if (has_end_passed && ends_on) {
    const term = `O prazo da locação do imóvel ${code} terminou em ${formatDay(ends_on)}`;
    return canEnd
      ? `${term}. Diga antes se ela foi renovada, segue sem prazo ou acabou.`
      : `${term}, e não há registro de que ela acabou. ${whileItLasts}`;
  }
  return `Esta pessoa está na locação em vigor do imóvel ${code}. ${canEnd ? "Encerre a locação antes." : whileItLasts}`;
}

// Never the other parties of the rental.
function HoldingRentals({
  preview: { rentals, kept_until, waits_for_rental },
  isRemoved,
}: {
  preview: AnonymizationPreview;
  isRemoved: boolean;
}) {
  const { canRead } = usePropertyAccess();
  return (
    <>
      {/* Of a property that is not in this account yet: it has no code to say. */}
      {waits_for_rental && (
        <p>
          Esta pessoa está na locação em vigor de um imóvel que ainda não chegou a esta conta. Os dados dela só podem ser
          apagados depois que a locação acabar.
        </p>
      )}
      {!waits_for_rental && kept_until && (
        <p>
          Esta pessoa estava numa locação encerrada de um imóvel que ainda não chegou a esta conta. Os dados dela só podem
          ser apagados a partir de {formatDay(kept_until)}.
        </p>
      )}
      <ul className="space-y-4 empty:hidden">
        {rentals.map((rental) => (
          <li key={`${rental.property_id} ${rental.ended_on}`} className="space-y-1">
            <p>{holdingText(rental, canRead)}</p>
            {canRead && !rental.ended_on && !rental.is_property_removed && !rental.has_left && (
              <Link
                href={`/imoveis/${rental.property_id}`}
                className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
              >
                Ver imóvel{" "}<span className="sr-only">{rental.code}</span>
              </Link>
            )}
          </li>
        ))}
      </ul>
      {!isRemoved && <p>E-mail, endereço, anotações e etiquetas já podem ser apagados na ficha.</p>}
    </>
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
  isTold,
  onTold,
}: FormProps & {
  list: CustomerList;
  preview: AnonymizationPreview;
  onRetained: (text: string) => void;
  onReread: () => Promise<AnonymizationPreview | undefined>;
}) {
  const id = useId();
  const { pending, run } = useFinalWrite("Anonimizar", busyRef, list);
  // What the person read. A later read only takes its place together with the notice that it changed.
  const [preview, setPreview] = useState(opened);
  const [change, setChange] = useState<string>();
  const [failure, setFailure] = useState<Error>();
  const [untold, setUntold] = useState<string>();
  const form = useForm({ resolver: zodResolver(schema), defaultValues: { name: "", tells_agency: false } });
  const { errors, isDirty } = form.formState;
  // The agencies this customer came from. Empty for any other customer.
  const arrivedFrom = preview.arrived_from;
  const erasesProperties = preview.properties.some(({ has_other_owners }) => !has_other_owners);
  const hasAuthorizations = preview.erased_property_authorizations.length + preview.kept_property_authorizations.length > 0;
  const keepsFiles = preview.kept_property_files.length + preview.kept_property_photos.length > 0;
  const tellsOfFormerOwners = useTellsOfFormerOwners(preview);
  const fieldRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (errors.name) fieldRef.current?.scrollIntoView({ block: "nearest" });
  }, [errors.name]);

  const submit = form.handleSubmit(({ name, tells_agency }) => {
    setFailure(undefined);
    setUntold(undefined);
    const tells = tells_agency && !isTold;
    let wasSent = isTold;
    if (tells && nameKey(name) !== nameKey(contact.name)) {
      form.setError("name", { message: otherName }, { shouldFocus: true });
      return;
    }
    setChange(undefined);
    return run(
      { id: contact.id, reason: "anonymized" },
      async () => {
        if (tells) {
          const failed = await tellAgencies(arrivedFrom);
          if (failed) return { text: failed, show: () => setUntold(failed) };
          wasSent = true;
          onTold();
          // The box leaves the screen, and what is not there cannot make the sheet ask before closing.
          form.resetField("tells_agency");
        }
        const { retention } = await anonymizeContact(contact.id, name, preview);
        if (retention) {
          const text = [retentionText(retention), wasSent && `${wasTold} ${nothingErased}`].filter(Boolean).join(" ");
          return { text, show: () => onRetained(text) };
        }
        return { path: list.path, notice: "Dados apagados." };
      },
      async (error) => {
        if (error instanceof ApiError && error.status === 409 && error.detail?.code === "conflict") {
          const fresh = await onReread();
          if (fresh) setPreview(fresh);
          form.resetField("name");
          setChange(fresh ? changed : unread);
          return;
        }
        if (!showFieldFailure(form, error)) setFailure(error);
      },
      () => (wasSent ? wasTold : undefined),
    );
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {change && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{isTold ? `${wasTold} ${change}` : change}</FormAlert>
        </div>
      )}
      {failure && (
        <SaveFailure error={failure}>
          {isTold && (
            // Without an answer, the data may have been erased.
            <p>
              {wasTold} {!isUnconfirmed(failure) && nothingErased}
            </p>
          )}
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
      {isTold && !failure && !change && <p className="text-sm">{wasTold}</p>}
      {arrivedFrom.length > 0 && !isTold && (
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
              aria-describedby={[control["aria-describedby"], id, erasesProperties && `${id}-properties`, preview.erases_waiting_files && `${id}-properties-waiting`, hasAuthorizations && `${id}-properties-authorizations`, preview.erased_rental_files.length > 0 && `${id}-properties-rentals`, preview.rentals_with_money?.length && `${id}-properties-money`, preview.leaving_units.length > 0 && `${id}-properties-units`, keepsFiles && `${id}-properties-files`, tellsOfFormerOwners && `${id}-properties-former`, `${id}-again`].filter(Boolean).join(" ")}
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
