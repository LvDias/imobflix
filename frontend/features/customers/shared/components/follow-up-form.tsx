"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, type UseQueryResult } from "@tanstack/react-query";
import { ExternalLink } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { businessDate, formatDay, isValidDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { maybeDone, sendAgain } from "@/components/shared/failure-text";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { useLateSubmit } from "@/components/shared/late-submit";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";
import { useCurrentMember } from "../api/use-members";
import { usePropertyAccess } from "../api/use-property-access";
import { followUpSchema, unassignedSchema, unassignedVisitSchema, visitSchema } from "../schemas/follow-up";
import { isValidTime } from "../schemas/text";
import { ContactSearch } from "./contact-search";
import { hasPassedToday, isLate, type DueDate } from "./dates";
import type { DealRef } from "./deal-link";
import type { FollowUpSource } from "./follow-ups";
import { GoneAlert, isChanged, isGone } from "./is-gone";
import { LoadFailure } from "./load-failure";
import { MemberPicker } from "./member-picker";
import type { PropertySlots } from "./property-slots";
import { timeInput } from "./time-value";
import { cutPlace, placeOf, visitAction } from "./visit-text";

export type FollowUpValues = Required<DueDate> & {
  action: string;
  assignee_id: string | null;
  contact_id: string;
  deal_id: string | null;
  visit?: { property_id: string | null; note: string | null };
};
export type FollowUpStart = Partial<DueDate> & {
  action?: string;
  contact?: { id: string; name: string };
  deal?: DealRef | null;
  assignee?: { id: string; name: string } | null;
  visit?: components["schemas"]["VisitDto"] | null;
};

// Início shows only what is of the person and up to today: one of another day is out of sight until then.
function savedText(dueOn: string, isMine: boolean, isVisit: boolean) {
  if (dueOn <= businessDate()) return isVisit ? "Visita salva." : "Follow-up salvo.";
  const day = formatDay(dueOn);
  if (isVisit) return `Visita salva para ${day}.`;
  return isMine ? `Follow-up salvo. Ele aparece no Início em ${day}.` : `Follow-up salvo para ${day}.`;
}

export function FollowUpForm({
  source,
  fixed,
  start,
  keepsNobody = false,
  startsInText = true,
  PropertySearch,
  unconfirmed,
  recordId,
  onSave,
  onSaved,
  onKept,
  onGone,
  end,
}: {
  source: Pick<FollowUpSource, "searchContacts" | "openDeals">;
  fixed?: Pick<FollowUpStart, "contact" | "deal">;
  start: FollowUpStart;
  keepsNobody?: boolean;
  startsInText?: boolean;
  PropertySearch?: PropertySlots["Search"];
  // As in `useLateFailure`.
  unconfirmed?: string;
  recordId?: string;
  onSave: (values: FollowUpValues) => Promise<unknown>;
  onSaved: (said: string) => void;
  // As in `CompletionForm`.
  onKept?: () => Promise<unknown>;
  onGone?: (error: unknown) => Promise<void>;
  // After the fields.
  end?: React.ReactNode;
}) {
  const { id: currentMemberId, isPending: membersArriving } = useCurrentMember();
  // The deal already says its property.
  const { canRead: readsProperties } = usePropertyAccess();
  const { data: user } = useCurrentUser();
  const mayBeVisit = readsProperties && !fixed?.deal && !start.visit && !user?.visits_enabled;
  const isVisit = Boolean(start.visit);
  const place = placeOf(start.action ?? "");
  const text = isVisit ? place : start.action;
  const [contact, setContact] = useState(start.contact);
  const [failure, setFailure] = useState<Error>();
  const [gone, setGone] = useState<unknown>();
  const saidLate = useLateFailure(unconfirmed, { recordId });
  const form = useForm({
    resolver: zodResolver(
      isVisit ? (keepsNobody ? unassignedVisitSchema : visitSchema) : keepsNobody ? unassignedSchema : followUpSchema,
    ),
    defaultValues: {
      action: text ?? "",
      due_on: start.due_on ?? "",
      due_time: start.due_time?.slice(0, 5) ?? "",
      assignee_id: start.assignee?.id ?? "",
      contact_id: start.contact?.id ?? "",
      deal_id: start.deal?.id ?? "",
      property_id: start.visit?.property_id ?? "",
      note: start.visit?.note ?? "",
    },
  });
  const { control, formState, getValues, register, resetField, setFocus, setValue } = form;
  const { errors, isDirty, isSubmitting } = formState;
  const dueOn = useWatch({ control, name: "due_on" });
  const propertyId = useWatch({ control, name: "property_id" });
  const [pickedCode, setPickedCode] = useState<string>();
  const chooseSelf = start.assignee === undefined;
  const dueTime = useWatch({ control, name: "due_time" });
  const due = isValidDate(dueOn) && { due_on: dueOn, due_time: isValidTime(dueTime) ? dueTime : null };

  useEffect(() => {
    if (chooseSelf && currentMemberId && !getValues("assignee_id")) {
      resetField("assignee_id", { defaultValue: currentMemberId });
    }
  }, [chooseSelf, currentMemberId, getValues, resetField]);
  const contactId = contact?.id ?? "";
  const deals = useQuery({
    queryKey: ["customers", "open-deals", contactId],
    queryFn: ({ signal }) => source.openDeals(contactId, signal),
    enabled: contactId !== "" && !fixed?.deal,
  });
  const formRef = useRef<HTMLFormElement>(null);
  // After the effect above: the click that waited must find the person already chosen.
  const { waiting, wait, giveUpProps } = useLateSubmit(formRef, membersArriving || deals.isLoading);

  function chooseContact(next: { id: string; name: string } | undefined) {
    setContact(next);
    setValue("contact_id", next?.id ?? "", { shouldDirty: true, shouldValidate: next !== undefined });
    setValue("deal_id", next && next.id === start.contact?.id ? (start.deal?.id ?? "") : "", { shouldDirty: true });
  }

  const submit = form.handleSubmit(async ({ action, assignee_id, due_time, deal_id, property_id, note, ...values }) => {
    if (deals.isLoading) return wait();
    setFailure(undefined);
    setGone(undefined);
    try {
      await onSave({
        ...values,
        action: isVisit ? visitAction(action) : action,
        assignee_id: assignee_id || null,
        due_time: due_time || null,
        deal_id: deal_id || null,
        ...(isVisit && { visit: { property_id: property_id || null, note: note || null } }),
      });
    } catch (error) {
      if (onKept && error instanceof Error && (isChanged(error) || (isDirty && isGone(error)))) {
        void onKept();
        if (saidLate(error)) return;
        if (isDirty) setGone(error);
        else setFailure(error);
      } else if (onGone && isGone(error)) {
        saidLate.answered();
        await onGone(error);
      } else if (!saidLate(error) && !showFieldFailure(form, error, { property_id: "action" }) && error instanceof Error) {
        setFailure(error);
      }
      return;
    }
    saidLate.answered();
    onSaved(savedText(values.due_on, Boolean(currentMemberId) && assignee_id === currentMemberId, isVisit));
  }, (missing) => {
    if (membersArriving && Object.keys(missing).join() === "assignee_id") wait();
  });

  return (
    <form ref={formRef} noValidate className="space-y-6" onSubmit={submit} {...giveUpProps}>
      {gone !== undefined && <GoneAlert error={gone} />}
      {failure && <SaveFailure error={failure} unconfirmed={unconfirmed && maybeDone(failure, "foi salvo", sendAgain("Salvar", "não vai repetir"))} />}
      <FormField
        label={isVisit ? "Imóvel ou lugar" : "O que fazer?"}
        help={mayBeVisit ? "Em uma visita, escreva qual é o imóvel." : undefined}
        error={errors.action?.message}
      >
        {(field) => (
          <Input
            {...field}
            {...register("action", {
              // What was typed is another place.
              onChange: () => setValue("property_id", "", { shouldDirty: true }),
            })}
            autoComplete="off"
            autoFocus={startsInText}
            // The text of the follow-up before this one: typing takes its place. In the field already when the focus arrives.
            defaultValue={text}
            onFocus={({ target }) => startsInText && target.value === text && target.select()}
          />
        )}
      </FormField>
      {isVisit && readsProperties && (
        <VisitProperty
          isLinked={propertyId !== ""}
          code={propertyId === start.visit?.property_id ? start.visit?.property_code : pickedCode}
          Search={PropertySearch}
          onPick={({ id, code, title }) => {
            setPickedCode(code);
            setValue("action", cutPlace(title), { shouldDirty: true, shouldValidate: true });
            setValue("property_id", id, { shouldDirty: true, shouldValidate: true });
          }}
          onUnlink={() => setValue("property_id", "", { shouldDirty: true })}
          onDone={() => setFocus("action")}
        />
      )}
      <Controller
        control={control}
        name="due_time"
        render={({ field: time }) => (
          <Controller
            control={control}
            name="due_on"
            render={({ field: date }) => (
              <DateField
                {...date}
                label="Data"
                shortcuts
                help={
                  due && isLate(due)
                    ? `Esta data já passou. ${isVisit ? "A visita vai aparecer como atrasada." : "O follow-up vai aparecer como atrasado."}`
                    : undefined
                }
                error={errors.due_on?.message}
                time={{
                  label: isVisit ? "Horário" : "Horário (opcional)",
                  help:
                    due && hasPassedToday(due)
                      ? `Este horário já passou. ${isVisit ? "A visita" : "O follow-up"} fica em Hoje.`
                      : isVisit
                        ? undefined
                        : "Só fica atrasado no dia seguinte.",
                  error: errors.due_time?.message,
                  ref: time.ref,
                  ...timeInput(time.value, time.onChange),
                }}
              />
            )}
          />
        )}
      />
      <Controller
        control={control}
        name="assignee_id"
        render={({ field }) => (
          <MemberPicker
            ref={field.ref}
            legend="Responsável"
            nobody={keepsNobody ? "Sem responsável" : undefined}
            value={field.value}
            onChange={field.onChange}
            error={membersArriving ? undefined : errors.assignee_id?.message}
          />
        )}
      />
      <Controller
        control={control}
        name="contact_id"
        render={({ field }) => (
          <ContactChoice
            contact={contact}
            fixed={Boolean(fixed?.contact)}
            search={source.searchContacts}
            onChange={chooseContact}
            error={errors.contact_id?.message}
            inputRef={field.ref}
          />
        )}
      />
      {fixed?.deal && <FixedValue label="Negócio">{fixed.deal.property_title || "Imóvel não informado"}</FixedValue>}
      {contact && !fixed?.deal && (
        <DealSelect
          {...register("deal_id")}
          key={contact.id}
          current={contact.id === start.contact?.id ? start.deal : undefined}
          query={deals}
          error={errors.deal_id?.message}
        />
      )}
      {isVisit && (
        <FormField label="Observação (opcional)" help="Por exemplo: pegar a chave na portaria." error={errors.note?.message}>
          {(field) => <Textarea {...field} {...register("note")} />}
        </FormField>
      )}
      {end}
      <FormSheetFooter dirty={isDirty} pending={isSubmitting || waiting} />
    </form>
  );
}

function VisitProperty({
  isLinked,
  code,
  Search,
  onPick,
  onUnlink,
  onDone,
}: {
  isLinked: boolean;
  // Not there when the property was removed or this person does not see it.
  code: string | null | undefined;
  Search?: PropertySlots["Search"];
  onPick: (property: { id: string; code: string; title: string }) => void;
  onUnlink: () => void;
  // The button that was used goes away: the focus goes to the place.
  onDone: () => void;
}) {
  const [isSearching, setIsSearching] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (isSearching) searchRef.current?.focus();
  }, [isSearching]);
  if (isLinked) {
    return (
      <div className="flex flex-wrap items-center gap-2 text-sm">
        <p>{code ? `Imóvel cadastrado: ${code}` : "O imóvel ligado não está mais disponível."}</p>
        <Button
          variant="outline"
          type="button"
          className="h-11 md:h-9"
          onClick={() => {
            onUnlink();
            onDone();
          }}
        >
          Tirar o vínculo
        </Button>
      </div>
    );
  }
  if (!Search) return null;
  if (!isSearching) {
    return (
      <Button variant="outline" type="button" className="h-11 md:h-9" onClick={() => setIsSearching(true)}>
        Escolher um imóvel cadastrado
      </Button>
    );
  }
  return (
    <Search
      ref={searchRef}
      takesRent
      onPick={(property) => {
        setIsSearching(false);
        onPick(property);
        onDone();
      }}
    />
  );
}

