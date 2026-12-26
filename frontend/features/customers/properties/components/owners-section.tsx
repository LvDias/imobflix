"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { focusNext, rowAfter } from "@/components/shared/focus-next";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { changeNotSaved } from "@/components/shared/messages";
import { nothingYet } from "@/components/shared/record-rows";
import { shownElement } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { useCanChangeProperty } from "@/features/customers/shared/api/use-property-access";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { ReachLinks } from "@/features/customers/shared/components/reach-links";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { maxOwners, usePropertyOwners, usePropertyWrites, type Property, type PropertyOwner, type PropertyOwners } from "../api/use-property";
import type { Customer } from "../schemas/property";
import { NewOwnerForm } from "./new-owner-form";
import { CaptorsOnly, NotYoursToRemove, useNewPersonOrigin } from "./new-person-origin";
import { PropertySheet } from "./property-form";
import { personId } from "./person-name";

type Section = {
  id: string;
  title: string;
  property: Property;
  // How to go where an owner is added, while there is none. Null when nothing is missing or it is not known.
  onMissing?: (id: string, solve: (() => void) | null) => void;
};

const rowId = (contactId: string) => `proprietario-${contactId}`;

export function OwnersSection(section: Section) {
  const canSeeCustomers = useCurrentUser().data?.workspace?.permissions.includes("customer:read");
  return canSeeCustomers ? <Owners {...section} /> : null;
}

function ownersText([first, ...others]: PropertyOwner[]) {
  if (!first) return nothingYet;
  const removed = others.filter(({ is_removed }) => is_removed).length;
  return [
    first.name,
    first.is_removed && "(removido)",
    others.length > 0 && `e mais ${others.length}`,
    removed > 0 && `(${removed} ${removed === 1 ? "removido" : "removidos"})`,
  ]
    .filter(Boolean)
    .join(" ");
}

function Owners({ property, onMissing, ...section }: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = usePropertyOwners(property);
  const canChange = useCanChangeProperty(property);
  const origin = useNewPersonOrigin(property);
  // Who manages the agency changes everything else in a broker's own property.
  const canEdit = canChange && !origin.captorsOnly;
  const addRef = useRef<HTMLButtonElement>(null);
  const isMissing = canEdit && !query.isError && query.data?.owners.length === 0;
  const { id } = section;

  useEffect(() => {
    if (!isMissing || !onMissing) return;
    onMissing(id, () => {
      // The closed row has to be open before a button of it can take the focus.
      flushSync(() => headingRef.current?.focus());
      addRef.current?.focus();
    });
    return () => onMissing(id, null);
  }, [id, isMissing, onMissing]);

  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      summary={query.data && ownersText(query.data.owners)}
    >
      <RecordBlock query={query} headingRef={headingRef} what="os proprietários">
        {(data) => (
          <OwnerList
            data={data}
            property={property}
            canEdit={canEdit}
            addRef={addRef}
            headingRef={headingRef}
            reload={async () => (await query.refetch({ throwOnError: true })).data}
          />
        )}
      </RecordBlock>
      {canChange && <CaptorsOnly origin={origin} action="incluir" />}
    </RecordSection>
  );
}

