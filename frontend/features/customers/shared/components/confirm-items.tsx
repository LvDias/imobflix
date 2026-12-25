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
import { ApiError } from "@/lib/api/client";
import { useErasureWrites } from "../api/use-erasures";
import { LoadingRows } from "./loading-rows";
import { erasedPropertiesParts, useShownItems } from "./use-shown-items";
import { WhatHappensToProperties } from "./what-happens-to-properties";

type Items = NonNullable<ReturnType<typeof useShownItems>["shown"]>;
type Props = {
  contactId: string;
  // Who, and since when what leaves of the properties changed.
  intro: React.ReactNode;
  // What confirming does, read by the button.
  effect: React.ReactNode;
  erasesNow: boolean;
  // When the answer is lost.
  unconfirmed: string;
  // It ended, or left the list, with the sheet open.
  isOver: boolean;
  over?: React.ReactNode;
  formId: string;
  onConfirmed: () => void;
};

const statusOf = (error: unknown) => (error instanceof ApiError ? error.status : undefined);

// More would leave of the properties than what was confirmed, so nothing is erased before somebody confirms it again.
export function ConfirmItems(props: Props) {
  const { contactId, isOver, over, formId } = props;
  const { query: items, shown, isEmpty, notice, readWhatChanged } = useShownItems(contactId);
  const [refusal, setRefusal] = useState<Error>();
  // Confirming takes it out of the list before the answer is told.
  const [isSending, setSending] = useState(false);

  const stopped = refusal ?? ([403, 404].includes(statusOf(items.error) ?? 0) ? items.error : null);
  function content() {
    if (isOver && !isSending) {
      return (
        <>
          {over}
          <Close />
        </>
      );
    }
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
        <Confirm
          {...props}
          shown={shown}
          isEmpty={isEmpty}
          notice={notice}
          onSending={setSending}
          onChanged={readWhatChanged}
          onRefused={setRefusal}
        />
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
  contactId,
  intro,
  effect,
  erasesNow,
  unconfirmed,
  formId,
  onConfirmed,
  shown,
  isEmpty,
  notice,
  onSending,
  onChanged,
  onRefused,
}: Props & {
  shown: Items;
  isEmpty: boolean;
  notice: ReturnType<typeof useShownItems>["notice"];
  onSending: (isSending: boolean) => void;
  onChanged: () => Promise<void>;
  onRefused: (error: Error) => void;
}) {
  const { confirmItems } = useErasureWrites();
  const saidLate = useLateFailure(unconfirmed);
  const [failure, setFailure] = useState<Error>();
  const form = useForm({ defaultValues: { current_password: "" } });
  const { errors, isDirty, isSubmitting } = form.formState;
  const password = useWatch({ control: form.control, name: "current_password" });

  // What confirms does not wait on a page left behind. The sending goes on, so the rest of the form stays.
  const forgetPassword = useEffectEvent(() => form.resetField("current_password"));
  useLayoutEffect(() => () => forgetPassword(), []);

  // Who typed it had read the earlier list: no click confirms the new one before the password is typed again.
  const { setValue } = form;
  useLayoutEffect(() => {
    if (notice) setValue("current_password", "");
  }, [notice, setValue]);

  const submit = form.handleSubmit(async ({ current_password }) => {
    setFailure(undefined);
    onSending(true);
    try {
      await confirmItems(contactId, current_password, shown);
    } catch (error) {
      onSending(false);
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
    onConfirmed();
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {failure && <SaveFailure error={failure} unconfirmed={unconfirmed} />}
      <div className="space-y-4 text-sm wrap-anywhere">
        <p>{intro}</p>
        {isEmpty ? (
          <p>Hoje, nenhum imóvel, autorização ou arquivo de locação sai junto.</p>
        ) : (
          <WhatHappensToProperties id={`${formId}-properties`} preview={shown} />
        )}
        <p id={`${formId}-effect`}>{effect}</p>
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
        describedBy={`${erasedPropertiesParts(`${formId}-properties`)} ${formId}-effect`}
      >
        {erasesNow ? "Confirmar e apagar" : "Confirmar"}
      </FormSheetFooter>
    </form>
  );
}
