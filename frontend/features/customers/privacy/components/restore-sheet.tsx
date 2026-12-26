"use client";

import { useQueryClient } from "@tanstack/react-query";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount, isStale } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormSheet, FormSheetFooter, useLateFailure, useSheetPlace } from "@/components/shared/form-sheet";
import { openRecordNotice } from "@/components/shared/lasting-notice";
import { SaveFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { customerOpenedBefore } from "@/features/customers/shared/components/opened-before";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { restoreContact, useRestorationPreview, type RemovedContact, type RestorationPreview } from "../api/use-privacy";

const unconfirmed = "Não deu para confirmar se o cliente foi restaurado. Confira em Clientes antes de tentar de novo.";
const isMissing = (error: unknown) => error instanceof ApiError && error.status === 404;

type Props = { contact: RemovedContact; onRestored: () => void };

export function RestoreSheet({ sheet, ...props }: Props & { sheet: SheetControl["sheet"] }) {
  return (
    <FormSheet title={`Restaurar ${props.contact.name}?`} noticeName="Restaurar cliente" startsAtTitle {...sheet}>
      <Restoration key={props.contact.id} {...props} />
    </FormSheet>
  );
}

function Restoration({ contact, onRestored }: Props) {
  const query = useRestorationPreview(contact.id);
  const [isGone, setIsGone] = useState(false);

  if (isGone || isMissing(query.error)) {
    return (
      <div className="space-y-4 text-sm">
        <h3 ref={focusOnMount} tabIndex={-1} className="text-base font-semibold">
          Não encontramos este cliente
        </h3>
        <p>Ele pode já ter sido restaurado, ou os dados dele podem ter sido apagados.</p>
        <SheetClose asChild>
          <Button className="h-11 md:h-9">Entendi</Button>
        </SheetClose>
      </div>
    );
  }
  if (!query.data) {
    if (!query.isError) return <LoadingRows rows={4} />;
    return (
      <ErrorState
        description="Não foi possível carregar o que volta com este cliente."
        retrying={query.isFetching}
        onRetry={() => void query.refetch()}
      />
    );
  }
  return <RestoreForm contact={contact} preview={query.data} onRestored={onRestored} onGone={() => setIsGone(true)} />;
}

function followUpsText({ follow_ups, late_follow_ups }: RestorationPreview) {
  if (follow_ups === 1) return `1 follow-up aberto volta para a Agenda${late_follow_ups === 1 ? ", já atrasado" : ""}.`;
  const late =
    late_follow_ups === 0
      ? ""
      : late_follow_ups === follow_ups
        ? ", todos já atrasados"
        : `, ${late_follow_ups} já ${late_follow_ups === 1 ? "atrasado" : "atrasados"}`;
  return `${follow_ups} follow-ups abertos voltam para a Agenda${late}.`;
}

function RestoreForm({ contact, preview, onRestored, onGone }: Props & { preview: RestorationPreview; onGone: () => void }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const placeOf = useSheetPlace();
  const saidLate = useLateFailure(unconfirmed, { recordId: contact.id });
  const [pending, setPending] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const { follow_ups, same_whatsapp } = preview;

  async function restore() {
    const askedOn = window.location.pathname;
    setFailure(undefined);
    setPending(true);
    try {
      await restoreContact(contact.id);
      saidLate.answered();
      const openRecord = () => router.push(`/clientes/${contact.id}`);
      toast.success(
        "Cliente restaurado.",
        window.location.pathname === askedOn
          ? { action: { label: "Abrir ficha", onClick: openRecord } }
          : openRecordNotice(customerOpenedBefore, openRecord),
      );
      if (placeOf() === "shown") onRestored();
      else if (placeOf() === "hidden") onGone();
      void queryClient.invalidateQueries({ queryKey: ["customers"], predicate: ({ queryKey }) => queryKey[1] !== "restoration" });
    } catch (error) {
      if (saidLate(error) || !(error instanceof Error)) return;
      if (isMissing(error)) onGone();
      else setFailure(error);
    } finally {
      setPending(false);
    }
  }

  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (!pending) void restore();
      }}
    >
      {failure &&
        (isStale(failure) ? (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>O cadastro mudou agora, e nada foi restaurado. Toque de novo em Restaurar.</FormAlert>
          </div>
        ) : (
          <SaveFailure error={failure} unconfirmed={unconfirmed} />
        ))}
      <div className="space-y-4 text-sm wrap-anywhere">
        <p>
          <strong className="font-semibold">Só faça isto se a pessoa não pediu para sair.</strong>
        </p>
        <p>O cadastro volta para as listas como estava, com o histórico e as etiquetas.</p>
        {contact.takes_a_request && <p>Ele volta para quem trouxe o cliente, que recebe um aviso.</p>}
        {follow_ups > 0 && <p>{followUpsText(preview)}</p>}
        {same_whatsapp.length > 0 && (
          <div className="space-y-2">
            <p>
              {same_whatsapp.length === 1 ? "Já existe outro cadastro" : "Já existem outros cadastros"} com o mesmo
              WhatsApp. Restaurar mesmo assim?
            </p>
            <ul>
              {same_whatsapp.map(({ id, name }) => (
                <li key={id}>
                  <Link
                    href={`/clientes/${id}`}
                    className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
                  >
                    {name}
                  </Link>
                </li>
              ))}
            </ul>
            <p>Se for a mesma pessoa, depois use “Unir com outro cadastro” na ficha.</p>
          </div>
        )}
      </div>
      <FormSheetFooter dirty={false} pending={pending} pendingLabel="Restaurando…">
        Restaurar
      </FormSheetFooter>
    </form>
  );
}
