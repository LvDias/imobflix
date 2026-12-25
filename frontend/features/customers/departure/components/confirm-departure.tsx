"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import Link from "next/link";
import { useEffect, useEffectEvent, useId, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { CodeField } from "@/components/shared/code-field";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, isUnconfirmed, useSheetRefused } from "@/components/shared/form-sheet";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { requiredField } from "@/components/shared/messages";
import { PasswordField } from "@/components/shared/password-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { leavePage } from "@/lib/api/send";
import { useDepartureStart, type DeparturePreview } from "../api/use-departure";
import { titleRef } from "./title-ref";

type CodeKind = "app" | "recovery";

const schemaOf = (codeKind?: CodeKind) =>
  z.object({
    current_password: z.string().min(1, requiredField),
    code: {
      none: z.string(),
      app: z.string().min(1, requiredField).regex(/^\d{6}$/, "Digite os 6 números do código."),
      recovery: z.string().trim().min(1, requiredField),
    }[codeKind ?? "none"],
  });

type Texts = {
  button: string;
  title: string;
  effect: string;
  submit: string;
  pending: string;
  // For who is already on another page, before the reason.
  notDone: string;
  // The answer was lost: where to see whether it was done.
  unsure: string;
  proof: { label: string; href: string };
  // Where the page goes when it is done, and when it had been done before.
  done: { path: string; notice: string };
  gone: { path: string; notice: string };
};

type Props = {
  // Without a member, the reader leaves.
  memberId?: string;
  preview: DeparturePreview;
  texts: Texts;
  // Reads the page again. False when it could not.
  onReread: () => Promise<boolean>;
};

const isRefusal = (error: unknown, status: number, code?: string) =>
  error instanceof ApiError && error.status === status && (!code || error.detail?.code === code);

// At 360 px the lists make a long page. Focus, and not an anchor: Next keeps hidden pages with the same ids.
export function GoToEnd() {
  return (
    <Button
      variant="link"
      className="h-11 px-0 md:hidden"
      onClick={({ currentTarget }) =>
        currentTarget.closest("[data-departure]")?.querySelector<HTMLElement>("[data-confirm]")?.focus()
      }
    >
      Ir para o fim da página
    </Button>
  );
}

// The last step of "Sair" and of "Remover". `changed` stays above the page until the next try.
export function ConfirmDeparture({
  children,
  changed: [changedText, unreadText],
  onReread,
  ...props
}: Props & { children: React.ReactNode; changed: [string, string] }) {
  const alertRef = useRef<HTMLDivElement>(null);
  const [change, setChange] = useState<string>();
  // What was on the page when the person asked: a read behind the sheet must not change what they confirm.
  const [asked, setAsked] = useState<Pick<Props, "preview" | "texts">>();
  const { isStarting } = useDepartureStart();
  const busyRef = useRef(false);
  const { sheet, show, landOn } = useSheet(titleRef);

  // Next keeps the page hidden after the person leaves: the password must not wait there.
  useEffect(() => () => setAsked(undefined), []);

  return (
    <div data-departure className="space-y-6">
      {change && (
        <div ref={alertRef} tabIndex={-1}>
          <FormAlert>{change}</FormAlert>
        </div>
      )}
      {children}
      <Button
        data-confirm
        variant="destructive"
        className="h-auto min-h-11 w-full whitespace-normal wrap-anywhere aria-disabled:opacity-50 md:w-auto"
        aria-disabled={isStarting}
        onClick={({ currentTarget }) => {
          if (isStarting) return;
          setChange(undefined);
          setAsked({ preview: props.preview, texts: props.texts });
          show(currentTarget);
        }}
      >
        {isStarting ? props.texts.pending : props.texts.button}
      </Button>
      {asked && (
        <FormSheet
          title={asked.texts.title}
          startsAtTitle
          {...sheet}
          onOpenChange={(open) => {
            if (!busyRef.current) sheet.onOpenChange(open);
          }}
        >
          <ConfirmForm
            {...props}
            {...asked}
            busyRef={busyRef}
            onChanged={async () => {
              const isRead = await onReread();
              setChange(isRead ? changedText : unreadText);
              landOn(() => alertRef.current);
              sheet.onOpenChange(false);
            }}
          />
        </FormSheet>
      )}
    </div>
  );
}

