"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { Controller, useForm, useFormContext, useFormState, useWatch, FormProvider } from "react-hook-form";
import { CheckboxList } from "@/components/shared/checkbox-list";
import { DateField } from "@/components/shared/date-field";
import { FieldProblem } from "@/components/shared/field-problem";
import { FormField } from "@/components/shared/form-field";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import { useActionId } from "@/components/shared/use-action-id";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { useHasRentalMonths, useMonthControl } from "../api/use-rental-months";
import { useRentalWrites, type Rental, type RentalProperty } from "../api/use-rentals";
import type { PropertyOwners } from "../api/use-property";
import { hasGuarantee, hasTerm, newRental, rentalSchema, savedRental, toRentalTerms, type RentalValues } from "../schemas/rental";
import { ConfirmTick } from "./confirm-tick";
import { useNewPersonOrigin, type NewPersonOrigin } from "./new-person-origin";
import { PeopleField } from "./people-field";
import { PropertyForm, type PropertyFormProps } from "./property-form";
import { guaranteeTexts, kindTexts, receiverTexts, rentText } from "./rental-texts";
import { personId } from "./person-name";

const optionsOf = (texts: Record<string, string>) => Object.entries(texts).map(([value, label]) => ({ value, label }));

// With `rental`, corrects it; without, registers another one.
export type RentalStart = PropertyOwners & { rental?: Rental };

