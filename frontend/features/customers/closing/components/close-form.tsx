"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useCallback, useContext, useId, useLayoutEffect, useRef, useState } from "react";
import { useRouter } from "next/navigation";
import { useQueryClient } from "@tanstack/react-query";
import { Controller, FormProvider, useForm } from "react-hook-form";
import { toast } from "sonner";
import { businessDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, SheetPage, useSheetPlace, useSheetRefused } from "@/components/shared/form-sheet";
import { parseMoney } from "@/components/shared/money";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Input } from "@/components/ui/input";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { afterSending, sayParticipantChanged, useLostParticipants } from "@/features/customers/shared/api/use-lost-participants";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { useRefusal } from "@/components/shared/use-refused-record";
import { confirmsLeaving, isLeavingRefusal, leavingKey, LeavingWarning, takesData, useLeavingChanges } from "@/features/customers/shared/components/hold";
import { capitalized, deliveredText, propertyLeavesText, whoLeaves } from "@/features/customers/shared/components/hold-texts";
import { developmentPath, priceOfToday, titleHelp } from "@/features/customers/shared/components/development-texts";
import { isRental } from "@/features/customers/shared/components/history-text";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { closingForbidden } from "@/features/customers/shared/components/stage-rules";
import { ValueAndFee } from "@/features/customers/shared/components/value-and-fee";
import { calculatedFee, toFeeBody, toFeeValues } from "@/features/customers/shared/schemas/fee";
import { useCurrentUser } from "@/lib/session";
import { useClosingWrites, useDealToEnd, type Deal, type Missing, type Parties } from "../api/use-closing";
import { useReadOnReturn } from "../api/use-read-on-return";
import { useRefusedDeal } from "../api/use-refused-deal";
import { closingSchema, rentedSchema, requiredToClose, type ClosingValues } from "../schemas/closing";
import { AuthorizationFee } from "./authorization-fee";
import type { EndingFormProps } from "./ending-sheet";
import { OwnerNotice } from "./owner-notice";
import { MissingToClose, type MissingHandle } from "./missing-to-close";
import { UnitNotice } from "./unit-notice";
import { ChangedOnReturn, changedOnReturn, changedUnderTyping, UnreadOnReturn } from "./unread-on-return";
import { changedElsewhere, hasEnded, useEnding } from "./use-ending";

const nothing: Missing = { deal: [], contacts: [] };

const countPeople = ({ contacts, deal }: Missing) =>
  contacts.reduce((total, { fields }) => total + fields.length, deal.includes("buyer") ? 1 : 0);

function withTyped(
  loaded: Deal,
  closedOn: string,
  typed: ClosingValues,
  dirty: Partial<Record<keyof ClosingValues, boolean>>,
) {
  const saved: ClosingValues = {
    ...toFeeValues(loaded.value_cents, loaded.fee),
    property_title: loaded.property_title ?? "",
    closed_on: closedOn,
  };
  const shown = { ...saved };
  if (dirty.property_title) shown.property_title = typed.property_title;
  if (dirty.closed_on) shown.closed_on = typed.closed_on;
  if (dirty.value) shown.value = typed.value;
  const feeTyped = dirty.fee_amount_cents || dirty.fee_percentage;
  if (feeTyped) {
    shown.fee_typed = typed.fee_typed;
    shown.fee_amount_cents = typed.fee_amount_cents;
    shown.fee_percentage = typed.fee_percentage;
  }
  if (feeTyped || dirty.value) {
    shown[shown.fee_typed === "percentage" ? "fee_amount_cents" : "fee_percentage"] = calculatedFee(shown);
  }
  return { saved, shown };
}

// Closing never takes the deal, only the customers and a property.
const withoutTheDeal = ({ hold, ...deal }: Deal) =>
  hold && takesData(hold) ? { ...deal, hold: { ...hold, deal_leaves: false } } : undefined;