function FixedValue({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="space-y-1">
      <p className="text-sm font-semibold">{label}</p>
      <p className="wrap-anywhere">{children}</p>
    </div>
  );
}

function ContactChoice({
  contact,
  fixed,
  search,
  onChange,
  error,
  inputRef,
}: {
  contact: { id: string; name: string } | undefined;
  fixed: boolean;
  search: FollowUpSource["searchContacts"];
  onChange: (contact: { id: string; name: string } | undefined) => void;
  error?: string;
  inputRef: React.Ref<HTMLInputElement>;
}) {
  const { data: user } = useCurrentUser();
  const canRegister = Boolean(user?.workspace?.permissions.includes("customer:write"));
  const groupRef = useRef<HTMLDivElement>(null);
  const afterRedraw = useAfterRedraw();
  const focusControl = () =>
    afterRedraw(() => groupRef.current?.querySelector<HTMLElement>("input, button")?.focus());
  if (contact && fixed) return <FixedValue label="Cliente">{contact.name}</FixedValue>;
  return (
    <div ref={groupRef} role="group" aria-label="Cliente">
      {contact ? (
        <div className="flex items-end justify-between gap-2 large-text:flex-wrap">
          <FixedValue label="Cliente">{contact.name}</FixedValue>
          <Button
            variant="outline"
            type="button"
            className="h-11 md:h-9"
            onClick={() => {
              onChange(undefined);
              focusControl();
            }}
          >
            Trocar{" "}<span className="sr-only">cliente: {contact.name}</span>
          </Button>
        </div>
      ) : (
        <ContactSearch
          ref={inputRef}
          search={search}
          error={error}
          whenNobody={
            canRegister && (
              <p className="text-sm">
                <a
                  href="/clientes?novo=1"
                  target="_blank"
                  rel="noopener"
                  className="inline-flex min-h-11 items-center gap-1 text-primary underline"
                >
                  Cadastre em Clientes antes.{" "}
                  <span className="sr-only">(abre em nova aba)</span>
                  <ExternalLink className="size-3.5 shrink-0" aria-hidden />
                </a>
              </p>
            )
          }
          onPick={(picked) => {
            onChange(picked);
            focusControl();
          }}
        />
      )}
    </div>
  );
}

function DealSelect({
  current,
  query,
  error,
  ...props
}: Omit<React.ComponentProps<"select">, "size"> & {
  current: DealRef | null | undefined;
  query: UseQueryResult<DealRef[]>;
  error?: string;
}) {
  const deals = [...(query.data ?? [])];
  if (current && !deals.some(({ id }) => id === current.id)) deals.unshift(current);
  return (
    <div className="space-y-2">
      <FormField label="Negócio (opcional)" error={error}>
        {(control) => (
          <NativeSelect {...control} {...props} aria-busy={query.isPending}>
            <NativeSelectOption value="">{query.isPending ? "Carregando…" : "Nenhum"}</NativeSelectOption>
            {deals.map(({ id, property_title }) => (
              <NativeSelectOption key={id} value={id}>
                {property_title || "Imóvel não informado"}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
      {query.isLoadingError && (
        <LoadFailure retrying={query.isFetching} onRetry={() => void query.refetch()}>
          Não foi possível carregar os negócios.
        </LoadFailure>
      )}
    </div>
  );
}