export function RentalForm({
  start: { owners, property_version, rental },
  property,
  onRegistered,
  ...props
}: PropertyFormProps<RentalStart> & { property: RentalProperty; onRegistered?: (rental: Rental) => void }) {
  const { correct, register: registerRental } = useRentalWrites(property.id);
  const actionIdOf = useActionId();
  const hasMonths = useHasRentalMonths();
  const origin = useNewPersonOrigin(property);
  const saved = rental?.landlords ?? [];
  // Who is already in the rental may stay after leaving the property.
  const landlords = [
    ...saved,
    ...owners.filter((owner) => !owner.is_removed && !saved.some((landlord) => personId(landlord) === personId(owner))),
  ];
  const [start] = useState(() =>
    rental ? savedRental(rental) : newRental(property, landlords.map(personId)),
  );
  const form = useForm<RentalValues>({ resolver: zodResolver(rentalSchema(rental)), defaultValues: start });
  const { control, formState, register } = form;
  const { errors } = formState;
  const [kind, term, landlord_ids, guarantee, manages, rent_receiver, fee_kind] = useWatch({
    control,
    name: ["kind", "term", "landlord_ids", "guarantee", "manages", "rent_receiver", "fee_kind"],
  });

  return (
    <FormProvider {...form}>
      <PropertyForm
        {...props}
        form={form}
        fieldNames={{ has_no_end: "term" }}
        notice={rental ? "Locação corrigida." : "Locação registrada."}
        submitLabel={rental ? "Salvar correção" : "Registrar locação"}
        unconfirmed={() =>
          rental
            ? "Não deu para confirmar se a correção foi salva. Confira na locação antes de tentar de novo."
            : "Não deu para confirmar se a locação foi registrada. Confira no imóvel antes de registrar de novo."
        }
        before={async () => true}
        save={async (values) => {
          const terms = toRentalTerms(values);
          if (rental) {
            const { confirms_new_ended_on, ended_on } = values;
            return correct(rental.id, {
              version: rental.version,
              terms,
              ended_on: rental.ending ? ended_on : null,
              confirms_new_ended_on,
            });
          }
          onRegistered?.(await registerRental(actionIdOf(terms), property_version, terms));
        }}
      >
        {rental && (
          <p className="text-sm text-muted-foreground">
            Use para consertar um erro. Para mudar o valor combinado, use Reajustar.
          </p>
        )}
        {rental && <PeopleWhoLeave rental={rental} />}
        <Group title="Contrato">
          <Choice name="kind" legend="Tipo de locação" options={optionsOf(kindTexts)} />
          <Day name="starts_on" label="Início" help="Mesmo que comece depois, o imóvel fica Alugado desde já." />
          {kind !== "vacation" && (
            <Choice
              name="term"
              legend="Prazo"
              options={[
                { value: "date", label: "Tem data para acabar" },
                { value: "no_end", label: "Sem prazo" },
              ]}
            />
          )}
          {hasTerm({ kind, term }) && (
            <Day
              name="ends_on"
              label="Fim"
              help={kind === "vacation" ? "Temporada tem no máximo 90 dias, contando o primeiro." : undefined}
            />
          )}
        </Group>
        <Group title="Pessoas">
          <Controller
            control={control}
            name="landlord_ids"
            render={({ field, fieldState }) => (
              <fieldset
                ref={field.ref}
                tabIndex={-1}
                data-problem={fieldState.error ? "" : undefined}
                className="space-y-2"
              >
                <legend className="text-sm font-medium">Locador</legend>
                <CheckboxList
                  options={landlords.map((landlord) => ({
                    id: personId(landlord),
                    label: landlord.is_removed ? `${landlord.name} (cliente removido)` : landlord.name,
                  }))}
                  value={field.value}
                  onChange={field.onChange}
                />
                {fieldState.error && <FieldProblem>{fieldState.error.message}</FieldProblem>}
              </fieldset>
            )}
          />
          <People
            name="tenant_ids"
            draft="new_tenant"
            origin={origin}
            takenIds={landlord_ids}
            texts={{
              legend: "Inquilinos",
              help: "O inquilino entra em Clientes. Isso não cria um negócio.",
              add: "Adicionar inquilino",
              full: "Esta locação já tem o máximo de inquilinos.",
            }}
          />
        </Group>
        <Group title="Valores">
          {rental?.last_adjustment ? (
            <p className="text-sm">
              Aluguel: {rentText(rental)}. Ele já foi reajustado
              {rental.can_undo_adjustment
                ? ". Para consertar o valor, desfaça o último reajuste em Alterações."
                : " e não muda por aqui."}
            </p>
          ) : (
            <Money name="rent_cents" label="Aluguel por mês" />
          )}
          <DayOfMonth name="due_day" label="Dia do vencimento" />
        </Group>
        <Group
          title="Condomínio e IPTU"
          names={["condominium_fee_cents", "property_tax_cents"]}
          startsOpen={Boolean(start.condominium_fee_cents || start.property_tax_cents)}
        >
          <p className="text-sm text-muted-foreground">Ficam guardados nesta locação. Mudar aqui não muda o imóvel.</p>
          <Money name="condominium_fee_cents" label="Condomínio por mês" />
          <Money name="property_tax_cents" label="IPTU por mês" />
        </Group>
        <Group
          title="Garantia"
          names={["guarantee", "guarantee_ends_on", "guarantor_ids"]}
          startsOpen={start.guarantee !== ""}
        >
          <FormField label="Tipo de garantia" help="A lei só aceita uma garantia por contrato." error={errors.guarantee?.message}>
            {(field) => (
              <NativeSelect {...field} {...register("guarantee")}>
                <NativeSelectOption value="">Não informar</NativeSelectOption>
                {optionsOf(guaranteeTexts).map(({ value, label }) => (
                  <NativeSelectOption key={value} value={value}>
                    {label}
                  </NativeSelectOption>
                ))}
              </NativeSelect>
            )}
          </FormField>
          {guarantee === "guarantor" && (
            <People
              name="guarantor_ids"
              draft="new_guarantor"
              origin={origin}
              texts={{
                legend: "Fiadores",
                help: "O fiador entra em Clientes. Isso não cria um negócio.",
                add: "Adicionar fiador",
                full: "Esta locação já tem o máximo de fiadores.",
              }}
            />
          )}
          {hasGuarantee(guarantee) && <Day name="guarantee_ends_on" label="Garantia até (opcional)" />}
        </Group>
        {kind !== "vacation" && (
          <Group
            title="Reajuste"
            names={["adjustment_index", "next_adjustment_on"]}
            startsOpen={Boolean(start.adjustment_index || start.next_adjustment_on)}
          >
            <FormField
              label="Índice"
              help="Exemplo: IPCA. O sistema avisa a data. Ele não busca o índice nem muda o aluguel sozinho."
              error={errors.adjustment_index?.message}
            >
              {(field) => <Input {...field} {...register("adjustment_index")} autoComplete="off" />}
            </FormField>
            <Day name="next_adjustment_on" label="Próximo reajuste" />
          </Group>
        )}
        <Group title="Administração e comissão">
          <Choice
            name="manages"
            legend="Você administra este aluguel?"
            help={
              rental
                ? undefined
                : `${
                    hasMonths && kind !== "vacation"
                      ? "Com Sim, dá para controlar os pagamentos mês a mês."
                      : "Com Sim, dá para guardar também quem recebe o aluguel e a sua taxa."
                  } Você pode mudar a resposta depois, em Corrigir.`
            }
            options={[
              { value: "yes", label: "Sim" },
              { value: "no", label: "Não" },
            ]}
          />
          {manages === "yes" && (
            <>
              <Choice
                name="rent_receiver"
                legend="Quem recebe o aluguel?"
                help="O sistema só guarda o combinado. Ele não recebe nem repassa dinheiro."
                options={optionsOf(receiverTexts)}
              />
              {rent_receiver === "landlord" && start.transfer_day && (
                <p className="text-sm">Ao salvar, o dia do repasse sai.</p>
              )}
              <Choice
                name="fee_kind"
                legend="Taxa de administração"
                options={[
                  { value: "not_informed", label: "Não informar" },
                  { value: "percentage", label: "Em porcentagem" },
                  { value: "amount", label: "Em reais" },
                ]}
              />
              {fee_kind === "amount" && <Money name="fee" label="Taxa por mês em reais" />}
              {fee_kind === "percentage" && (
                <>
                  <FormField label="Taxa por mês em %" error={errors.fee?.message}>
                    {(field) => (
                      <Input {...field} {...register("fee")} inputMode="decimal" autoComplete="off" className="tabular-nums" />
                    )}
                  </FormField>
                  <Choice
                    name="fee_base"
                    legend="Calculada sobre"
                    options={[
                      { value: "rent", label: "Só o aluguel" },
                      { value: "rent_and_charges", label: "Aluguel, condomínio e IPTU" },
                    ]}
                  />
                </>
              )}
              {rent_receiver === "broker" && <DayOfMonth name="transfer_day" label="Dia do repasse (opcional)" />}
            </>
          )}
          <Money
            name="brokerage_cents"
            label="Comissão da locação (opcional)"
            help="Não vai sozinha para o Financeiro. Quando receber, lance lá só se ela não veio pelo extrato nem está em Comissões."
          />
        </Group>
        {rental && hasMonths && <MonthsThatStay propertyId={property.id} rentalId={rental.id} saved={start} />}
        {rental?.ending && <EndedOn saved={rental.ending.ended_on} />}
        <p className="text-sm text-muted-foreground">
          São obrigatórios só tipo, prazo, pessoas, aluguel, vencimento e dizer se você administra. Se administra, também quem
          recebe o aluguel.
        </p>
      </PropertyForm>
    </FormProvider>
  );
}