function ConfirmForm({
  memberId,
  preview,
  texts,
  busyRef,
  onChanged,
}: Omit<Props, "onReread"> & { busyRef: React.RefObject<boolean>; onChanged: () => Promise<void> }) {
  const id = useId();
  const here = useRef(false);
  const [failure, setFailure] = useState<Error>();
  // Only asked for when the API says that this person has the two steps on.
  const [codeKind, setCodeKind] = useState<CodeKind>();
  const { start, tellOtherTabs, checkOwnAccount, forgetInThisTab } = useDepartureStart();
  const form = useForm({
    resolver: zodResolver(schemaOf(codeKind)),
    defaultValues: { current_password: "", code: "" },
  });
  const { errors, isDirty, isSubmitting } = form.formState;
  const password = useWatch({ control: form.control, name: "current_password" });

  useLayoutEffect(() => {
    here.current = true;
    return () => {
      here.current = false;
    };
  }, []);

  const refused = useSheetRefused();
  // The answer was lost: what this tab kept of the customers goes with the sheet, which still says what happened.
  const mayBeDone = useRef(false);
  const forgetWithTheSheet = useEffectEvent(() => {
    if (mayBeDone.current) forgetInThisTab();
  });
  useEffect(() => () => forgetWithTheSheet(), []);

  // Who left cannot stay on any page of the account. Who removed somebody and went to another page may be typing there.
  function land(path: string, arrival: string | { warning: string }) {
    tellOtherTabs(!memberId);
    if (!memberId || here.current) return leavePage(path, arrival);
    forgetInThisTab(arrival);
  }

  async function fail(error: Error) {
    if (isRefusal(error, 404)) return land(texts.gone.path, { warning: texts.gone.notice });
    if (isUnconfirmed(error)) {
      if (!memberId) void checkOwnAccount();
      else {
        tellOtherTabs(false);
        mayBeDone.current = true;
        // The next page is a new document, and only this notice goes along.
        if (!here.current) return forgetInThisTab({ warning: texts.unsure });
      }
    }
    const isConflict = isRefusal(error, 409, "conflict");
    // The sheet does not close while sending: the person went to another page.
    if (!here.current) {
      const reason = isConflict ? "Algo mudou desde que você abriu a página. Confira de novo." : failureText(error);
      toast.error(isUnconfirmed(error) ? texts.unsure : `${texts.notDone} ${reason}`, lastingNotice);
      return;
    }
    refused();
    if (isConflict) {
      form.reset();
      return onChanged();
    }
    const isAskedForCode = !codeKind && isRefusal(error, 422) && (error as ApiError).detail?.field === "code";
    if (isAskedForCode) flushSync(() => setCodeKind("app"));
    else {
      // Nothing typed is left, so closing the sheet has nothing to ask.
      form.resetField("current_password");
      form.resetField("code");
    }
    if (!showFieldFailure(form, error)) setFailure(error);
  }

  const submit = (event: React.FormEvent) => form.handleSubmit(async ({ current_password, code }) => {
    if (busyRef.current) return;
    busyRef.current = true;
    setFailure(undefined);
    try {
      const departureId = await start({
        member_id: memberId ?? null,
        version: preview.version,
        current_password,
        ...(codeKind && { code }),
      });
      land(`${texts.done.path}/${departureId}`, texts.done.notice);
    } catch (error) {
      if (error instanceof Error) await fail(error);
    } finally {
      busyRef.current = false;
    }
  })(event);

  return (
    <form noValidate method="post" className="space-y-6" onSubmit={(event) => void submit(event)}>
      {failure &&
        (isUnconfirmed(failure) ? (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>
              <p>{texts.unsure}</p>
              <Link href={texts.proof.href} className="inline-flex min-h-11 items-center underline md:min-h-0">
                {texts.proof.label}
              </Link>
            </FormAlert>
          </div>
        ) : (
          <SaveFailure error={failure} />
        ))}
      <p id={`${id}-effect`} className="text-sm wrap-anywhere">
        {texts.effect} <strong className="font-semibold">Não dá para desfazer.</strong>
      </p>
      <FormField label="Senha atual" error={errors.current_password?.message}>
        {(control) => (
          <PasswordField
            {...control}
            {...form.register("current_password")}
            value={password}
            autoComplete="current-password"
            data-not-kept
            readOnly={isSubmitting}
          />
        )}
      </FormField>
      {codeKind && (
        <div className="space-y-2">
          <FormField
            key={codeKind}
            label={codeKind === "app" ? "Código do aplicativo" : "Código de recuperação"}
            help={
              codeKind === "app" ? "Cada código vale uma vez. Se acabou de usar um, espere o próximo." : undefined
            }
            error={errors.code?.message}
          >
            {(control) => {
              const props = {
                ...control,
                ...form.register("code"),
                autoComplete: "off",
                "data-not-kept": true,
                readOnly: isSubmitting,
              };
              return codeKind === "app" ? (
                <CodeField {...props} />
              ) : (
                <Input {...props} type="text" autoCapitalize="none" spellCheck={false} className="h-11 font-mono" />
              );
            }}
          </FormField>
          <Button
            type="button"
            variant="link"
            className="h-11 px-0"
            onClick={() => {
              if (isSubmitting) return;
              form.setValue("code", "");
              form.clearErrors("code");
              flushSync(() => setCodeKind(codeKind === "app" ? "recovery" : "app"));
              form.setFocus("code");
            }}
          >
            {codeKind === "app" ? "Usar um código de recuperação" : "Usar o código do aplicativo"}
          </Button>
        </div>
      )}
      <FormSheetFooter
        destructive
        dirty={isDirty && !isSubmitting}
        pending={isSubmitting}
        pendingLabel={texts.pending}
        describedBy={`${id}-effect`}
      >
        {texts.submit}
      </FormSheetFooter>
    </form>
  );
}
