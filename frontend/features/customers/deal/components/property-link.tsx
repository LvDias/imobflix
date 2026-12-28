"use client";

import { useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useAfterRedraw, useRemovalLanding } from "@/components/shared/focus-next";
import { askCaptorOfOwner, seesOwners, useLinkedOwners } from "@/features/customers/shared/api/use-linked-owners";
import { reais } from "@/features/customers/shared/components/history-text";
import { CaptorWillFollow, FollowedNote } from "@/features/customers/shared/components/captor-follows";
import type { FoundProperty, PropertySlots } from "@/features/customers/shared/components/property-slots";
import { OwnerChoice } from "@/features/customers/shared/components/owner-choice";
import { useSheet, type SheetControl } from "@/features/customers/shared/components/use-sheet";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { useDealWrites, type Deal } from "../api/use-deal";
import { DealForm, DealSheet, type DealFormProps } from "./deal-sheet";
import { EditButton } from "./edit-button";
import { useFailureReport } from "./failure-report";
import { withSellers } from "./owners-to-include";
import { quoted, useText, WhatChanges } from "./what-changes";

export const canLinkProperty = ({ closed_on, funnel, is_link_unavailable, linked_development, linked_property }: Deal) =>
  funnel !== "rent" && !closed_on && !is_link_unavailable && !linked_development && !linked_property;

export function PropertyLink({
  deal,
  slots,
  headingRef,
}: {
  deal: Deal;
  slots: PropertySlots;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  const { Linked } = slots;
  const control = useSheet(headingRef);
  const { closed_on, is_link_unavailable: isUnavailable, linked_property: linked } = deal;
  const isLinked = Boolean(linked) || isUnavailable;
  if (!isLinked && !canLinkProperty(deal)) return null;
  return (
    <div className="space-y-3 text-sm">
      {isUnavailable && (
        <>
          <p>O imóvel ligado não está mais disponível para você. Os dados do negócio continuam.</p>
          {/* Always the same, without a name: it would tell who the captor of a hidden property is. */}
          <FollowedNote>
            Enquanto o link existir, quem capta o imóvel pode acompanhar a etapa deste negócio.
          </FollowedNote>
        </>
      )}
      {linked && (
        <div className="space-y-1">
          <h3 className="font-semibold">Imóvel cadastrado</h3>
          {linked.is_removed ? <p>O imóvel ligado foi removido.</p> : <Linked id={linked.id} code={linked.code} />}
          {!closed_on && !linked.is_removed && linked.lacks_owner_in_deal === null && <p>{askCaptorOfOwner}</p>}
          {/* "Pode": the name still comes when the captor reads nothing any more, long after the deal ended. */}
          {linked.captor_follows && (
            <FollowedNote>{linked.captor_follows} pode acompanhar a etapa deste negócio.</FollowedNote>
          )}
        </div>
      )}
      {!closed_on && (
        <div className="flex flex-wrap gap-2">
          {isLinked ? (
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
      <PropertyLinkSheet deal={deal} slots={slots} control={control} landingRef={headingRef} />
    </div>
  );
}

export function PropertyLinkSheet({
  deal,
  slots: { Search },
  control,
  landingRef,
  initialText,
}: {
  deal: Deal;
  slots: PropertySlots;
  control: SheetControl;
  landingRef: React.RefObject<HTMLHeadingElement | null>;
  initialText?: string;
}) {
  return (
    <DealSheet title="Ligar a um imóvel" deal={deal} control={control}>
      {(props) => (
        <LinkForm
          {...props}
          Search={Search}
          initialText={initialText}
          onLinked={() => control.landOn(() => landingRef.current)}
        />
      )}
    </DealSheet>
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
      if (!current || current.linked_property || current.is_link_unavailable) landingRef.current = null;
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
  initialText,
  onLinked,
  ...props
}: DealFormProps & { Search: PropertySlots["Search"]; initialText?: string; onLinked: () => void }) {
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
      recordId={deal.id}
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
          property ? (
            <></>
          ) : (
            <Search ref={ref} initialText={initialText} error={fieldState.error?.message} onPick={choose} />
          )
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
          <PropertyChanges key={property.id} deal={deal} property={property} />
          {seesOwners(property) ? (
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
          ) : (
            <p className="text-sm">{askCaptorOfOwner}</p>
          )}
        </>
      )}
    </DealForm>
  );
}

function PropertyChanges({ deal, property }: { deal: Deal; property: FoundProperty }) {
  const [from] = useState(deal);
  const { linked_property: replaced } = from;
  const wasReplaced =
    replaced && !replaced.is_removed && replaced.lacks_owner_in_deal !== null && replaced.id !== property.id;
  const { data: oldOwners = [] } = useLinkedOwners(wasReplaced ? replaced.id : undefined);
  const { data: newOwners = [], isPending } = useLinkedOwners(seesOwners(property) ? property.id : undefined);
  const owns = (owners: typeof oldOwners, contactId: string) => owners.some(({ contact_id }) => contact_id === contactId);
  // Who owns both still sells: nothing is said until the owners of the new one are read, if this person reads them.
  const oldSellers = from.parties.filter(
    ({ contact_id, role }) =>
      !isPending && role === "seller" && owns(oldOwners, contact_id) && !owns(newOwners, contact_id),
  );
  const { value_cents } = from;
  const { sale_price_cents } = property;
  const value =
    sale_price_cents === null || value_cents === sale_price_cents
      ? undefined
      : typeof value_cents === "number"
        ? `O valor do negócio continua ${reais(value_cents)}. O imóvel está por ${reais(sale_price_cents)}.`
        : `Valor: ${reais(sale_price_cents)}`;
  return (
    <WhatChanges
      takesFocus
      value={value}
      changes={[
        { label: "Título", old: quoted(from.property_title), next: quoted(property.title) },
        { label: "Uso", old: useText(from.property_use), next: useText(property.use) },
        { label: "Tipo", old: from.property_type || "não informado", next: property.type },
      ]}
    >
      {oldSellers.map(({ contact_id, name }) => (
        <p key={contact_id} className="wrap-anywhere">
          {name} continua como vendedor neste negócio. Se não for mais, tire em Participantes.
        </p>
      ))}
      <CaptorWillFollow property={property} assignees={deal.assignees} />
    </WhatChanges>
  );
}
