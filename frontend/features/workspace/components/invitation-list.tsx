"use client";

import { useEffect, useRef } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { isFocusAround } from "@/components/shared/focus-next";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { dropDoubt, leavesWithAccess, sayDoubt } from "@/components/shared/lasting-notice";
import { staleVersion } from "@/components/shared/messages";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { ApiError } from "@/lib/api/client";
import {
  isEmailNotSent,
  isStale,
  useCancelInvitation,
  useReloadPeople,
  useResendInvitation,
  type Invitation,
} from "../api/use-people";
import { roles } from "./roles";

const dateFormat = new Intl.DateTimeFormat("pt-BR", { timeZone: "America/Sao_Paulo", dateStyle: "short" });

type Shared = {
  isOwner: boolean;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  onGone: () => void;
};

export function InvitationList({
  invitations,
  caption,
  ...shared
}: Shared & { invitations: Invitation[]; caption: string }) {
  return (
    <>
      <Card className="hidden py-0 md:block">
        <Table>
          <TableCaption className="sr-only">{caption}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead>E-mail</TableHead>
              <TableHead>Papel</TableHead>
              <TableHead>Validade</TableHead>
              <TableHead>
                <span className="sr-only">Ações</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {invitations.map((invitation) => (
              <TableRow key={invitation.id} className="h-13">
                <TableCell className="break-all whitespace-normal">{invitation.email}</TableCell>
                <TableCell>
                  <Badge variant="secondary">{purposeOf(invitation)}</Badge>
                </TableCell>
                <TableCell className="whitespace-normal tabular-nums">
                  {validity(invitation)}
                  <StaysNote invitation={invitation} />
                </TableCell>
                <TableCell>
                  <div className="flex justify-end gap-2">
                    <InvitationActions invitation={invitation} {...shared} />
                  </div>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Card>

      <ul className="flex flex-col gap-3 md:hidden">
        {invitations.map((invitation) => (
          <li key={invitation.id}>
            <Card className="gap-2 p-4">
              <div className="flex items-start justify-between gap-2 large-text:flex-wrap">
                <p className="font-semibold break-all">{invitation.email}</p>
                <Badge variant="secondary">{purposeOf(invitation)}</Badge>
              </div>
              <p className="text-sm text-muted-foreground tabular-nums">
                {validity(invitation)}
                <StaysNote invitation={invitation} />
              </p>
              <div className="flex flex-wrap gap-2">
                <InvitationActions invitation={invitation} {...shared} />
              </div>
            </Card>
          </li>
        ))}
      </ul>
    </>
  );
}

const purposeOf = ({ role }: Invitation) => (role ? roles[role].label : "Para criar conta");

// The API never tells that it was used: it would say whether that e-mail has an account.
function StaysNote({ invitation: { kind } }: { invitation: Invitation }) {
  if (kind !== "own_account") return null;
  return <span className="block text-xs text-muted-foreground">Fica aqui até ser cancelado. Não sabemos avisar se já foi usado.</span>;
}

function validity({ is_expired, expires_at }: Invitation) {
  return is_expired ? "Expirado" : `Expira em ${dateFormat.format(new Date(expires_at))}`;
}

function InvitationActions({ invitation, isOwner, headingRef, onGone }: Shared & { invitation: Invitation }) {
  const reload = useReloadPeople();
  const resend = useResendInvitation(invitation.id);
  const cancel = useCancelInvitation(invitation.id);
  const busy = resend.isPending || cancel.isPending || cancel.isSuccess;
  const focusAfterRemoval = useRef<() => void>(undefined);
  const buttonClass = "h-11 md:h-9";

  useEffect(() => () => focusAfterRemoval.current?.(), []);

  // One doubt of each action: the other one answers nothing about it.
  const resendKey = `resend-${invitation.id}`;
  const cancelKey = `cancel-${invitation.id}`;

  const fail = (failure: Error, key: string) => {
    if (isStale(failure)) {
      dropDoubt(key);
      toast.error(staleVersion, { duration: 10_000, action: { label: "Recarregar", onClick: reload } });
    } else if (failure instanceof ApiError && failure.status === 404) {
      dropDoubt(key);
      focusAfterRemoval.current = onGone;
      toast.error("Este convite já foi usado ou cancelado.");
    } else toast.error(failureText(failure));
  };

  // With the promise, and not the callbacks of `mutate`, the answer is also said to whoever already left the page.
  const resendInvitation = async () => {
    if (busy) return;
    try {
      await resend.mutateAsync(undefined);
      dropDoubt(resendKey);
      toast.success("Convite reenviado. O link anterior não vale mais.");
    } catch (failure) {
      if (!(failure instanceof Error)) return;
      if (isEmailNotSent(failure)) {
        dropDoubt(resendKey);
        toast.error("O e-mail não foi enviado e o link anterior não vale mais. Reenvie o convite.");
      } else if (isUnconfirmed(failure)) {
        const next = "confira em Convites pendentes se a validade mudou e, antes de repetir, pergunte se o e-mail chegou";
        leavesWithAccess(sayDoubt(resendKey, maybeDone(failure, `o convite para ${invitation.email} foi reenviado`, next)));
      } else fail(failure, resendKey);
    }
  };

  const cancelInvitation = async () => {
    if (busy) return;
    try {
      await cancel.mutateAsync(undefined);
      focusAfterRemoval.current = onGone;
      dropDoubt(cancelKey);
      toast.success("Convite cancelado.");
    } catch (failure) {
      if (!(failure instanceof Error)) return;
      if (!isUnconfirmed(failure)) return fail(failure, cancelKey);
      // If it was cancelled, the list that is read again takes the row away, with the focus in it.
      focusAfterRemoval.current = () => {
        if (isFocusAround(document.body)) onGone();
      };
      const next = "confira em Convites pendentes: se ele ainda estiver lá, cancele de novo";
      // It also leaves the list when it is accepted. The one to create an own account never opens this one.
      const joined = invitation.kind === "member" ? ". Se saiu, veja em Pessoas na conta se a pessoa entrou" : "";
      leavesWithAccess(sayDoubt(cancelKey, maybeDone(failure, `o convite para ${invitation.email} foi cancelado`, next + joined)));
    }
  };

  return (
    <>
      {(isOwner || invitation.role !== "finance") && (
        <Button
          variant="outline"
          className={buttonClass}
          aria-disabled={busy}
          aria-label={`${resend.isPending ? "Reenviando…" : "Reenviar"} convite para ${invitation.email}`}
          onClick={() => void resendInvitation()}
        >
          {resend.isPending ? "Reenviando…" : "Reenviar"}
        </Button>
      )}
      <ConfirmDialog
        trigger={
          <Button
            variant="outline"
            className={buttonClass}
            aria-disabled={busy}
            aria-label={`Cancelar convite para ${invitation.email}`}
          >
            Cancelar convite
          </Button>
        }
        title="Cancelar o convite?"
        description={`O link enviado para ${invitation.email} deixará de funcionar.`}
        confirmLabel="Cancelar convite"
        cancelLabel="Voltar"
        onConfirm={() => void cancelInvitation()}
        headingRef={headingRef}
      />
    </>
  );
}