export function CloseForm({ deal, onFinished, onReload, onUnsure }: EndingFormProps) {
  const rental = isRental(deal);
  const ended = rental ? "marcado como alugado" : "fechado";
  const formId = useId();
  const router = useRouter();
  const client = useQueryClient();
  const { data: user } = useCurrentUser();
  const { canRead, canReadDevelopments } = usePropertyAccess();
  const query = useDealToEnd(deal.id);
  const loaded = query.data;
  const isRefused = Boolean(useRefusal(deal.id, query));
  const page = useContext(SheetPage);
  useLostParticipants(loaded, query.dataUpdatedAt, () => {
    afterSending(page, (loss) => {
      sayParticipantChanged(deal.id, loss);
      onFinished();
    });
  });
  const version = useRef<number>(undefined);
  const missingRef = useRef<MissingHandle>(null);
  useRefusedDeal(deal.id, isRefused, onFinished, () => missingRef.current?.takeTyped() ?? false);
  const afterRedraw = useAfterRedraw();
  const [lacking, setLacking] = useState<{ fields?: number; turn: number }>({ turn: 0 });
  const [changing, setChanging] = useState(false);
  const [typingPeople, setTypingPeople] = useState(false);
  const [unread, setUnread] = useState(false);
  const held = loaded && withoutTheDeal(loaded);
  const leaving = held?.hold.customer_leaves ? whoLeaves(held) : undefined;
  const { changeParties, close, closedBefore, keepMissing, missing, refresh } = useClosingWrites(deal.id);
  const [before] = useState(closedBefore);
  const rootRef = useRef<HTMLDivElement>(null);
  const placeOf = useSheetPlace();
  const refused = useSheetRefused();
  const { failure, unconfirmed, attempt, finish, isFinished } = useEnding({
    dealId: deal.id,
    forbidden: closingForbidden,
    undone: `O negócio não foi ${ended}`,
    rootRef,
    onFinished,
    onUnsure,
  });
  const form = useForm<ClosingValues>({
    resolver: rental ? zodResolver(rentedSchema) : zodResolver(closingSchema),
    defaultValues: {
      ...toFeeValues(deal.value_cents, undefined),
      property_title: deal.property_title ?? "",
      closed_on: before ?? businessDate(),
    },
  });
  const { control, formState, getValues, register, reset, setError, setFocus, setValue } = form;
  const { dirtyFields, errors, isDirty, isSubmitting } = formState;
  const isSending = isSubmitting || isFinished;
  const { forget, say, shown: leavingChanges } = useLeavingChanges(loaded && leavingKey(held?.hold), isSending);

  const startFrom = useCallback(
    (deal: Deal, keepErrors = false) => {
      version.current = deal.version;
      const { saved, shown } = withTyped(deal, before ?? businessDate(), getValues(), dirtyFields);
      reset(saved, { keepErrors });
      for (const name of Object.keys(saved) as (keyof ClosingValues)[]) {
        if (shown[name] !== saved[name]) setValue(name, shown[name], { shouldDirty: true });
      }
    },
    [before, dirtyFields, getValues, reset, setValue],
  );
  // Before the screen is painted: what is typed right after it, and not known here yet, would go back to the saved value.
  useLayoutEffect(() => {
    if (loaded && version.current === undefined) startFrom(loaded);
  }, [loaded, startFrom]);

  const { isFresh, change } = useReadOnReturn(loaded, query.dataUpdatedAt, isSending, (now, before, isAfterSending) => {
    if (version.current === undefined) return;
    if (hasEnded(now)) return void onReload();
    const hasNewVersion = now.version !== version.current;
    if (hasNewVersion) startFrom(now, isAfterSending);
    // When what leaves changed too, its own warning takes the focus.
    const takesFocus = leavingKey(withoutTheDeal(now)?.hold) === leavingKey(withoutTheDeal(before)?.hold);
    if (hasNewVersion) return { text: changedUnderTyping, takesFocus };
    const isAsked = now.erasure_request_ids.some((request) => !before.erasure_request_ids.includes(request));
    if (isAsked) return { text: changedOnReturn, takesFocus };
  });

  const lackingCount = lacking.fields === undefined ? 0 : lacking.fields + countPeople(loaded?.missing ?? nothing);
  const sayLacking = (fields?: number) => setLacking(({ turn }) => ({ fields, turn: turn + 1 }));

  function showMissing(answer: Missing) {
    keepMissing(answer);
    const place = placeOf();
    if (place === "shown") refused();
    if (place !== "shown") toast.error("O negócio não foi fechado: faltam dados.");
    if (place === "closed") return;
    const fields: { name: keyof ClosingValues; message: string }[] = [];
    if (answer.deal.includes("property_title")) {
      fields.push({ name: "property_title", message: requiredToClose.property_title });
    }
    if (answer.deal.includes("value_cents")) fields.push({ name: "value", message: requiredToClose.value });
    if (answer.deal.includes("fee")) {
      fields.push({ name: `fee_${getValues("fee_typed")}`, message: requiredToClose.fee });
    }
    if (answer.deal.includes("closed_on")) fields.push({ name: "closed_on", message: requiredToClose.closed_on });
    for (const { name, message } of fields) setError(name, { message });
    sayLacking(fields.length);
    const [first] = fields;
    if (first) setFocus(first.name);
    else afterRedraw(() => missingRef.current?.focusFirst());
  }

  function finishClosing(values: ClosingValues) {
    const fee = parseMoney(values.fee_typed === "percentage" ? calculatedFee(values) : values.fee_amount_cents) ?? 0;
    const closed = held ? deliveredText(`Negócio ${ended}`, held) : `Negócio ${ended}.`;
    if (rental) return finish(closed, { hold: held?.hold });
    // It may be the one that leaves: the API does not say which.
    const opens = canRead && !held?.hold.property_leaves && loaded?.linked_property?.is_removed === false;
    const property = opens ? loaded.linked_property : undefined;
    const development = loaded?.linked_development?.is_removed === false ? loaded.linked_development : undefined;
    const propertyPath = property ? `/imoveis/${property.id}` : development && developmentPath(development.id);
    const seeProperty = propertyPath && {
      label: property ? "Ver imóvel" : "Ver empreendimento",
      onClick: () => router.push(propertyPath),
    };
    const classNames = { actionButton: "h-11! md:h-9!", cancelButton: "h-11! md:h-9!" };
    if (fee === 0 || !user?.workspace?.permissions.includes("finance:manage")) {
      return finish(closed, {
        hold: held?.hold,
        ...(seeProperty && {
          link: { label: seeProperty.label, href: propertyPath },
          duration: 10_000,
          action: seeProperty,
          classNames,
        }),
      });
    }
    return finish(`${closed} A comissão vai para o Financeiro, em Comissões, para você revisar.`, {
      hold: held?.hold,
      // The notice of the new page takes one link: the property stays within reach on the page of the deal.
      link: { label: "Ver comissões", href: "/financeiro/comissoes" },
      duration: 10_000,
      action: {
        label: "Ver comissões",
        onClick: () => {
          void client.invalidateQueries({ queryKey: ["finance"] });
          router.push("/financeiro/comissoes");
        },
      },
      ...(seeProperty && { cancel: seeProperty }),
      // Two buttons beside the text would leave it a few letters wide on a phone: they go below it.
      classNames: {
        actionButton: `${classNames.actionButton} ${seeProperty ? "ml-0!" : ""}`,
        cancelButton: classNames.cancelButton,
        ...(seeProperty && { toast: "flex-wrap!", content: "grow basis-[calc(100%-2rem)]!" }),
      },
    });
  }

  const submit = () => form.handleSubmit(
    async (values) => {
      sayLacking();
      if (loaded && !isFresh) return void query.refetch();
      if (!loaded || version.current === undefined) {
        missingRef.current?.focusFirst();
        return;
      }
      if (countPeople(loaded.missing ?? nothing) > 0) {
        sayLacking(0);
        missingRef.current?.focusFirst();
        return;
      }
      const body = {
        version: version.current,
        ...(!rental && {
          property_title: values.property_title,
          sale_value_cents: parseMoney(values.value),
          fee: toFeeBody(values),
        }),
        closed_on: values.closed_on,
        // Only what the page warned about: another request asks its own question.
        erasure_request_ids: loaded.erasure_request_ids,
        ...confirmsLeaving(held?.hold),
      };
      forget();
      let isLeavingRefused = false;
      const answer = await attempt(
        () => close(body),
        (error) => {
          isLeavingRefused = isLeavingRefusal(error);
          const names = { sale_value_cents: "value", value_cents: "value", fee: `fee_${values.fee_typed}` };
          return isLeavingRefused || showFieldFailure(form, error, names);
        },
        held?.hold,
        `o negócio foi ${ended}`,
      );
      if (isLeavingRefused) {
        const { isSuccess } = await query.refetch();
        setUnread(!isSuccess);
        if (isSuccess) say();
      }
      if (answer?.missing) showMissing(answer.missing);
      else if (answer) await finishClosing(values);
    },
    (invalid) => sayLacking(Object.keys(invalid).length),
  )();

  async function onParties(parties: Parties) {
    const sent = version.current;
    if (sent === undefined) return false;
    setChanging(true);
    try {
      const saved = await attempt(() => changeParties(sent, parties));
      if (!saved) return false;
      version.current = saved.version;
      sayLacking();
      await refresh();
      return true;
    } finally {
      setChanging(false);
    }
  }

  const focusConfirm = () => document.querySelector<HTMLElement>(`button[form="${formId}"]`)?.focus();
  // What the page knows about who is missing is out of date until the changed deal is read again.
  const checking = changing || (!loaded && !query.isError) || (!isFresh && query.isFetching);
  return (
    <div ref={rootRef} className="space-y-6">
      {failure && <SaveFailure error={failure} staleText={changedElsewhere} unconfirmed={unconfirmed} onReload={onReload} />}
      <ChangedOnReturn change={change} />
      {lackingCount > 0 && (
        <div key={lacking.turn} data-slot="save-failure" tabIndex={-1}>
          <FormAlert>
            {lackingCount === 1 ? "Falta 1 item para fechar." : `Faltam ${lackingCount} itens para fechar.`}
          </FormAlert>
        </div>
      )}
      <FormProvider {...form}>
        <form
          id={formId}
          noValidate
          aria-label="Dados do fechamento"
          className="space-y-6"
          onSubmit={(event) => {
            event.preventDefault();
            if (!isSubmitting && !checking) void submit();
          }}
        >
          {!rental && (
            <>
              <FormField
                label="Título do imóvel"
                help={titleHelp(Boolean(loaded?.linked_development))}
                error={errors.property_title?.message}
              >
                {(field) => <Input {...field} {...register("property_title")} autoComplete="off" />}
              </FormField>
              <ValueAndFee
                label="Valor de venda em reais"
                withFee
                valueHelp={canReadDevelopments && loaded && priceOfToday(loaded)}
                feeHelp="Use o que foi combinado. Se não houver honorários, informe zero."
              />
              {loaded && <AuthorizationFee deal={loaded} />}
            </>
          )}
          <Controller
            control={control}
            name="closed_on"
            render={({ field }) => (
              <DateField
                {...field}
                label={rental ? "Alugado em" : "Data de fechamento"}
                max={businessDate()}
                help={before && "Esta data veio do fechamento anterior. Troque se mudou."}
                error={errors.closed_on?.message}
              />
            )}
          />
        </form>
      </FormProvider>
      <MissingToClose
        ref={missingRef}
        deal={loaded}
        failed={query.isError && !isRefused && (!loaded || isFresh)}
        retrying={query.isFetching}
        onRetry={() => query.refetch()}
        readMissing={missing}
        onParties={onParties}
        onSaved={() => sayLacking()}
        onTyping={setTypingPeople}
        focusConfirm={focusConfirm}
      />
      <div id={`${formId}-erasure`} role="status" className="empty:sr-only">
        {loaded && loaded.erasure_request_ids.length > 0 && (
          <Alert role="presentation">
            <TriangleAlert className="text-warning!" aria-hidden />
            <AlertDescription className="text-foreground">
              <p>
                {/* By the account, not by who reads Imóveis: closing keeps the data of the owner for everybody, also with
                    Imóveis turned off again, when all that is known of the property is that it cannot be opened. */}
                <strong className="font-semibold">
                  Há um pedido para apagar os dados de quem participa deste negócio
                  {(user?.properties_enabled || loaded.linked_property || loaded.is_link_unavailable) &&
                    " ou é proprietário do imóvel"}.
                </strong>{" "}
                {rental ? "Marcar como alugado" : "Fechar este negócio"} guarda os dados por 5 anos.
              </p>
              <a
                href="/clientes/apagamentos"
                target="_blank"
                rel="noopener"
                className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
              >
                Ver pedidos <span className="sr-only">(abre em nova aba)</span>
              </a>
            </AlertDescription>
          </Alert>
        )}
      </div>
      {loaded && <UnitNotice deal={loaded} />}
      {loaded && canRead && <OwnerNotice deal={loaded} onParties={onParties} onIncluded={() => afterRedraw(focusConfirm)} />}
      {unread && (
        <LoadFailure
          retrying={query.isFetching}
          onRetry={async () => {
            const { isSuccess } = await query.refetch();
            setUnread(!isSuccess);
            if (isSuccess) say();
          }}
        >
          Não foi possível ver o que sai da imobiliária.
        </LoadFailure>
      )}
      <LeavingWarning id={`${formId}-leaving`} shown={leavingChanges}>
        {held && (
          <>
            O negócio {ended} fica na imobiliária.{" "}
            <strong className="font-semibold">
              {leaving &&
                `${capitalized(leaving.names)} ${leaving.many ? "saem e são entregues" : "sai e é entregue"} ${leaving.to}. `}
              {held.hold.property_leaves && propertyLeavesText}
            </strong>{" "}
            {leaving && "Os dados que o fechamento exige continuam no negócio."}
          </>
        )}
      </LeavingWarning>
      {loaded && !isFresh && (
        <UnreadOnReturn
          query={query}
          onRetry={() => {
            focusConfirm();
            void query.refetch();
          }}
        />
      )}
      {rental && (
        <p className="text-sm">
          Isto só marca o negócio. A locação não é registrada na ficha do imóvel, e nenhuma comissão vai para o Financeiro.
        </p>
      )}
      <p className="text-sm text-muted-foreground">
        O valor, os honorários e os participantes ficam bloqueados. Dá para reabrir depois, informando o motivo.
        {leaving && (leaving.many ? " Os clientes não voltam." : " O cliente não volta.")}
        {held?.hold.property_leaves && " O imóvel não volta."}
      </p>
      <FormSheetFooter
        form={formId}
        describedBy={held ? `${formId}-leaving ${formId}-erasure` : `${formId}-erasure`}
        dirty={isDirty || typingPeople}
        pending={isSending || checking}
        isChecking={checking && !isSending}
        pendingLabel={checking ? "Verificando…" : "Fechando…"}
      >
        {rental ? "Marcar como alugado" : "Fechar negócio"}
      </FormSheetFooter>
    </div>
  );
}
