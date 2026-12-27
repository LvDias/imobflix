"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown } from "lucide-react";
import Link from "next/link";
import { useId, useRef, useState } from "react";
import { Controller, useForm } from "react-hook-form";
import type { z } from "zod";
import { FormField } from "@/components/shared/form-field";
import { formatMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { nothingYet } from "@/components/shared/record-rows";
import { Money } from "@/components/shared/money-text";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Textarea } from "@/components/ui/textarea";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { sourceLabels } from "@/features/customers/shared/components/lead-sources";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import type { PropertySlots } from "@/features/customers/shared/components/property-slots";
import { isRental } from "@/features/customers/shared/components/history-text";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { Value, Values } from "@/features/customers/shared/components/values";
import { useDealWrites, type Deal, type Lead } from "../api/use-deal";
import { intentLabels, leadSchema, rentalIntentLabels } from "../schemas/deal";
import { DealForm, DealSheet, type DealFormProps } from "./deal-sheet";
import { EditButton } from "./edit-button";
import { canLinkProperty, PropertyLinkSheet } from "./property-link";
import { useSheet } from "@/features/customers/shared/components/use-sheet";

const intentLabelsOf = (deal: Deal) => (isRental(deal) ? rentalIntentLabels : intentLabels);
const utmFields = [
  { name: "utm_source", label: "Fonte (utm_source)" },
  { name: "utm_medium", label: "Mídia (utm_medium)" },
  { name: "utm_campaign", label: "Campanha (utm_campaign)" },
  { name: "utm_term", label: "Termo (utm_term)" },
  { name: "utm_content", label: "Conteúdo (utm_content)" },
] as const;

function receivedAt({ received_at }: Lead) {
  const { date, time } = localDateTime(received_at);
  return `${formatDay(date)} ${time}`;
}

const moneyText = (cents: number | null | undefined) => (typeof cents === "number" ? formatMoney(cents) : "");

export function LeadsSection({
  deal,
  slots,
  propertyRef,
  ...section
}: {
  id: string;
  title: string;
  deal: Deal;
  slots: PropertySlots | undefined;
  propertyRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const edit = useSheet(headingRef);
  const [editing, setEditing] = useState<Lead>();
  const link = useSheet(headingRef);
  const [wanted, setWanted] = useState<string>();
  const { canRead } = usePropertyAccess();
  const linkSlots = canRead ? slots : undefined;
  const leads = deal.leads.toSorted((a, b) => Date.parse(b.received_at) - Date.parse(a.received_at));
  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      summary={leads.length === 0 ? nothingYet : `${leads.length} ${leads.length === 1 ? "recebido" : "recebidos"}`}
    >
      {leads.length === 0 && <p className="text-sm text-muted-foreground">Nenhum interesse registrado.</p>}
      {leads.length > 0 && (
        <ul className="divide-y">
          {leads.map((lead) => (
            <li key={lead.id} className="space-y-4 py-4 first:pt-0 last:pb-0">
              <LeadData
                lead={lead}
                wants={intentLabelsOf(deal)[lead.intent]}
                person={
                  deal.parties.length > 1
                    ? deal.parties.find(({ contact_id }) => contact_id === lead.contact_id)?.name
                    : undefined
                }
                onLink={
                  linkSlots && canLinkProperty(deal)
                    ? (opener) => {
                        setWanted(lead.property_of_interest ?? undefined);
                        link.show(opener);
                      }
                    : undefined
                }
              />
              <EditButton
                of={`interesse recebido em ${receivedAt(lead)}`}
                onClick={(event) => {
                  setEditing(lead);
                  edit.show(event.currentTarget);
                }}
              />
            </li>
          ))}
        </ul>
      )}
      {editing && (
        <DealSheet title="Editar interesse" deal={deal} control={edit}>
          {(props) => (
            <LeadForm {...props} lead={props.deal.leads.find(({ id }) => id === editing.id) ?? editing} />
          )}
        </DealSheet>
      )}
      {linkSlots && (
        <PropertyLinkSheet
          deal={deal}
          slots={linkSlots}
          control={link}
          landingRef={propertyRef}
          initialText={wanted}
        />
      )}
    </RecordSection>
  );
}

