"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useId, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import type { z } from "zod";
import { maybeDone, sendAgain } from "@/components/shared/failure-text";
import { FieldProblem } from "@/components/shared/field-problem";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, isUnconfirmed, useAfterSuccess, useLateFailure } from "@/components/shared/form-sheet";
import { InternationalPhoneField } from "@/components/shared/international-phone-field";
import { formatMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { findMatches, searchContacts } from "@/features/customers/shared/api/contacts";
import { seesOwners, useLinkedOwners, type SeenProperty } from "@/features/customers/shared/api/use-linked-owners";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { useStartsWithNobody } from "@/features/customers/shared/api/use-no-contacts";
import { CaptorWillFollow } from "@/features/customers/shared/components/captor-follows";
import { ContactSearch } from "@/features/customers/shared/components/contact-search";
import { sourceLabels } from "@/features/customers/shared/components/lead-sources";
import { expiredList, noPlan, titleHelp, unavailablePlan, valueNotFilled } from "@/features/customers/shared/components/development-texts";
import type { Stage } from "@/features/customers/shared/api/use-stages";
import type { ChosenPlan, FoundDevelopment } from "@/features/customers/shared/components/property-slots";
import { OwnershipField, useOwnershipStart } from "@/features/customers/shared/components/ownership-field";
import { PossibleMatches, usePossibleMatches } from "@/features/customers/shared/components/possible-matches";
import { toOwnership } from "@/features/customers/shared/schemas/ownership";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { mayBeSaved } from "@/components/shared/text-loss";
import { useCurrentUser } from "@/lib/session";
import { useRefreshDeals } from "../api/use-deals";
import { newDealSchema } from "../schemas/deal";
import { earlierDeal, useNewDeal } from "./use-new-deal";

type Customer = { id: string; name: string };
export type FixedProperty = SeenProperty & {
  id: string;
  code: string;
  title: string;
  purpose?: "sale" | "rent" | "sale_and_rent";
  sale_price_cents?: number | null;
};
// The price of an expired list is only shown: who types the value confirms it with the developer.
// `list_expired_on` is also of a deal without a plan or a price, whose value is typed from memory.
export type FixedDevelopment = FoundDevelopment &
  Pick<ChosenPlan, "is_unavailable" | "plan" | "price"> & { list_expired_on: string | null };

const intents = [
  { value: "buy", label: "Comprar" },
  { value: "sell", label: "Vender" },
];
const rentalIntents = [
  { value: "buy", label: "Alugar" },
  { value: "sell", label: "Colocar para alugar" },
];
const apiFields = { contact_id: "contact", value_cents: "value" };

export function NewDealForm({
  customer,
  rentStage,
  property,
  development,
  onCreated,
  onOpen,
  onClose,
}: {
  customer: Customer | null;
  // The deal enters here, in the rental funnel, instead of the first stage of sales.
  rentStage?: Stage;
  // The deal starts from this one, and takes its title.
  property?: FixedProperty;
  development?: FixedDevelopment;
  // `isFirst`: with the first customer of the account.
  onCreated: (deal: { id: string }, isFirst: boolean) => void;
  // Where the page stays the same after saving.
  onOpen?: (id: string) => void;
  onClose: () => void;
}) {
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(mayBeSaved("Novo negócio", "Confira em Negócios antes de repetir."));
  const afterSuccess = useAfterSuccess();
  const afterRedraw = useAfterRedraw();
  const refresh = useRefreshDeals();
  const { matches, clear, isNew } = usePossibleMatches(findMatches);
  const { create, isAnother, lostTry } = useNewDeal();
  const earlierId = useId();
  const noOwnership = useOwnershipStart();
  const { canWrite: registersProperties } = usePropertyAccess();
  const hasRentals = useCurrentUser().data?.rent_funnel_enabled;
  const mayBeForRent = registersProperties && !rentStage && !development && property?.purpose !== "sale";
  const takesTitle = Boolean(property ?? development);
  const price = development?.price?.expired_on ? undefined : (development?.price?.price_cents ?? property?.sale_price_cents);
  const nobody = useStartsWithNobody();
  const form = useForm<z.input<typeof newDealSchema>, unknown, z.output<typeof newDealSchema>>({
    resolver: zodResolver(newDealSchema),
    defaultValues: {
      contact: customer,
      registering: nobody && !customer,
      name: "",
      whatsapp: "",
      ownership: noOwnership,
      intent: "",
      source: "",
      property_title: "",
      value: price ? formatMoney(price) : "",
    },
  });
  const { control, formState, register, setValue, setFocus } = form;
  const { errors, isDirty, isSubmitting } = formState;
  const [contact, registering] = useWatch({ control, name: ["contact", "registering"] });
  const intent = useWatch({ control, name: "intent" });
  const mayBeSecond = isAnother(newDealSchema.safeParse(useWatch({ control })).data);
  const { data: owners } = useLinkedOwners(property && seesOwners(property) ? property.id : undefined);
  const buysOwn = intent === "buy" && owners?.some(({ contact_id }) => contact_id === contact?.id);

  const { getValues, resetField } = form;
  const customerId = customer?.id;
  useEffect(() => {
    if (customer && !getValues("contact") && !getValues("registering")) resetField("contact", { defaultValue: customer });
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only when the customer arrives, not after "Trocar cliente"
  }, [customerId]);

  function choose(next: { contact: Customer | null; registering: boolean }) {
    clear();
    setValue("contact", next.contact, { shouldDirty: true });
    setValue("registering", next.registering, { shouldDirty: true });
    setValue("ownership", noOwnership);
    form.clearErrors(["contact", "name", "whatsapp", "ownership"]);
  }

  const save = (choice?: Customer | "new") =>
    form.handleSubmit(async (typed) => {
      const { contact, name, whatsapp, ownership, intent, source, property_title, value } = typed;
      setFailure(undefined);
      const again = choice ? undefined : lostTry(typed);
      const chosen = typeof choice === "object" ? choice : contact;
      // Not when somebody like this was found, nor after a lost answer: there may be another deal already.
      const isFirst = nobody && !chosen && !choice && !again && !isAnother(typed);
      try {
        if (!again && !chosen && !choice && !(await isNew({ name, whatsapp }))) return;
        const deal = await create(typed, again ?? {
          ...(chosen ? { contact_id: chosen.id } : { name, whatsapp, ownership: toOwnership(ownership) }),
          intent,
          ...(rentStage && { stage_id: rentStage.id }),
          source: source || null,
          ...(property && { property_id: property.id }),
          ...(development && { development_id: development.id, floor_plan_id: development.plan?.id ?? null }),
          ...(!takesTitle && { property_title: property_title || null }),
          value_cents: parseMoney(value) ?? null,
        });
        let opensByItself = false;
        afterSuccess(() => {
          opensByItself = isFirst;
          onCreated(deal, isFirst);
        }, onClose);
        toast.success(
          "Negócio criado.",
          onOpen && !opensByItself
            ? { duration: 10_000, action: { label: "Abrir negócio", onClick: () => onOpen(deal.id) } }
            : undefined,
        );
        // After: the first deal of a property takes the button that opened this form away.
        await refresh();
      } catch (error) {
        if (error instanceof Error && isUnconfirmed(error)) {
          clear();
          void refresh();
        }
        if (!saidLate(error) && !showFieldFailure(form, error, apiFields) && error instanceof Error) setFailure(error);
      }
    });

  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (!isSubmitting) void save()();
      }}
    >
      {failure && (
        <SaveFailure
          error={failure}
          unconfirmed={maybeDone(failure, "o negócio foi criado", sendAgain("Salvar", "ele não será criado duas vezes"))}
        />
      )}
      {property && (
        <p className="text-sm">
          Imóvel
          <span className="block text-base font-semibold wrap-anywhere">{property.title}</span>
          <span className="text-muted-foreground tabular-nums">{property.code}</span>
        </p>
      )}
      {property && <CaptorWillFollow property={property} />}
      {development && (
        <div className="space-y-2 text-sm">
          <p>
            Empreendimento
            <span className="block text-base font-semibold wrap-anywhere">{development.name}</span>
            <span className="block text-muted-foreground wrap-anywhere">{development.developer_name}</span>
            <span className="block wrap-anywhere">{development.plan?.name ?? `${noPlan}. Você pode escolher depois, no negócio.`}</span>
          </p>
          {development.is_unavailable && <p>{unavailablePlan}</p>}
        </div>
      )}
      {contact && (
        <div className="space-y-2">
          <p className="text-sm">
            Cliente
            <span className="block text-base font-semibold wrap-anywhere">{contact.name}</span>
          </p>
          {errors.contact && <FieldProblem>{errors.contact.message}</FieldProblem>}
          <Button
            variant="outline"
            type="button"
            className="h-11 md:h-9"
            onClick={() => {
              choose({ contact: null, registering: false });
              afterRedraw(() => setFocus("contact"));
            }}
          >
            Trocar cliente
          </Button>
        </div>
      )}
      {property && (
        <p role="status" className="text-sm empty:sr-only">
          {contact && buysOwn && `${contact.name} é proprietário deste imóvel.`}
        </p>
      )}
      {!contact && !registering && (
        <Controller
          control={control}
          name="contact"
          render={({ field: { ref } }) => (
            <ContactSearch
              ref={ref}
              search={searchContacts}
              error={errors.contact?.message}
              onPick={({ id, name }) => {
                choose({ contact: { id, name }, registering: false });
                const next = takesTitle ? "value" : "property_title";
                afterRedraw(() => setFocus(getValues("intent") ? next : "intent"));
              }}
              onCreate={(typed) => {
                choose({ contact: null, registering: true });
                // Coming back from the search with nothing there keeps what was typed here.
                if (typed.name) setValue("name", typed.name, { shouldDirty: true });
                if (typed.whatsapp) setValue("whatsapp", typed.whatsapp, { shouldDirty: true });
                afterRedraw(() => setFocus(typed.name ? "whatsapp" : "name"));
              }}
            />
          )}
        />
      )}
      {!contact && registering && (
        <>
          <FormField label="Nome" error={errors.name?.message}>
            {(field) => <Input {...field} {...register("name", { onChange: clear })} autoComplete="off" />}
          </FormField>
          <Controller
            control={control}
            name="whatsapp"
            render={({ field: { onChange, ...field } }) => (
              <InternationalPhoneField
                {...field}
                error={errors.whatsapp?.message}
                onChange={(phone) => {
                  clear();
                  onChange(phone);
                }}
              />
            )}
          />
          <OwnershipField control={control} />
          {!nobody && (
            <Button
              variant="outline"
              type="button"
              className="h-11 md:h-9"
              onClick={() => {
                choose({ contact: null, registering: false });
                afterRedraw(() => setFocus("contact"));
              }}
            >
              Buscar cliente cadastrado
            </Button>
          )}
        </>
      )}
      <Controller
        control={control}
        name="intent"
        render={({ field: { onChange, ...field } }) => (
          <RadioField
            {...field}
            legend="O cliente quer"
            help={
              mayBeForRent
                ? hasRentals
                  ? "Para alugar, crie o negócio em Negócios, no funil Aluguel."
                  : "Para alugar, marque follow-ups no cliente e, ao fechar, registre a locação na ficha do imóvel."
                : undefined
            }
            options={rentStage ? rentalIntents : intents}
            error={errors.intent?.message}
            onValueChange={onChange}
            className="gap-0"
          />
        )}
      />
      <FormField label="Origem (opcional)" error={errors.source?.message}>
        {(field) => (
          <NativeSelect {...field} {...register("source")}>
            <NativeSelectOption value="">Não informada</NativeSelectOption>
            {Object.entries(sourceLabels)
              .filter(([source]) => source !== "site")
              .map(([source, name]) => (
                <NativeSelectOption key={source} value={source}>
                  {name}
                </NativeSelectOption>
              ))}
          </NativeSelect>
        )}
      </FormField>
      {!takesTitle && (
        <FormField label="Imóvel (opcional)" help={titleHelp(false)} error={errors.property_title?.message}>
          {(field) => <Input {...field} {...register("property_title")} autoComplete="off" />}
        </FormField>
      )}
      <FormField
        label={rentStage ? "Aluguel por mês em reais (opcional)" : "Valor em reais (opcional)"}
        help={
          (development?.price && valueNotFilled(development.price)) ||
          (development?.list_expired_on && expiredList(development.list_expired_on)) ||
          (price ? `Se ficar vazio, o negócio usa o preço ${property ? "do imóvel" : "da tabela"}.` : undefined)
        }
        error={errors.value?.message}
      >
        {(field) => <MoneyField {...field} {...register("value")} />}
      </FormField>
      <PossibleMatches
        matches={matches}
        pending={isSubmitting}
        onUse={(match) => void save(match)()}
        onCreateAnyway={() => void save("new")()}
      />
      <p id={earlierId} role="status" className="text-sm empty:sr-only">
        {mayBeSecond && earlierDeal("salvar")}
      </p>
      <FormSheetFooter dirty={isDirty} pending={isSubmitting} describedBy={mayBeSecond ? earlierId : undefined} />
    </form>
  );
}