const monthNames = ["due_day", "manages", "rent_receiver", "fee_kind", "fee", "fee_base", "transfer_day"] as const;

// What is corrected here changes only the months without a record.
function MonthsThatStay({ propertyId, rentalId, saved }: { propertyId: string; rentalId: string; saved: RentalValues }) {
  const isOn = useMonthControl(propertyId, rentalId).data?.is_on;
  const { control } = useFormContext<RentalValues>();
  const values = useWatch({ control, name: monthNames });
  const hasChanged = monthNames.some((name, index) => String(values[index] ?? "") !== String(saved[name] ?? ""));
  return (
    <p role="status" className="text-sm empty:sr-only">
      {isOn && hasChanged && "Os meses que já têm registro não mudam."}
    </p>
  );
}

// With `names`, the fields are optional: the group starts closed and opens by itself, with the focus, when one is refused.
function Group({
  title,
  names,
  startsOpen = false,
  children,
}: {
  title: string;
  names?: (keyof RentalValues)[];
  startsOpen?: boolean;
  children: React.ReactNode;
}) {
  const boxRef = useRef<HTMLElement>(null);
  const { errors } = useFormState<RentalValues>();
  const [isOpen, setIsOpen] = useState(startsOpen);
  const isRefused = names?.some((name) => errors[name]) ?? false;
  if (isRefused && !isOpen) setIsOpen(true);

  useLayoutEffect(() => {
    if (!isRefused) return;
    const invalid = '[aria-invalid="true"], [data-problem]';
    // Another refused field that was already on the screen keeps the focus.
    if (document.activeElement?.closest(invalid)) return;
    boxRef.current?.querySelector<HTMLElement>(invalid)?.focus();
  }, [isRefused]);

  return (
    <section ref={boxRef} className="space-y-4 border-t pt-4 first-of-type:border-t-0 first-of-type:pt-0">
      <h3 className="text-base font-semibold">
        {names ? (
          <Button
            variant="ghost"
            type="button"
            className="h-auto min-h-11 w-full justify-between px-0 text-left text-base font-semibold whitespace-normal hover:bg-transparent"
            aria-expanded={isOpen}
            onClick={() => setIsOpen(!isOpen)}
          >
            {title} (opcional)
            <ChevronDown aria-hidden className={isOpen ? "rotate-180" : undefined} />
          </Button>
        ) : (
          title
        )}
      </h3>
      {(!names || isOpen) && children}
    </section>
  );
}

