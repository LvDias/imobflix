"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { rowAfter } from "@/components/shared/focus-next";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { changeNotSaved } from "@/components/shared/messages";
import { shownElement } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { maxOwners, usePropertyOwners, usePropertyWrites, type Property, type PropertyOwner, type PropertyOwners } from "../api/use-property";
import type { Customer } from "../schemas/property";
import { NewOwnerForm } from "./new-owner-form";
import { PropertySheet } from "./property-form";

type Section = { id: string; title: string; property: Property };

const rowId = (contactId: string) => `proprietario-${contactId}`;

export function OwnersSection(section: Section) {
  const canSeeCustomers = useCurrentUser().data?.workspace?.permissions.includes("customer:read");
  return canSeeCustomers ? <Owners {...section} /> : null;
}

function Owners({ property, ...section }: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = usePropertyOwners(property);
  const canEdit = usePropertyAccess().canWrite;
  return (
    <RecordSection {...section} headingRef={headingRef}>
      <RecordBlock query={query} headingRef={headingRef} what="os proprietários">
        {(data) => (
          <OwnerList
            data={data}
            property={property}
            canEdit={canEdit}
            headingRef={headingRef}
            reload={async () => (await query.refetch({ throwOnError: true })).data}
          />
        )}
      </RecordBlock>
    </RecordSection>
  );
}

function OwnerList({
  data,
  property,
  canEdit,
  headingRef,
  reload,
}: {
  data: PropertyOwners;
  property: Property;
  canEdit: boolean;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  reload: () => Promise<PropertyOwners | undefined>;
}) {
  const { owners, property_version } = data;
  const adding = useSheet(headingRef);
  const landingRef = useRef<HTMLElement>(null);
  const [registered, setRegistered] = useState<Customer | null>(null);
  const { setOwners } = usePropertyWrites(property);

  useEffect(() => {
    if (!landingRef.current || document.activeElement !== document.body) return;
    landingRef.current.focus();
    landingRef.current = null;
  }, [owners]);

  async function remove(owner: PropertyOwner, row: HTMLElement) {
    landingRef.current = rowAfter(row) ?? headingRef.current;
    try {
      await setOwners(
        property_version,
        owners.map(({ contact_id }) => contact_id).filter((id) => id !== owner.contact_id),
      );
    } catch (error) {
      landingRef.current = null;
      if (!(error instanceof Error)) return;
      const isStale = error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";
      toast.error(isStale ? changeNotSaved : failureText(error));
      if (error instanceof ApiError) void reload().catch(() => {});
      return;
    }
    toast.success("Proprietário removido do imóvel.");
  }

  return (
    <>
      {owners.length === 0 && <p className="text-sm text-muted-foreground">Nenhum proprietário informado.</p>}
      {owners.length > 0 && (
        <ul className="divide-y">
          {owners.map((owner) => (
            <OwnerRow
              key={owner.contact_id}
              owner={owner}
              onRemove={canEdit ? (row) => void remove(owner, row) : undefined}
              landingRef={landingRef}
            />
          ))}
        </ul>
      )}
      {canEdit && owners.length >= maxOwners && (
        <p className="text-sm text-muted-foreground">Este imóvel já tem o máximo de proprietários.</p>
      )}
      {canEdit && owners.length < maxOwners && (
        <Button
          variant="outline"
          className="h-11 w-fit md:h-9"
          onClick={(event) => {
            setRegistered(null);
            adding.show(event.currentTarget);
          }}
        >
          Adicionar proprietário
        </Button>
      )}
      <PropertySheet title="Adicionar proprietário" data={data} reload={reload} control={adding}>
        {({ start, ...props }) => (
          <NewOwnerForm
            {...props}
            ownerIds={start.owners.map(({ contact_id }) => contact_id)}
            registered={registered}
            onRegistered={setRegistered}
            onAdd={async (contactId) => {
              await setOwners(start.property_version, [...start.owners.map(({ contact_id }) => contact_id), contactId]);
              adding.landOn(() => shownElement(`#${rowId(contactId)}`));
            }}
          />
        )}
      </PropertySheet>
    </>
  );
}

function OwnerRow({
  owner: { contact_id, is_removed, name, whatsapp },
  onRemove,
  landingRef,
}: {
  owner: PropertyOwner;
  onRemove?: (row: HTMLElement) => void;
  landingRef: React.RefObject<HTMLElement | null>;
}) {
  const rowRef = useRef<HTMLLIElement>(null);
  return (
    <li ref={rowRef} id={rowId(contact_id)} tabIndex={-1} className="space-y-3 py-3 text-sm first:pt-0">
      <div className="space-y-1">
        <p>
          {is_removed ? (
            <span className="font-semibold wrap-anywhere">{name}</span>
          ) : (
            <Link href={`/clientes/${contact_id}`} className="font-semibold text-primary underline wrap-anywhere">
              {name}
            </Link>
          )}
        </p>
        <p className="text-muted-foreground tabular-nums">{formatInternationalPhone(whatsapp)}</p>
        {is_removed && <p className="text-muted-foreground">Cliente removido</p>}
      </div>
      {onRemove && (
        <ConfirmDialog
          trigger={
            <Button variant="outline" className="h-11 md:h-9">
              Tirar deste imóvel<span className="sr-only">: {name}</span>
            </Button>
          }
          title={`Tirar ${name} deste imóvel?`}
          description="O cadastro do cliente continua."
          confirmLabel="Tirar"
          onConfirm={() => {
            if (rowRef.current) onRemove(rowRef.current);
          }}
          headingRef={landingRef}
        />
      )}
    </li>
  );
}
