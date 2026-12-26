"use client";

import { ChevronDown } from "lucide-react";
import Link from "next/link";
import { useEffect, useId, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { RowNote, useRows } from "@/components/shared/record-rows";
import { shownElement } from "@/components/shared/shown-element";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { focusNext, rowAfter } from "@/components/shared/focus-next";
import { formatDay } from "@/features/customers/shared/components/dates";
import { isAnonymized, reachablePhone } from "@/features/customers/shared/api/use-lost-participants";
import { partyRoleLabels } from "@/features/customers/shared/components/history-text";
import { ReachLinks } from "@/features/customers/shared/components/reach-links";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { isRestricted, RestrictedData } from "@/features/customers/shared/components/restricted-data";
import { useDealWrites, type Deal, type DealParty } from "../api/use-deal";
import { DealSheet } from "./deal-sheet";
import { EditButton } from "./edit-button";
import { useFailureReport } from "./failure-report";
import { personFieldLabel } from "./missing";
import { IncludeOwners } from "./owners-to-include";
import { NewPartyForm, PartyRoleForm, toPartyBody, type Customer } from "./party-forms";
import { useSheet, type SheetControl } from "@/features/customers/shared/components/use-sheet";

const rowId = (contactId: string) => `participante-${contactId}`;

function useMainChange(parties: DealParty[]) {
  const main = parties.find(({ is_main }) => is_main);
  const [known, setKnown] = useState(main?.contact_id);
  const [message, setMessage] = useState("");
  if (main && main.contact_id !== known) {
    setKnown(main.contact_id);
    setMessage(`${main.name} agora é o cliente principal.`);
  }
  return message;
}

export function PartiesSection({
  deal,
  adding,
  headingRef,
  ...section
}: {
  id: string;
  title: string;
  deal: Deal;
  adding: SheetControl;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  const { parties, closed_on } = deal;
  const [changing, setChanging] = useState<DealParty>();
  const [registered, setRegistered] = useState<Customer | null>(null);
  const role = useSheet(headingRef);
  const landingRef = useRef<HTMLElement>(null);
  const focusRow = (contactId: string) => shownElement(`#${rowId(contactId)}`);
  const mainChange = useMainChange(parties);
  const rows = useRows();
  const missing = deal.missing?.contacts ?? [];

  useEffect(() => {
    const landing = landingRef.current;
    landingRef.current = null;
    if (landing) focusNext(null, landing.isConnected ? landing : headingRef.current);
  }, [headingRef, parties]);

  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      summary={parties.length === 1 ? "1 pessoa" : `${parties.length} pessoas`}
    >
      {/* Never whose: no name, role or document on the closed row. */}
      <RowNote text={missing.some(({ fields }) => fields.some((field) => field !== "restricted")) && "Falta dado"} />
      <RowNote text={missing.some(({ fields }) => isRestricted(fields)) && "Dado restrito"} />
      <RowNote text={parties.some(({ left_on }) => left_on) && "Entregue ao corretor"} />
      <ul className="divide-y">
        {parties.map((party) => (
          <PartyRow
            key={party.contact_id}
            party={party}
            deal={deal}
            headingRef={headingRef}
            landingRef={landingRef}
            onChangeRole={(opener) => {
              setChanging(party);
              role.show(opener);
            }}
          />
        ))}
      </ul>
      <p role="status" aria-live="polite" className="text-sm empty:sr-only">
        {mainChange}
      </p>
      {!closed_on && parties.length === 1 && (
        <p className="text-sm text-muted-foreground">O negócio precisa de pelo menos uma pessoa.</p>
      )}
      {!closed_on && (
        <Button
          variant="outline"
          className="h-11 w-fit md:h-9"
          onClick={(event) => {
            setRegistered(null);
            adding.show(event.currentTarget);
          }}
        >
          Adicionar participante
        </Button>
      )}
      <IncludeOwners deal={deal} headingRef={headingRef} onIncluded={focusRow} />
      <DealSheet title="Adicionar participante" deal={deal} control={adding}>
        {(props) => (
          <NewPartyForm
            {...props}
            registered={registered}
            onRegistered={setRegistered}
            onAdded={(contactId) => {
              setRegistered(null);
              // The new name may be in a closed row, and a hidden one takes no focus.
              rows?.toggle(section.id, true);
              adding.landOn(() => focusRow(contactId));
            }}
          />
        )}
      </DealSheet>
      {changing && (
        <DealSheet title={`Papel de ${changing.name}`} noticeName="Papel do participante" deal={deal} control={role}>
          {(props) => <PartyRoleForm {...props} contactId={changing.contact_id} />}
        </DealSheet>
      )}
    </RecordSection>
  );
}

function PartyRow({
  party,
  deal,
  headingRef,
  landingRef,
  onChangeRole,
}: {
  party: DealParty;
  deal: Deal;
  headingRef: React.RefObject<HTMLElement | null>;
  landingRef: React.RefObject<HTMLElement | null>;
  onChangeRole: (opener: HTMLElement) => void;
}) {
  const { access, contact_id, is_main, left_on, name, role, whatsapp } = party;
  const rowRef = useRef<HTMLLIElement>(null);
  const [isOpen, setOpen] = useState(false);
  const actionsId = useId();
  // Of the row: the dialog may still be closing when the list has already used its own.
  const afterRef = useRef<HTMLElement>(null);
  const { update } = useDealWrites(deal.id);
  const report = useFailureReport(deal.id);
  const missing = deal.missing?.contacts.find((contact) => contact.contact_id === contact_id)?.fields ?? [];
  const known = missing.filter((field) => field !== "restricted");
  const phone = reachablePhone(party);
  // The top of the page already has the number of the main customer, with its two buttons.
  const isAtTop = is_main && Boolean(phone);
  const isOnly = deal.parties.length === 1;

  async function remove() {
    const row = rowRef.current;
    if (!row) return;
    const landing = rowAfter(row) ?? headingRef.current;
    landingRef.current = landing;
    afterRef.current = landing;
    try {
      const parties = toPartyBody(deal.parties).filter((party) => party.contact_id !== contact_id);
      await update(deal.version, { parties });
    } catch (error) {
      const current = await report(error);
      // Read again, the list may no longer have the row, and then the place still serves.
      const isGone = current && !current.parties.some((party) => party.contact_id === contact_id);
      if (!isGone && landingRef.current === landing) landingRef.current = null;
      return;
    }
    toast.success("Participante removido do negócio.");
  }

  return (
    <li ref={rowRef} id={rowId(contact_id)} tabIndex={-1} className="space-y-3 py-3 text-sm first:pt-0">
      <div className="space-y-1">
        <p className="flex flex-wrap items-center gap-2">
          {access === "deal" || left_on ? (
            <span className="min-w-0 font-semibold wrap-anywhere">{name}</span>
          ) : (
            <Link href={`/clientes/${contact_id}`} className="min-w-0 font-semibold text-primary underline wrap-anywhere">
              {name}
            </Link>
          )}
          {is_main && <Badge variant="secondary">Principal</Badge>}
        </p>
        <p className="flex flex-wrap gap-x-3 text-muted-foreground">
          <span>{partyRoleLabels[role]}</span>
          {whatsapp && !isAtTop && <span className="tabular-nums">{formatInternationalPhone(whatsapp)}</span>}
        </p>
        {left_on && (
          <p>
            O cadastro foi entregue ao corretor em <time dateTime={left_on}>{formatDay(left_on)}</time>.
          </p>
        )}
        {isRestricted(missing) && <RestrictedData party={party} />}
        {known.length > 0 && <p>Falta: {known.map((field) => personFieldLabel(field, known)).join(", ")}</p>}
      </div>
      {phone && !isAtTop && <ReachLinks name={name} phone={phone} />}
      {!deal.closed_on && !isOnly && (
        <Button
          variant="outline"
          className="h-11 md:h-9"
          aria-label={`Mais ações de ${name}`}
          aria-expanded={isOpen}
          aria-controls={actionsId}
          onClick={() => setOpen(!isOpen)}
        >
          Mais ações
          <ChevronDown className={isOpen ? "rotate-180" : undefined} aria-hidden />
        </Button>
      )}
      {/* Only hidden: the focus comes back to the button that opened the sheet or the question. */}
      {!deal.closed_on && (
        <div id={actionsId} hidden={!isOpen && !isOnly} className="flex flex-wrap gap-2">
          <EditButton label="Alterar papel" of={`de ${name}`} onClick={(event) => onChangeRole(event.currentTarget)} />
          {!isOnly && (
            <ConfirmDialog
              trigger={<EditButton label="Remover do negócio" of={`: ${name}`} />}
              title={`Remover ${name} deste negócio?`}
              description={left_on || isAnonymized({ name }) ? "Só este negócio muda." : "O cadastro do cliente continua."}
              confirmLabel="Remover"
              onConfirm={() => void remove()}
              headingRef={afterRef}
            />
          )}
        </div>
      )}
    </li>
  );
}