function OwnerList({
  data,
  property,
  canEdit,
  addRef,
  headingRef,
  reload,
}: {
  data: PropertyOwners;
  property: Property;
  canEdit: boolean;
  addRef: React.RefObject<HTMLButtonElement | null>;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  reload: () => Promise<PropertyOwners | undefined>;
}) {
  const { owners, property_version } = data;
  const adding = useSheet(headingRef);
  const landingRef = useRef<HTMLElement>(null);
  const [registered, setRegistered] = useState<Customer | null>(null);
  const [removing, setRemoving] = useState<string>();
  const { setOwners } = usePropertyWrites(property);

  useEffect(() => {
    const landing = landingRef.current;
    landingRef.current = null;
    if (landing) focusNext(null, landing.isConnected ? landing : headingRef.current);
  }, [headingRef, owners]);

  async function remove(owner: PropertyOwner, row: HTMLElement) {
    const landing = rowAfter(row) ?? headingRef.current;
    landingRef.current = landing;
    const forgetUnlessGone = (current?: PropertyOwners) => {
      const isGone = current && !current.owners.some((other) => personId(other) === personId(owner));
      if (!isGone && landingRef.current === landing) landingRef.current = null;
    };
    const readThen = () => reload().catch(() => undefined);
    const key = `remove-${property.id}-${personId(owner)}`;
    setRemoving(personId(owner));
    try {
      const others = owners.map(personId).filter((id) => id !== personId(owner));
      await answered(key, setOwners(property_version, others, personId(owner)));
    } catch (error) {
      // The list is read again, and the row may be gone from it.
      const next = "confira os proprietários do imóvel antes de repetir";
      if (saidDoubt(error, key, `o proprietário ${owner.name} foi removido do imóvel`, next, { hasName: true })) {
        return void readThen().then(forgetUnlessGone);
      }
      if (!(error instanceof Error)) return;
      const isStale = error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";
      toast.error(isStale ? changeNotSaved : failureText(error));
      void readThen().then(forgetUnlessGone);
      return;
    } finally {
      setRemoving(undefined);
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
              key={personId(owner)}
              owner={owner}
              removing={removing}
              onRemove={canEdit && owner.contact_id ? (row) => void remove(owner, row) : undefined}
              landingRef={landingRef}
            />
          ))}
        </ul>
      )}
      {canEdit && owners.some(({ contact_id }) => !contact_id) && <NotYoursToRemove />}
      {canEdit && owners.length >= maxOwners && (
        <p className="text-sm text-muted-foreground">Este imóvel já tem o máximo de proprietários.</p>
      )}
      {canEdit && owners.length < maxOwners && (
        <Button
          ref={addRef}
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
            property={property}
            ownerIds={start.owners.map(personId)}
            registered={registered}
            onRegistered={setRegistered}
            onAdd={(contactId) =>
              setOwners(start.property_version, [...start.owners.map(personId), contactId])
            }
            landingOf={(contactId) => shownElement(`#${rowId(contactId)}`)}
          />
        )}
      </PropertySheet>
    </>
  );
}

function OwnerRow({
  owner,
  removing,
  onRemove,
  landingRef,
}: {
  owner: PropertyOwner;
  // Whose removal is being saved: nobody else leaves meanwhile, because the version is about to change.
  removing: string | undefined;
  onRemove?: (row: HTMLElement) => void;
  landingRef: React.RefObject<HTMLElement | null>;
}) {
  const { contact_id, is_removed, name, whatsapp } = owner;
  const id = personId(owner);
  const rowRef = useRef<HTMLLIElement>(null);
  // Of the row: the dialog may still be closing when the list has already used its own.
  const afterRef = useRef<HTMLElement>(null);
  return (
    <li ref={rowRef} id={rowId(id)} tabIndex={-1} className="space-y-3 py-3 text-sm first:pt-0">
      <div className="space-y-1">
        <p>
          {is_removed || !contact_id ? (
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
      {whatsapp && !is_removed && <ReachLinks name={name} phone={whatsapp} />}
      {onRemove && (
        <ConfirmDialog
          trigger={
            <Button
              variant="outline"
              className="h-11 aria-disabled:opacity-50 md:h-9"
              aria-disabled={removing !== undefined}
              onClick={(event) => {
                if (removing !== undefined) event.preventDefault();
              }}
            >
              {removing === id ? "Tirando…" : "Tirar deste imóvel"}<span className="sr-only">: {name}</span>
            </Button>
          }
          title={`Tirar ${name} deste imóvel?`}
          description="O cadastro do cliente continua. As autorizações que ele já deu não mudam."
          confirmLabel="Tirar"
          onConfirm={() => {
            if (!rowRef.current) return;
            onRemove(rowRef.current);
            afterRef.current = landingRef.current;
          }}
          headingRef={afterRef}
        />
      )}
    </li>
  );
}
