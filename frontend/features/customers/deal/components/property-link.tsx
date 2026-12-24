"use client";

import { useEffect, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useAfterRedraw, useRemovalLanding } from "@/components/shared/focus-next";
import { useLinkedOwners } from "@/features/customers/shared/api/use-linked-owners";
import { reais } from "@/features/customers/shared/components/history-text";
import type { FoundProperty, PropertySlots } from "@/features/customers/shared/components/property-slots";
import { OwnerChoice } from "@/features/customers/shared/components/owner-choice";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { useDealWrites, type Deal } from "../api/use-deal";
import { propertyUseLabels } from "../schemas/deal";
import { DealForm, DealSheet, type DealFormProps } from "./deal-sheet";
import { EditButton } from "./edit-button";
import { useFailureReport } from "./failure-report";
import { withSellers } from "./owners-to-include";

export function PropertyLink({
  deal,
  slots: { Linked, Search },
  headingRef,
}: {
  deal: Deal;
  slots: PropertySlots;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  const control = useSheet(headingRef);
  const { closed_on, linked_property: linked } = deal;
  if (closed_on && !linked) return null;
  return (
    <div className="space-y-3 text-sm">
      {linked && (
        <div className="space-y-1">
          <h3 className="font-semibold">Imóvel cadastrado</h3>
          {linked.is_removed ? <p>O imóvel ligado foi removido.</p> : <Linked id={linked.id} code={linked.code} />}
        </div>
      )}
      {!closed_on && (
        <div className="flex flex-wrap gap-2">
          {linked ? (
            <>
              <EditButton label="Trocar" of="o imóvel ligado" onClick={(event) => control.show(event.currentTarget)} />
              <Unlink deal={deal} headingRef={headingRef} />
            </>
          ) : (
            <Button variant="outline" className="h-11 md:h-9" onClick={(event) => control.show(event.currentTarget)}>
              Ligar a um imóvel
            </Button>
          )}
        </div>
      )}
      {linked && (
        <p className="text-muted-foreground">Estes dados são do negócio. Mudar o imóvel depois não muda aqui.</p>
      )}
      <DealSheet title="Ligar a um imóvel" deal={deal} control={control}>
        {(props) => <LinkForm {...props} Search={Search} onLinked={() => control.landOn(() => headingRef.current)} />}
      </DealSheet>
    </div>
  );
}

function Unlink({ deal, headingRef }: { deal: Deal; headingRef: React.RefObject<HTMLHeadingElement | null> }) {
  const { update } = useDealWrites(deal.id);
  const report = useFailureReport(deal.id);
  const landingRef = useRemovalLanding();

  async function unlink() {
    landingRef.current = headingRef.current;
    try {
      await update(deal.version, { property_id: null });
    } catch (error) {
      const current = await report(error);
      // Read again, the deal may no longer have the property, and then the place still serves.
      if (!current || current.linked_property) landingRef.current = null;
      return;
    }
    toast.success("Imóvel desligado.");
  }

  return (
    <ConfirmDialog
      trigger={<EditButton label="Desligar" of="o imóvel" />}
      title="Desligar este imóvel?"
      description="O título e os valores continuam no negócio."
      confirmLabel="Desligar"
      destructive={false}
      onConfirm={() => void unlink()}
      headingRef={headingRef}
    />
  );
}

type LinkValues = { property: FoundProperty | null; owners: string[] };

function LinkForm({
  Search,
  onLinked,
  ...props
}: DealFormProps & { Search: PropertySlots["Search"]; onLinked: () => void }) {
  const { deal } = props;
  const { update } = useDealWrites(deal.id);
  const form = useForm<LinkValues>({ defaultValues: { property: null, owners: [] } });
  const { control, setFocus, setValue } = form;
  const property = useWatch({ control, name: "property" });
  const afterRedraw = useAfterRedraw();

  function choose(next: FoundProperty | null) {
    form.clearErrors();
    setValue("property", next, { shouldDirty: true });
    setValue("owners", []);
  }

  return (
    <DealForm
      {...props}
      form={form}
      fieldNames={() => ({ property_id: "property", parties: "owners" })}
      done="Imóvel ligado ao negócio."
      saveLabel="Ligar imóvel"
      pendingLabel="Ligando…"
      save={async ({ property, owners }) => {
        if (!property) return;
        try {
          await update(deal.version, {
            property_id: property.id,
            ...(owners.length > 0 && { parties: withSellers(deal, owners) }),
          });
        } catch (error) {
          // The property is refused in the search, where another one can be chosen.
          if (error instanceof ApiError && error.detail?.field === "property_id") {
            choose(null);
            afterRedraw(() => setFocus("property"));
          }
          throw error;
        }
        onLinked();
      }}
    >
      <Controller
        control={control}
        name="property"
        rules={{ validate: (property) => Boolean(property) || "Escolha um imóvel." }}
        render={({ field: { ref }, fieldState }) =>
          property ? <></> : <Search ref={ref} error={fieldState.error?.message} onPick={choose} />
        }
      />
      {property && (
        <>
          <div className="space-y-2 text-sm">
            <p>
              Imóvel
              <span className="block text-base font-semibold wrap-anywhere">{property.title}</span>
              <span className="text-muted-foreground tabular-nums">{property.code}</span>
            </p>
            <Button
              variant="outline"
              type="button"
              className="h-11 md:h-9"
              onClick={() => {
                choose(null);
                afterRedraw(() => setFocus("property"));
              }}
            >
              Escolher outro
            </Button>
          </div>
          <WhatChanges key={property.id} deal={deal} property={property} />
          <Controller
            control={control}
            name="owners"
            render={({ field: { onChange, value }, fieldState }) => (
              <OwnerChoice
                parties={deal.parties}
                propertyId={property.id}
                legend="Incluir como vendedor no negócio"
                value={value}
                onChange={onChange}
                error={fieldState.error?.message}
              />
            )}
          />
        </>
      )}
    </DealForm>
  );
}

const quoted = (text: string | null | undefined) => (text ? `“${text}”` : "não informado");

function WhatChanges({ deal, property }: { deal: Deal; property: FoundProperty }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [from] = useState(deal);
  useEffect(() => headingRef.current?.focus(), []);
  const { linked_property: replaced } = from;
  const wasReplaced = replaced && !replaced.is_removed && replaced.id !== property.id;
  const { data: oldOwners = [] } = useLinkedOwners(wasReplaced ? replaced.id : undefined);
  const { data: newOwners = [], isPending } = useLinkedOwners(property.id);
  const owns = (owners: typeof oldOwners, contactId: string) => owners.some(({ contact_id }) => contact_id === contactId);
  // Who owns both still sells: nothing is said until the owners of the new one are read.
  const oldSellers = from.parties.filter(
    ({ contact_id, role }) =>
      !isPending && role === "seller" && owns(oldOwners, contact_id) && !owns(newOwners, contact_id),
  );
  const useText = (use: FoundProperty["use"] | undefined) => (use ? propertyUseLabels[use] : "não informado");
  const changes = [
    { label: "Título", old: quoted(from.property_title), next: quoted(property.title) },
    { label: "Uso", old: useText(from.property_use), next: useText(property.use) },
    { label: "Tipo", old: from.property_type || "não informado", next: property.type },
  ].filter(({ old, next }) => old !== next);
  const { value_cents } = from;
  const { sale_price_cents } = property;
  const fillsValue = typeof value_cents !== "number" && sale_price_cents !== null;
  const keepsValue = typeof value_cents === "number" && sale_price_cents !== null && value_cents !== sale_price_cents;
  return (
    <section aria-labelledby="o-que-muda" className="space-y-2 text-sm">
      <h3 id="o-que-muda" ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        O que muda no negócio
      </h3>
      {changes.map(({ label, old, next }) => (
        <p key={label} className="wrap-anywhere">
          {label}: <span className="sr-only">de </span>
          {old} <span aria-hidden>→</span>
          <span className="sr-only"> para </span> {next}
        </p>
      ))}
      {fillsValue && <p className="tabular-nums">Valor: {reais(sale_price_cents)}</p>}
      {keepsValue && (
        <p className="tabular-nums">
          O valor do negócio continua {reais(value_cents)}. O imóvel está por {reais(sale_price_cents)}.
        </p>
      )}
      {changes.length === 0 && !fillsValue && !keepsValue && <p>Os dados do negócio já são estes.</p>}
      {oldSellers.map(({ contact_id, name }) => (
        <p key={contact_id} className="wrap-anywhere">
          {name} continua como vendedor neste negócio. Se não for mais, tire em Participantes.
        </p>
      ))}
    </section>
  );
}
