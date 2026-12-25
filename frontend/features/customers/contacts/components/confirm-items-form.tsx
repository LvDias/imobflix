import { useEffectEvent, useLayoutEffect, useState } from "react";
import { useForm, useWatch } from "react-hook-form";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount, isTermsOutdated } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { passwordAgain, requiredField } from "@/components/shared/messages";
import { PasswordField } from "@/components/shared/password-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { useErasureItems, useErasureWrites, type ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { isRented, whileRented } from "@/features/customers/shared/components/erasure-status";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { WhatHappensToProperties } from "@/features/customers/shared/components/what-happens-to-properties";
import { ApiError } from "@/lib/api/client";

type Items = NonNullable<ReturnType<typeof useErasureItems>["data"]>;
type Props = {
  request: ErasureRequest;
  // The request ended, or left the list, with the sheet open.
  isOver: boolean;
  formId: string;
  finish: (id: string, notice: string) => void;
};

const unconfirmed = "Não deu para confirmar se a conferência foi registrada. Confira no pedido antes de tentar de novo.";
const changed = "O que será apagado mudou. Confira a lista e confirme de novo.";
const unread = "O que será apagado mudou. Não foi possível carregar a lista nova: digite a senha e tente de novo.";

const statusOf = (error: unknown) => (error instanceof ApiError ? error.status : undefined);

export function ConfirmItemsForm(props: Props) {
  const { request, isOver, formId } = props;
  const items = useErasureItems(request.contact_id);
  const [refusal, setRefusal] = useState<Error>();
  // What the person has read. Only this is sent.
  const [shown, setShown] = useState<Items>();
  // Each notice takes the focus again, also with the same words.
  const [notice, setNotice] = useState<{ text: string; count: number }>();
  const say = (text: string) => setNotice((last) => ({ text, count: (last?.count ?? 0) + 1 }));
  if (items.data && items.data !== shown) {
    if (shown && JSON.stringify(shown) !== JSON.stringify(items.data)) say(changed);
    setShown(items.data);
  }

  // The API would erase what is not on the screen. Nothing is sent again without another click.
  async function readWhatChanged() {
    const { isSuccess } = await items.refetch();
    say(isSuccess ? changed : unread);
  }

  const stopped = refusal ?? ([403, 404].includes(statusOf(items.error) ?? 0) ? items.error : null);
  function content() {
    if (isOver) return <Close />;
    if (stopped) {
      return (
        <>
          {statusOf(stopped) === 409 ? (
            <SaveFailure error={stopped} />
          ) : (
            <div ref={focusOnMount} data-slot="save-failure" tabIndex={-1}>
              <FormAlert>
                {statusOf(stopped) === 403 ? "Você não pode mais responder a este pedido." : "Não encontramos este cliente."}
              </FormAlert>
            </div>
          )}
          <Close />
        </>
      );
    }
    if (!shown) {
      if (!items.isError) return <LoadingRows rows={6} />;
      return (
        <ErrorState
          description="Não foi possível carregar o que será apagado."
          retrying={items.isFetching}
          onRetry={() => void items.refetch()}
        />
      );
    }
    return (
      <>
        {notice && (
          <div key={notice.count} ref={focusOnMount} tabIndex={-1}>
            <FormAlert>{notice.text}</FormAlert>
          </div>
        )}
        <Confirm {...props} shown={shown} onChanged={readWhatChanged} onRefused={setRefusal} />
      </>
    );
  }
  return (
    <div id={formId} className="space-y-6">
      {content()}
    </div>
  );
}

function Close() {
  return (
    <SheetClose asChild>
      <Button variant="outline" className="h-11 w-full md:h-9 md:w-auto">
        Fechar
      </Button>
    </SheetClose>
  );
}

function Confirm({
  request,
  formId,
  finish,
  shown,
  onChanged,
  onRefused,
}: Props & { shown: Items; onChanged: () => Promise<void>; onRefused: (error: Error) => void }) {
  const { confirmItems } = useErasureWrites();
  const saidLate = useLateFailure(unconfirmed);
  const [failure, setFailure] = useState<Error>();
  const form = useForm({ defaultValues: { current_password: "" } });
  const { errors, isDirty, isSubmitting } = form.formState;
  const password = useWatch({ control: form.control, name: "current_password" });
  // The term is over: only an answer about a closed deal, or a rental in force, still holds it.
  const erasesNow = !request.waits_for_answer && !isRented(request);
  const isEmpty = Object.values(shown).every((list) => list.length === 0);

  // What confirms does not wait on a page left behind.
  const forgetPassword = useEffectEvent(() => form.reset());
  useLayoutEffect(() => () => forgetPassword(), []);

  const submit = form.handleSubmit(async ({ current_password }) => {
    setFailure(undefined);
    try {
      await confirmItems(request.contact_id, current_password, shown);
    } catch (error) {
      if (saidLate(error) || !(error instanceof Error)) return;
      form.setValue("current_password", "");
      const newTerms = isTermsOutdated(error);
      if (newTerms) form.setError("current_password", { message: passwordAgain });
      if (showFieldFailure(form, error)) return;
      const status = statusOf(error);
      if (error instanceof ApiError && error.detail?.code === "conflict") return await onChanged();
      if (status === 404 || status === 409 || (status === 403 && !newTerms)) return onRefused(error);
      return setFailure(error);
    }
    finish(request.id, erasesNow ? "Confirmado. Os dados são apagados em seguida." : "Confirmado. Nada foi apagado ainda.");
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {failure && <SaveFailure error={failure} unconfirmed={unconfirmed} />}
      <div className="space-y-4 text-sm wrap-anywhere">
        <p>
          Pedido para apagar todos os dados do cliente{request.contact_name && `, ${request.contact_name}`}, feito em{" "}
          {formatDay(localDateTime(request.created_at).date)}. Desde então, mudou o que sai dos imóveis junto com ele.
        </p>
        {isEmpty ? (
          <p>Hoje, nenhum imóvel, autorização ou arquivo de locação sai junto.</p>
        ) : (
          <WhatHappensToProperties id={`${formId}-properties`} preview={shown} />
        )}
        <p id={`${formId}-effect`}>
          {erasesNow ? (
            <strong className="font-semibold">
              Ao confirmar, todos os dados do cliente são apagados em seguida. Não dá para desfazer.
            </strong>
          ) : isRented(request) ? (
            whileRented
          ) : (
            "Falta também responder sobre o negócio fechado. Até lá, nada é apagado."
          )}
        </p>
      </div>
      <FormField label="Senha atual" error={errors.current_password?.message}>
        {(control) => (
          <PasswordField
            {...control}
            {...form.register("current_password", { validate: (value) => value !== "" || requiredField })}
            value={password}
            autoComplete="current-password"
            readOnly={isSubmitting}
          />
        )}
      </FormField>
      <FormSheetFooter
        destructive={erasesNow}
        dirty={isDirty}
        pending={isSubmitting}
        pendingLabel="Enviando…"
        describedBy={["", "-authorizations", "-rentals", "-files"]
          .map((part) => `${formId}-properties${part}`)
          .concat(`${formId}-effect`)
          .join(" ")}
      >
        {erasesNow ? "Confirmar e apagar" : "Confirmar"}
      </FormSheetFooter>
    </form>
  );
}