function LeadData({
  lead,
  wants,
  person,
  onLink,
}: {
  lead: Lead;
  wants: string;
  person: string | undefined;
  onLink: ((opener: HTMLElement) => void) | undefined;
}) {
  const id = useId();
  const [showsCampaign, setShowsCampaign] = useState(false);
  const { down_payment_cents, desired_installment_cents, source } = lead;
  const utm = utmFields.filter(({ name }) => lead[name]);
  return (
    <>
      <Values>
        <Value label="Quer">{wants}</Value>
        {person && <Value label="Cliente">{person}</Value>}
        <Value label="Origem">{source ? sourceLabels[source] : "Não informada"}</Value>
        {lead.campaign && <Value label="Campanha">{lead.campaign}</Value>}
        {lead.property_of_interest && (
          <Value label="Imóvel de interesse">
            <PropertyOfInterest text={lead.property_of_interest} />
            {onLink && (
              <EditButton
                label="Ligar imóvel"
                of={`do interesse recebido em ${receivedAt(lead)}`}
                className="mt-2 flex h-11 md:h-9"
                onClick={(event) => onLink(event.currentTarget)}
              />
            )}
          </Value>
        )}
        {typeof down_payment_cents === "number" && (
          <Value label="Entrada disponível">
            <Money cents={down_payment_cents} />
          </Value>
        )}
        {typeof desired_installment_cents === "number" && (
          <Value label="Parcela desejada">
            <Money cents={desired_installment_cents} />
          </Value>
        )}
        {lead.message && (
          <Value label="Mensagem" wide>
            {lead.message}
          </Value>
        )}
        <Value label="Recebido em">
          <time dateTime={lead.received_at}>{receivedAt(lead)}</time>
        </Value>
        {lead.external_reference && <Value label="Referência importada">{lead.external_reference}</Value>}
      </Values>
      {utm.length > 0 && (
        <div className="space-y-3">
          <Button
            variant="outline"
            className="h-11 md:h-9"
            aria-expanded={showsCampaign}
            aria-controls={id}
            onClick={() => setShowsCampaign(!showsCampaign)}
          >
            Dados da campanha
            <ChevronDown className={showsCampaign ? "rotate-180" : undefined} aria-hidden />
          </Button>
          <div id={id} hidden={!showsCampaign}>
            <Values>
              {utm.map(({ name, label }) => (
                <Value key={name} label={label}>
                  {lead[name]}
                </Value>
              ))}
            </Values>
          </div>
        </div>
      )}
    </>
  );
}

// What the site writes when the property already announced something else: only the code says which one it is.
function PropertyOfInterest({ text }: { text: string }) {
  const { canRead } = usePropertyAccess();
  const [, code, after] = /^(IM-\d+)( \(o anúncio já tinha mudado\))$/.exec(text) ?? [];
  if (!code || !canRead) return text;
  return (
    <>
      <Link href={`/imoveis?busca=${code}`} className="inline-flex min-h-6 items-center text-primary underline">
        {code}
      </Link>
      {after}
    </>
  );
}

function LeadForm({ lead, ...props }: DealFormProps & { lead: Lead }) {
  const { updateLead } = useDealWrites(props.deal.id);
  const intentOptions = Object.entries(intentLabelsOf(props.deal)).map(([value, label]) => ({ value, label }));
  const fromSite = lead.source === "site";
  const form = useForm<z.input<typeof leadSchema>, unknown, z.output<typeof leadSchema>>({
    resolver: zodResolver(leadSchema),
    defaultValues: {
      intent: lead.intent,
      source: lead.source ?? "",
      campaign: lead.campaign ?? "",
      property_of_interest: lead.property_of_interest ?? "",
      down_payment: moneyText(lead.down_payment_cents),
      desired_installment: moneyText(lead.desired_installment_cents),
      message: lead.message ?? "",
    },
  });
  const { control, formState, register } = form;
  const { errors } = formState;
  return (
    <DealForm
      {...props}
      form={form}
      recordId={lead.id}
      fieldNames={() => ({ down_payment_cents: "down_payment", desired_installment_cents: "desired_installment" })}
      save={({ intent, source, campaign, property_of_interest, down_payment, desired_installment, message }) =>
        updateLead(lead, {
          intent,
          source: fromSite ? undefined : source || null,
          campaign: campaign || null,
          property_of_interest: property_of_interest || null,
          down_payment_cents: parseMoney(down_payment) ?? null,
          desired_installment_cents: parseMoney(desired_installment) ?? null,
          message: message || null,
        })
      }
    >
      <Controller
        control={control}
        name="intent"
        render={({ field: { onChange, ...field } }) => (
          <RadioField {...field} legend="O cliente quer" options={intentOptions} onValueChange={onChange} className="gap-0" />
        )}
      />
      {fromSite ? (
        <div className="space-y-1">
          <p className="text-sm font-semibold">Origem</p>
          <p>{sourceLabels.site}</p>
          <p className="text-sm text-muted-foreground">Quem veio pelo site continua com a origem Site.</p>
        </div>
      ) : (
        <FormField label="Origem (opcional)" error={errors.source?.message}>
          {(field) => (
            <NativeSelect {...field} {...register("source")}>
              <NativeSelectOption value="">Não informada</NativeSelectOption>
              {Object.entries(sourceLabels)
                .filter(([source]) => source !== "site")
                .map(([source, label]) => (
                  <NativeSelectOption key={source} value={source}>
                    {label}
                  </NativeSelectOption>
                ))}
            </NativeSelect>
          )}
        </FormField>
      )}
      <FormField label="Campanha (opcional)" error={errors.campaign?.message}>
        {(field) => <Input {...field} {...register("campaign")} autoComplete="off" />}
      </FormField>
      <FormField label="Imóvel de interesse (opcional)" error={errors.property_of_interest?.message}>
        {(field) => <Input {...field} {...register("property_of_interest")} autoComplete="off" />}
      </FormField>
      <FormField label="Entrada disponível em reais (opcional)" error={errors.down_payment?.message}>
        {(field) => <MoneyField {...field} {...register("down_payment")} />}
      </FormField>
      <FormField label="Parcela desejada em reais (opcional)" error={errors.desired_installment?.message}>
        {(field) => <MoneyField {...field} {...register("desired_installment")} />}
      </FormField>
      <FormField label="Mensagem (opcional)" error={errors.message?.message}>
        {(field) => <Textarea {...field} {...register("message")} />}
      </FormField>
    </DealForm>
  );
}
