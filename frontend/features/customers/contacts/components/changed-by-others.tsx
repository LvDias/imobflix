"use client";

import { History } from "lucide-react";
import { useState } from "react";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { documentLabels } from "@/components/shared/document-number";
import { failureText, focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { useRemovalLanding } from "@/components/shared/focus-next";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { useRowNote, useRows } from "@/components/shared/record-rows";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { toast } from "sonner";
import { useOwnershipWrites, type DataBlock, type Origin } from "@/features/customers/shared/api/use-ownership";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { ApiError } from "@/lib/api/client";
import type { Contact } from "../api/use-contacts";
import { taxDocumentType } from "./data-forms";

type Change = Origin["changed_by_others"][number];

const notKept = "Não há mais um valor seu guardado para este dado. Ele fica disponível por 30 dias.";

export function dataName(block: DataBlock, contact: Contact) {
  if (block === "document") return `o ${documentLabels[taxDocumentType(contact)]}`;
  return {
    name: contact.contact_type === "company" ? "o nome da empresa" : "o nome",
    whatsapp: "o WhatsApp",
    email: "o e-mail",
    rg: "o RG e o órgão emissor",
    address: "o endereço",
    birth_date: "o nascimento",
    marital_status: "o estado civil",
    profession: "a profissão",
  }[block];
}

function keptUntil(changedAt: string) {
  const day = new Date(localDateTime(changedAt).date);
  day.setUTCDate(day.getUTCDate() + 30);
  return formatDay(day.toISOString().slice(0, 10));
}

export const changesOf = (contact: Contact, blocks: DataBlock[]) =>
  contact.origin?.changed_by_others.filter(({ block }) => blocks.includes(block)) ?? [];

export function ChangedByOthers({
  contact,
  blocks,
  headingId,
  onRestored,
}: {
  contact: Contact;
  blocks: DataBlock[];
  headingId: string;
  onRestored?: () => void;
}) {
  const [failure, setFailure] = useState<{ text: string }>();
  const changes = changesOf(contact, blocks);
  const rows = useRows();
  useRowNote(changes.length > 0 && "Mudado por outra pessoa", true);
  // A hidden alert takes no focus: the row opens together with it.
  function fail(next: { text: string } | undefined) {
    setFailure(next);
    if (next) rows?.toggle(headingId, true);
  }
  return (
    <>
      {failure && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{failure.text}</FormAlert>
        </div>
      )}
      {changes.length > 0 && (
        <Alert role="note">
          <History aria-hidden />
          <AlertDescription className="w-full max-w-none min-w-0 justify-items-stretch text-foreground">
            <ul className="space-y-4">
              {changes.map((change) => (
                <ChangedItem
                  key={change.block}
                  contact={contact}
                  change={change}
                  headingId={headingId}
                  onFailure={fail}
                  onRestored={onRestored}
                />
              ))}
            </ul>
          </AlertDescription>
        </Alert>
      )}
    </>
  );
}

function ChangedItem({
  contact,
  change: { block, changed_at },
  headingId,
  onFailure,
  onRestored,
}: {
  contact: Contact;
  change: Change;
  headingId: string;
  onFailure: (failure: { text: string } | undefined) => void;
  onRestored?: () => void;
}) {
  const landingRef = useRemovalLanding();
  const { restore } = useOwnershipWrites();
  const [pending, setPending] = useState(false);
  const data = dataName(block, contact);

  async function confirm() {
    if (pending) return;
    landingRef.current = document.getElementById(headingId);
    onFailure(undefined);
    setPending(true);
    try {
      await restore(contact, block);
      onRestored?.();
      toast.success("Seu valor voltou.");
    } catch (error) {
      const conflict = error instanceof ApiError && error.status === 409;
      if (conflict) onFailure({ text: error.detail?.code === "refused" ? notKept : "O cadastro mudou. Confira e tente de novo." });
      else if (error instanceof Error) {
        const doubt = maybeDone(error, "o seu valor voltou", "confira este dado antes de repetir");
        onFailure({ text: isUnconfirmed(error) ? doubt : failureText(error) });
      }
    }
    setPending(false);
  }

  return (
    <li className="space-y-2">
      <p>
        Outra pessoa alterou {data} em {formatDay(localDateTime(changed_at).date)}. Até {keptUntil(changed_at)}, você pode voltar
        ao valor que tinha preenchido.
      </p>
      <ConfirmDialog
        trigger={
          <Button
            variant="outline"
            className="h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-fit"
            aria-disabled={pending}
            aria-label={pending ? `Voltando…: ${data}` : `Voltar ao meu valor: ${data}`}
          >
            {pending ? "Voltando…" : "Voltar ao meu valor"}
          </Button>
        }
        title="Voltar ao seu valor?"
        description={`Vamos trocar ${data} pelo último valor que você preencheu. Não dá para mostrar esse valor antes, e o atual não fica guardado.`}
        confirmLabel="Voltar ao meu valor"
        destructive={false}
        onConfirm={() => void confirm()}
        headingRef={landingRef}
      />
    </li>
  );
}
