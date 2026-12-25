"use client";

import { CircleCheck } from "lucide-react";
import { useRouter } from "next/navigation";
import { useCallback, useId, useImperativeHandle, useLayoutEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { searchContacts } from "@/features/customers/shared/api/contacts";
import { ContactSearch } from "@/features/customers/shared/components/contact-search";
import { useLeaveSheetFor } from "@/components/shared/form-sheet";
import { shownElement } from "@/components/shared/shown-element";
import { isFocusAround, useAfterRedraw } from "@/components/shared/focus-next";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { isRestricted, RestrictedData } from "@/features/customers/shared/components/restricted-data";
import type { Deal, Missing, Parties } from "../api/use-closing";
import { BuyerBlock, type BuyerHandle } from "./buyer-block";

export type MissingHandle = { focusFirst: () => void; takeTyped: () => boolean };
type Person = { id: string; name: string };

export function MissingToClose({
  deal,
  failed,
  retrying,
  onRetry,
  readMissing,
  onParties,
  onSaved,
  onTyping,
  focusConfirm,
  ref,
}: {
  deal: Deal | undefined;
  failed: boolean;
  retrying: boolean;
  onRetry: () => Promise<unknown>;
  readMissing: () => Missing | null | undefined;
  onParties: (parties: Parties) => Promise<boolean>;
  onSaved: () => void;
  onTyping: (typing: boolean) => void;
  focusConfirm: () => void;
  ref: React.Ref<MissingHandle>;
}) {
  const id = useId();
  const sectionRef = useRef<HTMLElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const buyerRef = useRef<HTMLButtonElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const blocks = useRef(new Map<string, BuyerHandle>());
  const changing = useRef(false);
  // Kept while the page is hidden, unlike `typing`: it may come back without the forms.
  const typed = useRef(new Set<string>());
  const afterRedraw = useAfterRedraw();
  const [completed, setCompleted] = useState<string[]>([]);
  const [typing, setTyping] = useState<string[]>([]);
  const [adding, setAdding] = useState(false);
  const [message, setMessage] = useState("");

  const missing = deal?.missing;
  const parties = deal?.parties ?? [];
  const noBuyer = missing?.deal.includes("buyer") ?? false;
  const fieldsOf = (contactId: string) =>
    missing?.contacts.find(({ contact_id }) => contact_id === contactId)?.fields ?? [];
  const people = parties.filter(
    ({ contact_id }) => fieldsOf(contact_id).length > 0 || completed.includes(contact_id),
  );

  useLayoutEffect(() => onTyping(typing.length > 0), [onTyping, typing]);

  useImperativeHandle(ref, () => ({
    focusFirst() {
      if (noBuyer) {
        (searchRef.current ?? buyerRef.current)?.focus();
        return;
      }
      const first = people.find(({ contact_id }) => fieldsOf(contact_id).length > 0);
      const block = first && blocks.current.get(first.contact_id);
      if (block) void block.check();
      else headingRef.current?.focus();
    },
    takeTyped() {
      const had = typed.current.size > 0;
      typed.current.clear();
      return had;
    },
  }));

  const onTypingIn = useCallback(
    (contactId: string, dirty: boolean) =>
      setTyping((ids) => [...ids.filter((other) => other !== contactId), ...(dirty ? [contactId] : [])]),
    [],
  );

  const onTypedIn = useCallback((contactId: string, dirty: boolean) => {
    if (dirty) typed.current.add(contactId);
    else typed.current.delete(contactId);
  }, []);

  // Whoever already went on to another field keeps the focus: what they type must not land on a button.
  function moveFocus(move: () => void) {
    afterRedraw(() => {
      const { activeElement } = document;
      const lost = isFocusAround(sectionRef.current ?? document.body) || activeElement?.matches("[role=dialog]");
      const typing = activeElement?.matches("input, select, textarea");
      if (lost || (!typing && sectionRef.current?.contains(activeElement))) move();
    });
  }

  function goOn(from?: string) {
    moveFocus(() => {
      const left = readMissing()?.contacts.map(({ contact_id }) => contact_id) ?? [];
      const order = [...blocks.current.keys()].filter((contactId) => left.includes(contactId) && contactId !== from);
      const next = order.map((contactId) => blocks.current.get(contactId)).find(Boolean);
      if (next) next.focus();
      else focusConfirm();
    });
  }

  function saved({ id: contactId, name }: Person) {
    typed.current.delete(contactId);
    setCompleted((ids) => [...ids, contactId]);
    const stillMissing = readMissing()?.contacts.some(({ contact_id }) => contact_id === contactId);
    setMessage(stillMissing ? `Dados de ${name} salvos.` : `${name}: dados completos.`);
    onSaved();
    goOn(contactId);
  }

  // Someone else fills in the data, so only a new read tells that it is there.
  async function checkAgain(contactId: string) {
    await onRetry();
    if (!readMissing()?.contacts.some(({ contact_id }) => contact_id === contactId)) goOn(contactId);
  }

  async function changeParties(next: Parties, { id: contactId, name }: Person) {
    if (changing.current) return false;
    changing.current = true;
    const changed = await onParties(next);
    changing.current = false;
    if (!changed) return false;
    setAdding(false);
    setMessage(`${name} agora participa do negócio.`);
    moveFocus(() => {
      const block = blocks.current.get(contactId);
      if (block) block.focus();
      else goOn();
    });
    return true;
  }

  const currentParties = () => parties.map(({ contact_id, role }) => ({ contact_id, role }));
  const pending = people.some(({ contact_id }) => {
    const fields = fieldsOf(contact_id);
    return fields.length > 0 && !isRestricted(fields);
  });

  return (
    <>
      <p role="status" className="sr-only">
        {message}
      </p>
      {(!deal || failed || noBuyer || people.length > 0) && (
        <section ref={sectionRef} aria-labelledby={id} className="space-y-4 border-t pt-6">
          <h3 id={id} ref={headingRef} tabIndex={-1} className="text-base font-semibold">
            Falta para fechar
          </h3>
          {failed && (
            <LoadFailure
              retrying={retrying}
              onRetry={() => {
                headingRef.current?.focus();
                void onRetry();
              }}
            >
              Não foi possível verificar o que falta.
            </LoadFailure>
          )}
          {!deal && !failed && <LoadingRows />}
          {noBuyer && (
            <div className="space-y-3">
              <p className="text-sm">Este negócio não tem comprador.</p>
              {adding ? (
                <ContactSearch
                  ref={searchRef}
                  search={searchContacts}
                  participantIds={parties.map(({ contact_id }) => contact_id)}
                  onPick={(contact) =>
                    void changeParties([...currentParties(), { contact_id: contact.id, role: "buyer" }], contact)
                  }
                />
              ) : (
                <Button
                  ref={buyerRef}
                  variant="outline"
                  type="button"
                  className="h-11 md:h-9"
                  onClick={() => {
                    setAdding(true);
                    requestAnimationFrame(() => searchRef.current?.focus());
                  }}
                >
                  Adicionar comprador
                </Button>
              )}
            </div>
          )}
          {pending && (
            <div className="space-y-1 text-sm">
              <p>Complete os dados de quem compra:</p>
              <p className="text-muted-foreground">Estes dados vão para o cadastro do cliente.</p>
              <p className="text-muted-foreground">Ainda não tem tudo? Volte quando tiver: o negócio continua aberto.</p>
            </div>
          )}
          {people.map((party) => {
            const { contact_id, name } = party;
            const fields = fieldsOf(contact_id);
            if (fields.length === 0) {
              return (
                <p key={contact_id} className="flex items-start gap-2 text-sm">
                  <CircleCheck className="mt-0.5 size-4 shrink-0 text-success" aria-hidden />
                  <span className="min-w-0 wrap-anywhere">{name}: dados completos</span>
                </p>
              );
            }
            const ref = (handle: BuyerHandle | null) => {
              if (handle) blocks.current.set(contact_id, handle);
              else blocks.current.delete(contact_id);
            };
            if (isRestricted(fields)) {
              return (
                <RestrictedBuyer
                  key={contact_id}
                  ref={ref}
                  dealId={deal?.id ?? ""}
                  party={party}
                  onCheck={() => checkAgain(contact_id)}
                />
              );
            }
            return (
              <BuyerBlock
                key={contact_id}
                ref={ref}
                dealId={deal?.id ?? ""}
                contactId={contact_id}
                name={name}
                fields={fields}
                participantIds={parties.map((party) => party.contact_id)}
                onSaved={() => saved({ id: contact_id, name })}
                onTyping={onTypingIn}
                onTyped={onTypedIn}
                takeTyped={() => typed.current.delete(contact_id)}
                onReplace={async (other) => {
                  const changed = await changeParties(
                    currentParties().map((party) =>
                      party.contact_id === contact_id ? { ...party, contact_id: other.id } : party,
                    ),
                    other,
                  );
                  if (changed) typed.current.delete(contact_id);
                }}
              />
            );
          })}
        </section>
      )}
    </>
  );
}

function RestrictedBuyer({
  dealId,
  party,
  onCheck,
  ref,
}: {
  dealId: string;
  party: Deal["parties"][number];
  onCheck: () => Promise<void>;
  ref: React.Ref<BuyerHandle>;
}) {
  const id = useId();
  const router = useRouter();
  const leaveFor = useLeaveSheetFor();
  const headingRef = useRef<HTMLHeadingElement>(null);
  function showParties() {
    const path = `/negocios/${dealId}`;
    if (window.location.pathname !== path) router.push(`${path}#participantes`);
    // After the page gives the focus back to what opened the sheet.
    else requestAnimationFrame(() => shownElement("#participantes")?.focus());
  }
  useImperativeHandle(ref, () => ({
    focus: () => headingRef.current?.focus(),
    async check() {
      headingRef.current?.focus();
      await onCheck();
    },
  }));
  return (
    <section aria-labelledby={id} className="space-y-1 rounded-lg border p-4">
      <h4 id={id} ref={headingRef} tabIndex={-1} className="text-sm font-semibold wrap-anywhere">
        {party.name}
      </h4>
      <RestrictedData party={party} onShowParties={() => leaveFor(showParties)} />
    </section>
  );
}
