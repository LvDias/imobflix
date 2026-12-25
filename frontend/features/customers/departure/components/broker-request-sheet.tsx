"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useId, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { focusOnMount } from "@/components/shared/failure-text";
import { ErrorState } from "@/components/shared/error-state";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { requiredField } from "@/components/shared/messages";
import { PasswordField } from "@/components/shared/password-field";
import { showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { Textarea } from "@/components/ui/textarea";
import { erasedIds } from "@/features/customers/shared/api/use-erasures";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { copyMayTake } from "@/features/customers/shared/components/erasure-status";
import { erasedPropertiesParts, useShownItems } from "@/features/customers/shared/components/use-shown-items";
import { WhatHappensToProperties } from "@/features/customers/shared/components/what-happens-to-properties";
import { text } from "@/features/customers/shared/schemas/text";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { useBrokerRequestWrites, type BrokerRequest } from "../api/use-record";
import { copyErased } from "./departure-texts";
import { UnsureFailure } from "./unsure-failure";

export type BrokerRequestAction = "erase" | "refuse" | "solve";
type Props = {
  action: BrokerRequestAction;
  request: BrokerRequest;
  isOver: boolean;
  // The list could not be read again: the place of the customer may be an old one.
  isListUnread: boolean;
  waitForAnswer: (waits: boolean) => void;
  onDone: () => void;
};

const unsure = "Não deu para confirmar se a resposta foi registrada. Confira na lista antes de tentar de novo.";
const movedText = "A situação deste cliente mudou enquanto esta página estava aberta, e nada foi apagado. Leia de novo o que será apagado.";
const termEndedText = "A cópia deste cliente foi apagada pelo prazo enquanto esta página estava aberta, e a sua resposta não foi registrada. Leia de novo o que será apagado.";
const unreadText = "A situação deste cliente mudou, e nada foi apagado. Não foi possível ver como ela ficou. Feche e abra o pedido de novo.";
const words = {
  erase: { send: "Apagar dados", sending: "Apagando…", done: "Pedido para apagar aceito." },
  refuse: { send: "Recusar pedido", sending: "Recusando…", done: "Pedido recusado." },
  solve: { send: "Já resolvi", sending: "Enviando…", done: "Pedido resolvido." },
};

const schemaOf = (action: BrokerRequestAction) =>
  z.object({
    reason: text(500).refine((reason) => action !== "refuse" || reason !== "", "Escreva o motivo."),
    current_password: z.string().min(action === "erase" ? 1 : 0, requiredField),
  });

export function BrokerRequestSheet({ sheet, ...props }: Props & { sheet: SheetControl["sheet"] }) {
  const { customer_name } = props.request;
  const titles = {
    erase: `Apagar os dados de ${customer_name}?`,
    refuse: `Recusar o pedido de ${customer_name}?`,
    solve: "Marcar como resolvido?",
  };
  return (
    <FormSheet title={titles[props.action]} startsAtTitle {...sheet}>
      <AnswerForm {...props} />
    </FormSheet>
  );
}

function Effect({ action, request }: Pick<Props, "action" | "request">) {
  const { data: user } = useCurrentUser();
  const broker = request.broker_name ?? "o corretor";
  const final = <strong className="font-semibold">Não dá para desfazer.</strong>;
  if (action === "solve") return <>O nome do cliente e o que corrigir saem desta lista. {final}</>;
  if (action === "refuse") {
    return (
      <>
        Nada é apagado por este pedido{request.is_copy_erased && ", e a pessoa continua nos imóveis e nas autorizações"}.{" "}
        {final}
      </>
    );
  }
  // Also true of a held customer: nothing is erased before the copy.
  const waits = request.waits_for_property_copy && (
    <>
      {" "}
      <strong className="font-semibold">
        Se você concordar, o pedido espera: a imobiliária guarda a única cópia de um imóvel que saiu com{" "}
        {request.broker_name ?? "um corretor"}, e os dados só são apagados depois que a cópia para o corretor for feita.
      </strong>{" "}
      {copyMayTake}
    </>
  );
  if (request.is_copy_erased) {
    return (
      <>
        {copyErased} O imóvel que é só dela perde os dados, as fotos e os arquivos, e a autorização que só ela deu é
        apagada. Se um negócio fechado ainda exige os dados, isso acontece no fim do prazo dele. Os dados que foram com {broker} não mudam. {final}{waits}
      </>
    );
  }
  const properties =
    user?.properties_enabled &&
    "O cliente sai também dos imóveis e das autorizações. O imóvel que é só dele perde os dados, as fotos e os arquivos, e a autorização que só ele deu é apagada. ";
  if (request.place === "left") {
    return (
      <>
        A cópia que ficou na imobiliária é apagada, menos o que um negócio fechado exige. {properties}Os dados que foram com{" "}
        {broker} não mudam. {final}{waits}
      </>
    );
  }
  return (
    <>
      Todos os dados do cliente são apagados, menos o que um negócio fechado exige, e não vão para {broker} no fim da
      retenção. {properties}Não há prazo para contestar. Até o pedido ser aplicado, dá para cancelar em Pedidos para apagar dados.{" "}
      <strong className="font-semibold">Depois, não dá para desfazer.</strong>
      {waits}
    </>
  );
}

function AnswerForm({ action, request, isOver, isListUnread, waitForAnswer, onDone }: Props) {
  const { answer, reload } = useBrokerRequestWrites();
  const { query, shown: items, isEmpty, notice, readWhatChanged } = useShownItems(request.contact_id, action === "erase");
  const id = useId();
  const isLate = useLateFailure(unsure);
  const [failure, setFailure] = useState<Error>();
  const [isDone, setDone] = useState(false);
  const [shown, setShown] = useState(request);
  const [moved, setMoved] = useState<string>();
  const form = useForm({
    resolver: zodResolver(schemaOf(action)),
    defaultValues: { reason: "", current_password: "" },
  });
  const { errors, isDirty, isSubmitting } = form.formState;
  const password = useWatch({ control: form.control, name: "current_password" });

  // The hold or the term ended with the sheet open: another thing would be erased, so the person reads it and clicks again.
  const hasMoved =
    shown.place !== request.place ||
    shown.is_copy_erased !== request.is_copy_erased ||
    shown.waits_for_property_copy !== request.waits_for_property_copy;
  if (action === "erase" && hasMoved && !isOver && !isSubmitting && !isDone) {
    setShown(request);
    setMoved(request.is_copy_erased && !shown.is_copy_erased ? termEndedText : movedText);
  }
  const { setValue } = form;
  // What moved asks to read everything again, so it speaks also for the lists.
  const said = moved ?? (notice && (isListUnread ? unreadText : notice.text));
  useEffect(() => {
    if (moved || notice) setValue("current_password", "");
  }, [moved, notice, setValue]);

  const submit = form.handleSubmit(async ({ reason, current_password }) => {
    setFailure(undefined);
    setMoved(undefined);
    waitForAnswer(true);
    try {
      await answer(request.id, {
        answer: action === "refuse" ? "refused" : "done",
        ...(action === "refuse" && { reason }),
        ...(action === "erase" && { current_password, saw_held: request.place === "held", ...(items && erasedIds(items)) }),
      });
    } catch (error) {
      form.setValue("current_password", "");
      const isShown = showFieldFailure(form, error);
      // The request may be over, or the answer recorded and lost.
      const isMoved = action === "erase" && error instanceof ApiError && error.detail?.code === "conflict";
      // The place of the customer, or what leaves of the properties.
      if (isMoved) await Promise.all([reload(), readWhatChanged()]);
      else if (!isShown) void reload();
      if (isLate(error) || isShown || isMoved) return;
      if (error instanceof Error) setFailure(error);
      return;
    }
    setDone(true);
    toast.success(
      action === "erase" && request.waits_for_property_copy
        ? "Pedido aceito. Os dados são apagados depois que a cópia for feita."
        : words[action].done,
    );
    await reload();
    // An answer that is late must not close the sheet of another request.
    if (document.getElementById(id)) onDone();
  });

  if (isOver && !isSubmitting && !isDone) {
    return (
      <div className="space-y-6">
        {failure && <UnsureFailure error={failure} unsure={unsure} />}
        <div ref={failure ? undefined : focusOnMount} tabIndex={-1}>
          <FormAlert>Este pedido não está mais aberto.</FormAlert>
        </div>
        <SheetClose asChild>
          <Button variant="outline" className="h-11 w-full md:h-9 md:w-auto">
            Fechar
          </Button>
        </SheetClose>
      </div>
    );
  }

  if (action === "erase" && !items) {
    if (!query.isError) return <LoadingRows rows={6} />;
    return (
      <ErrorState
        description="Não foi possível carregar o que será apagado."
        retrying={query.isFetching}
        onRetry={() => void query.refetch()}
      />
    );
  }

  return (
    <form id={id} noValidate className="space-y-6" onSubmit={submit}>
      {failure && <UnsureFailure error={failure} unsure={unsure} />}
      {said && (
        <div key={`${notice?.count} ${said}`} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{said}</FormAlert>
        </div>
      )}
      <p id={`${id}-effect`} className="text-sm wrap-anywhere">
        <Effect action={action} request={request} />
      </p>
      {items && !isEmpty && (
        <div className="space-y-4 text-sm wrap-anywhere">
          <WhatHappensToProperties id={`${id}-properties`} preview={items} />
        </div>
      )}
      {action === "refuse" && (
        <FormField
          label="Motivo"
          help="Fica registrado na imobiliária. Não escreva CPF, telefone ou renda do cliente."
          error={errors.reason?.message}
        >
          {(control) => <Textarea {...control} {...form.register("reason")} rows={4} readOnly={isSubmitting} />}
        </FormField>
      )}
      {action === "erase" && (
        <FormField label="Senha atual" error={errors.current_password?.message}>
          {(control) => (
            <PasswordField
              {...control}
              {...form.register("current_password")}
              value={password}
              autoComplete="current-password"
              readOnly={isSubmitting}
            />
          )}
        </FormField>
      )}
      <FormSheetFooter
        destructive={action === "erase"}
        dirty={isDirty}
        pending={isSubmitting}
        pendingLabel={words[action].sending}
        describedBy={`${id}-effect ${erasedPropertiesParts(`${id}-properties`)}`}
      >
        {words[action].send}
      </FormSheetFooter>
    </form>
  );
}