function EndedOn({ saved }: { saved: string }) {
  const { clearErrors, control, formState, setValue } = useFormContext<RentalValues>();
  const { errors } = formState;
  const ended_on = useWatch({ control, name: "ended_on" });
  return (
    <Group title="Encerramento">
      <Controller
        control={control}
        name="ended_on"
        render={({ field: { onChange, ...field } }) => (
          <DateField
            {...field}
            label="Data do encerramento"
            error={errors.ended_on?.message}
            onChange={(day: string) => {
              setValue("confirms_new_ended_on", false);
              clearErrors("confirms_new_ended_on");
              onChange(day);
            }}
          />
        )}
      />
      <ConfirmTick
        control={control}
        name="confirms_new_ended_on"
        isNeeded={ended_on !== saved}
        label="Confirmo a nova data"
        hint="Os 5 anos de guarda dos dados passam a contar da nova data."
      />
    </Group>
  );
}

function Choice({
  name,
  ...texts
}: {
  name: "kind" | "term" | "manages" | "rent_receiver" | "fee_kind" | "fee_base";
  legend: string;
  help?: string;
  options: { value: string; label: string }[];
}) {
  const { control } = useFormContext<RentalValues>();
  return (
    <Controller
      control={control}
      name={name}
      render={({ field: { onChange, ...field }, fieldState }) => (
        <RadioField {...field} {...texts} error={fieldState.error?.message} onValueChange={onChange} className="gap-0" />
      )}
    />
  );
}

function Day({
  name,
  ...texts
}: {
  name: "starts_on" | "ends_on" | "guarantee_ends_on" | "next_adjustment_on";
  label: string;
  help?: string;
}) {
  const { control } = useFormContext<RentalValues>();
  return (
    <Controller
      control={control}
      name={name}
      render={({ field, fieldState }) => <DateField {...field} {...texts} error={fieldState.error?.message} />}
    />
  );
}

// Always there, so that it is read when it fills.
function PeopleWhoLeave({ rental }: { rental: Rental }) {
  const { control } = useFormContext<RentalValues>();
  const [landlord_ids, tenants, guarantors] = useWatch({ control, name: ["landlord_ids", "tenant_ids", "guarantor_ids"] });
  const stays = new Set([...landlord_ids, ...[...tenants, ...guarantors].map(({ id }) => id)]);
  const leaving = [...rental.landlords, ...rental.tenants, ...rental.guarantors].filter(
    (person) => !stays.has(personId(person)),
  );
  const names = [...new Set(leaving.map(({ name }) => name))].join(", ");
  return (
    <p aria-live="polite" className="text-sm wrap-anywhere empty:sr-only">
      {names && `Sai desta locação: ${names}. O contrato assinado e a vistoria não mudam sozinhos: troque os arquivos.`}
    </p>
  );
}

function Money({
  name,
  label,
  help,
}: {
  name: "rent_cents" | "condominium_fee_cents" | "property_tax_cents" | "fee" | "brokerage_cents";
  label: string;
  help?: string;
}) {
  const { formState, register } = useFormContext<RentalValues>();
  return (
    <FormField label={label} help={help} error={formState.errors[name]?.message}>
      {(field) => <MoneyField {...field} {...register(name)} />}
    </FormField>
  );
}

function DayOfMonth({ name, label }: { name: "due_day" | "transfer_day"; label: string }) {
  const { formState, register } = useFormContext<RentalValues>();
  return (
    <FormField label={label} help="De 1 a 31. Nos meses mais curtos, vale o último dia." error={formState.errors[name]?.message}>
      {(field) => (
        <Input {...field} {...register(name)} inputMode="numeric" autoComplete="off" maxLength={2} className="w-20 tabular-nums" />
      )}
    </FormField>
  );
}

function People({
  name,
  draft,
  origin,
  takenIds,
  texts,
}: {
  name: "tenant_ids" | "guarantor_ids";
  draft: "new_tenant" | "new_guarantor";
  origin: NewPersonOrigin;
  takenIds?: string[];
  texts: React.ComponentProps<typeof PeopleField>["texts"];
}) {
  const { clearErrors, control, getValues, setValue } = useFormContext<RentalValues>();
  const person = useWatch({ control, name: draft });
  return (
    <Controller
      control={control}
      name={name}
      render={({ field, fieldState }) => (
        <PeopleField
          ref={field.ref}
          texts={texts}
          people={field.value}
          onChange={(update) => field.onChange(update(getValues(name)))}
          draft={person}
          origin={origin}
          onDraft={(next) => {
            setValue(draft, next, { shouldDirty: true });
            if (next.isOpen !== person.isOpen) clearErrors(name);
          }}
          takenIds={takenIds}
          takenText={takenIds && "Já está nesta locação"}
          error={fieldState.error?.message}
        />
      )}
    />
  );
}
