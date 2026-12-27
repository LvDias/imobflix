"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRouter } from "next/navigation";
import { useEffect, useEffectEvent, useId, useLayoutEffect, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast, type ExternalToast } from "sonner";
import { z } from "zod";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount, isTermsOutdated } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, isUnconfirmed, lateText, useLateFailure, useSheetPlace } from "@/components/shared/form-sheet";
import { lastingNotice, openRecordNotice } from "@/components/shared/lasting-notice";
import { passwordAgain, requiredField } from "@/components/shared/messages";
import { WithoutNetwork } from "@/components/shared/offline-notice";
import { PasswordField } from "@/components/shared/password-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { shownElement } from "@/components/shared/shown-element";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { Textarea } from "@/components/ui/textarea";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import {
  useErasurePreview,
  useErasures,
  useErasureWrites,
  type ErasureRequest,
  type ErasureTarget,
} from "../api/use-erasures";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { refusalOf } from "@/components/shared/use-refused-record";
import { text } from "../schemas/text";
import { formatDay } from "./dates";
import { customerOpenedBefore } from "./opened-before";
import { erasureHeadingId } from "./erasure-status";
import { FileField } from "./file-field";
import { LoadFailure } from "./load-failure";
import { LoadingRows } from "./loading-rows";
import { MemberName } from "./member-name";
import type { Person } from "./privacy-slots";
import { useIsWaitingForNetwork } from "./refresh-notice";
import type { OnTyped } from "./use-lost-documents";
import type { SheetControl } from "./use-sheet";

type Preview = components["schemas"]["AnonymizationPreviewDto"];
type Retained = { closed_on: string; allowed_on: string; of_rental: boolean };
type Asked = {
  contact: Person;
  // Who brought the customer, when the page knows.
  brokerId?: string;
  // Without it, the whole customer; `children` then says what is erased.
  item?: { target: ErasureTarget; name: string };
  // Out of the lists: there is no record to open, merge or remove.
  isRemoved?: boolean;
  children?: (id: string, preview: Preview) => React.ReactNode;
  // For who takes the sheet away.
  onTyped?: OnTyped;
};

const schema = z.object({
  reason: text(500).refine((reason) => reason !== "", "Diga por que os dados serão apagados."),
  file: z.custom<File | null>(),
  current_password: z.string().min(1, requiredField),
});

const unconfirmed = (isRemoved?: boolean) =>
  `Não deu para confirmar se o pedido foi enviado. Confira ${isRemoved ? "em Pedidos para apagar dados" : "na ficha"} antes de tentar de novo.`;
const removedOpenedBefore = "É de um cliente removido que você abriu antes.";

function noticeElsewhere(description: string, openRecord?: () => void): ExternalToast {
  if (openRecord) return openRecordNotice(`${description} ${customerOpenedBefore}`.trim(), openRecord);
  return { ...lastingNotice, description: `${description} ${removedOpenedBefore}`.trim() };
}

const changed = "Mudou o prazo ou o que será apagado. Confira antes de enviar.";
const changedOnSending = "O que será apagado mudou. Confira a lista e confirme de novo.";
const unread = "O que será apagado mudou. Não foi possível carregar a lista nova: digite a senha e tente de novo.";
const withoutNetwork = "Sem conexão. Dá para enviar quando a internet voltar.";

// The API refuses another request without the document after one that was contested and did not erase.
const needsDocument = (requests: ErasureRequest[]) =>
  requests.some(({ status, contested_at }) => contested_at && (status === "fallen" || status === "cancelled"));

export function AskErasureSheet({ control, ...asked }: Asked & { control: SheetControl }) {
  const { sheet, landOn } = control;
  return (
    <FormSheet title="Pedir para apagar dados" startsAtTitle {...sheet}>
      <Ask
        key={JSON.stringify([asked.contact.id, asked.item?.target])}
        {...asked}
        onDone={(id) => {
          if (!asked.isRemoved) landOn(() => document.getElementById(erasureHeadingId(id)));
          sheet.onOpenChange(false);
        }}
      />
    </FormSheet>
  );
}

function Notice({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="space-y-4 text-sm">
      <h3 ref={focusOnMount} tabIndex={-1} className="text-base font-semibold">
        {title}
      </h3>
      <p>{children}</p>
      <SheetClose asChild>
        <Button className="h-11 md:h-9">Entendi</Button>
      </SheetClose>
    </div>
  );
}

type AskProps = Asked & { onDone: (id: string) => void };

function Ask(props: AskProps) {
  const openingId = useId();
  return (
    <div id={openingId}>
      <AskSteps {...props} openingId={openingId} />
    </div>
  );
}

function AskSteps(props: AskProps & { openingId: string }) {
  const { id } = props.contact;
  const preview = useErasurePreview(id, !props.item);
  const earlier = useErasures({ contact_id: id });
  const [retained, setRetained] = useState<Retained>();
  // What the form shows while the page that came back reads again. Nothing is sent before the new reading.
  const [seen, setSeen] = useState<Preview>();
  const [leftAt, setLeftAt] = useState(0);
  // Each notice takes the focus again, also with the same words.
  const [notice, setNotice] = useState<{ text: string; count: number }>();
  const say = (text: string) => setNotice((last) => ({ text, count: (last?.count ?? 0) + 1 }));
  const [isRereading, setIsRereading] = useState(false);
  const isFresh = preview.dataUpdatedAt > leftAt;
  const refusal = refusalOf(preview.error);
  const isWaiting = useIsWaitingForNetwork(preview.isPaused);

  const leave = useEffectEvent(() => {
    setLeftAt(Date.now());
    setNotice(undefined);
  });
  useLayoutEffect(() => () => leave(), []);
  // What is erased of a single item is what the sheet already says: only the term may change. The sheet shows neither
  // the other records of the same person nor from where the customer came.
  const shownOf = ({ contest_until, ...erased }: Preview) =>
    JSON.stringify(props.item ? contest_until : [contest_until, { ...erased, same_person: undefined, arrived_from: undefined }]);
  if (refusal) {
    if (seen) setSeen(undefined);
  } else if (preview.data && isFresh && preview.data !== seen) {
    if (seen && !isRereading && shownOf(seen) !== shownOf(preview.data)) say(changed);
    setSeen(preview.data);
  }

  // The API would erase what is not on the screen. Nothing is sent again without another click.
  async function readWhatChanged() {
    setIsRereading(true);
    // Nothing is on its way any more: if the new reading is refused, the reason is lost with the form.
    isTyped.current = true;
    const { data, isSuccess } = await preview.refetch();
    if (isSuccess) setSeen(data);
    say(isSuccess ? changedOnSending : unread);
    setIsRereading(false);
  }

  // Said once, and only by a sheet that had a form.
  const isTyped = useRef(false);
  const sayLoss = useEffectEvent(() => {
    if (isTyped.current) toast.warning("O que você digitou não foi salvo.", lastingNotice);
    isTyped.current = false;
    props.onTyped?.(false);
  });
  useEffect(() => {
    if (refusal) sayLoss();
  }, [refusal]);

  if (retained) {
    return (
      <Notice title="Nada foi pedido">
        {retained.of_rental
          ? "Esta pessoa estava em uma locação encerrada em"
          : "Este cliente participou de um negócio fechado em"}{" "}
        {formatDay(retained.closed_on)}. Precisamos guardar estes dados
        até {formatDay(retained.allowed_on)}.
      </Notice>
    );
  }
  if (preview.error instanceof ApiError && preview.error.status === 404) {
    return (
      <Notice title="Não encontramos este cliente">
        {props.isRemoved
          ? "Os dados dele podem já ter sido apagados."
          : "Ele pode ter sido removido ou unido a outro cadastro."}
      </Notice>
    );
  }
  if (refusal) {
    return <Notice title="Acesso não permitido">Você não tem permissão para fazer este pedido.</Notice>;
  }
  if (!seen) {
    if (isWaiting) return <WithoutNetwork>{withoutNetwork}</WithoutNetwork>;
    if (!preview.isError) return <LoadingRows rows={6} />;
    return (
      <ErrorState
        description="Não foi possível carregar o prazo deste pedido."
        retrying={preview.isFetching}
        onRetry={() => void preview.refetch()}
      />
    );
  }
  return (
    <AskForm
      {...props}
      preview={seen}
      notice={notice}
      isTypedRef={isTyped}
      reading={{ isFresh, isWaiting, isFetching: preview.isFetching, isError: preview.isError || preview.isPaused, retry: preview.refetch }}
      fileRequired={needsDocument(earlier.data?.data ?? [])}
      onRefused={async () => needsDocument((await earlier.refetch()).data?.data ?? [])}
      onRetained={setRetained}
      onChanged={readWhatChanged}
    />
  );
}

function AskForm({
  contact,
  brokerId,
  item,
  isRemoved,
  children,
  preview,
  notice,
  isTypedRef,
  reading,
  fileRequired,
  onRefused,
  onRetained,
  onChanged,
  onTyped,
  onDone,
  openingId,
}: Asked & {
  openingId: string;
  preview: Preview;
  notice?: { text: string; count: number };
  // Whether what is typed would be lost with the form.
  isTypedRef: React.RefObject<boolean>;
  reading: { isFresh: boolean; isWaiting: boolean; isFetching: boolean; isError: boolean; retry: () => Promise<unknown> };
  fileRequired: boolean;
  // Whether the document is what was missing.
  onRefused: () => Promise<boolean>;
  onRetained: (retained: Retained) => void;
  onChanged: () => Promise<void>;
  onDone: (id: string) => void;
}) {
  const id = useId();
  const router = useRouter();
  const { ask } = useErasureWrites();
  const saidLate = useLateFailure(unconfirmed(isRemoved));
  const placeOf = useSheetPlace();
  const checking = !reading.isFresh && reading.isFetching;
  const [failure, setFailure] = useState<Error>();
  const [progress, setProgress] = useState(0);
  const form = useForm({
    resolver: zodResolver(schema),
    defaultValues: { reason: "", file: null, current_password: "" },
  });
  const { errors, isDirty, isSubmitting } = form.formState;
  const [password, file] = useWatch({ control: form.control, name: ["current_password", "file"] });
  useLayoutEffect(() => {
    // What is being sent says by itself what came of it.
    isTypedRef.current = isDirty && !isSubmitting;
    onTyped?.(isTypedRef.current);
  }, [isDirty, isSubmitting, isTypedRef, onTyped]);
  const broker = brokerId ? <MemberName id={brokerId} /> : "Quem trouxe o cliente";
  const { contest_until } = preview;
  const keepsFiles = preview.kept_property_files.length + preview.kept_property_photos.length > 0;
  const hasAuthorizations = preview.erased_property_authorizations.length + preview.kept_property_authorizations.length > 0;
  const erasesRentalFiles = preview.erased_rental_files.length > 0;
  const leavesUnits = preview.leaving_units.length > 0;
  const hasProperties = hasAuthorizations || erasesRentalFiles || leavesUnits || keepsFiles || preview.properties.length > 0;
  const { seesOnlySome } = usePropertyAccess();
  const described = item
    ? [`${id}-effect`]
    : [
        `${id}-erased`,
        ...(hasAuthorizations ? [`${id}-erased-properties-authorizations`] : []),
        ...(erasesRentalFiles ? [`${id}-erased-properties-rentals`] : []),
        ...(leavesUnits ? [`${id}-erased-properties-units`] : []),
        ...(keepsFiles ? [`${id}-erased-properties-files`] : []),
        ...(seesOnlySome ? [`${id}-others`] : []),
        ...(hasProperties ? [`${id}-today`] : []),
        `${id}-effect`,
      ];
  const afterTerm = contest_until ? "dessa data" : "do prazo";

  const recordPath = `/clientes/${contact.id}`;
  const openRecord = isRemoved ? undefined : () => router.push(recordPath);

  // What confirms the request does not wait on a page left behind. The reason does.
  const forgetConfirmation = useEffectEvent(() => {
    form.resetField("file");
    form.resetField("current_password");
  });
  useLayoutEffect(() => () => forgetConfirmation(), []);

  // Who typed it had read the earlier list: no click confirms the new one before the password is typed again.
  const { setValue } = form;
  useLayoutEffect(() => {
    if (notice) setValue("current_password", "");
  }, [notice, setValue]);

  const submit = form.handleSubmit(async ({ reason, file, current_password }) => {
    if (checking) return;
    if (!reading.isFresh) return void reading.retry();
    const askedOn = window.location.pathname;
    const hasLeft = () => ![askedOn, recordPath].includes(window.location.pathname);
    setFailure(undefined);
    if (fileRequired && !file) {
      form.setError("file", { message: "Escolha o arquivo." }, { shouldFocus: true });
      return;
    }
    setProgress(0);
    try {
      const { retained, id: requestId } = await ask(
        contact.id,
        { reason, password: current_password, target: item?.target, shown: item ? undefined : preview, file: file ?? undefined },
        setProgress,
      );
      if (retained) {
        if (placeOf() !== "closed") onRetained(retained);
        if (!shownElement(`#${openingId}`)) {
          const description =
            "“Pedir para apagar dados” não foi feito. A resposta chegou depois que você fechou ou saiu da página.";
          toast.error(
            `Nada foi pedido: ${retained.of_rental ? "uma locação encerrada" : "um negócio fechado"} guarda estes dados.`,
            hasLeft() ? noticeElsewhere(description, openRecord) : { ...lastingNotice, description },
          );
        }
        return;
      }
      toast.success(
        "Pedido enviado. Nada foi apagado ainda.",
        hasLeft() ? noticeElsewhere("", openRecord) : undefined,
      );
      if (requestId && document.getElementById(openingId)) onDone(requestId);
    } catch (error) {
      if (error instanceof Error && hasLeft()) {
        const isLost = isUnconfirmed(error);
        const description = isLost ? "" : "O envio de “Pedir para apagar dados” falhou depois que você saiu da página.";
        toast.error(isLost ? unconfirmed(isRemoved) : lateText(error), noticeElsewhere(description, openRecord));
        // Whoever comes back to the form finds it there too.
        if (placeOf() === "closed") return;
      } else if (saidLate(error) || !(error instanceof Error)) return;
      form.setValue("current_password", "");
      if (isTermsOutdated(error)) form.setError("current_password", { message: passwordAgain });
      if (showFieldFailure(form, error)) return;
      if (!item && error instanceof ApiError && error.detail?.code === "conflict") return await onChanged();
      const isRefused = error instanceof ApiError && error.status === 409;
      if (isRefused && !file && (await onRefused())) {
        form.setError("file", { message: error.detail?.message }, { shouldFocus: true });
      } else setFailure(error);
    }
  });

  return (
    <form id={id} noValidate className="space-y-6" onSubmit={submit}>
      {failure && <SaveFailure error={failure} unconfirmed={unconfirmed(isRemoved)} />}
      {notice && (
        <div key={notice.count} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{notice.text}</FormAlert>
        </div>
      )}
      {!reading.isFresh && reading.isWaiting && <WithoutNetwork>{withoutNetwork}</WithoutNetwork>}
      {!reading.isFresh && !reading.isWaiting && reading.isError && (
        <LoadFailure retrying={reading.isFetching} onRetry={() => void reading.retry()}>
          Não foi possível conferir o prazo deste pedido.
        </LoadFailure>
      )}
      <div className="space-y-4 text-sm wrap-anywhere">
        <p>Use quando a própria pessoa pediu para apagar os dados dela.</p>
        {item ? (
          <p>
            <strong className="font-semibold">Apaga de vez:</strong> {item.name} de {contact.name}. O resto do cadastro
            continua.
          </p>
        ) : (
          <>
            {children?.(`${id}-erased`, preview)}
            {seesOnlySome && (
              // The same words with and without a property that this person does not see: they never tell that there is one.
              <p id={`${id}-others`}>Se for aplicado, tudo o que a conta guarda só desta pessoa também é apagado.</p>
            )}
            {hasProperties && (
              <p id={`${id}-today`}>É o que vale hoje. Pode mudar até o dia em que os dados forem apagados.</p>
            )}
          </>
        )}
        <Alert role="note" id={`${id}-effect`}>
          <AlertDescription className="text-foreground">
            <p>
              <strong className="font-semibold">Nada é apagado agora.</strong> {broker}
              {brokerId && ", que trouxe o cliente,"} recebe um aviso e{" "}
              {contest_until
                ? `pode contestar até o fim do dia ${formatDay(contest_until)}.`
                : "tem um prazo para contestar. A data aparece assim que você enviar."}
            </p>
            <p>
              {file
                ? `Com o pedido escrito, os dados são apagados depois ${afterTerm}, mesmo se houver contestação.`
                : `Se não houver contestação, os dados são apagados depois ${afterTerm}.`}{" "}
              <strong className="font-semibold">Não dá para desfazer.</strong>
            </p>
            {!isRemoved && <p>Até lá, o cadastro não pode ser unido nem removido.</p>}
          </AlertDescription>
        </Alert>
      </div>
      <FormField
        label="Motivo"
        help={
          <>
            {broker} lê o motivo. Não escreva CPF, telefone ou renda do cliente. O motivo também sai na exportação dos dados do cliente.
          </>
        }
        error={errors.reason?.message}
      >
        {(control) => <Textarea {...control} {...form.register("reason")} rows={4} readOnly={isSubmitting} />}
      </FormField>
      <Controller
        control={form.control}
        name="file"
        render={({ field: { ref, value, onChange } }) => (
          <FileField
            ref={ref}
            label={fileRequired ? "Pedido escrito da pessoa" : "Pedido escrito da pessoa (opcional)"}
            help={`${fileRequired ? "O pedido anterior terminou sem apagar, então este precisa do documento. " : ""}PDF, JPG, PNG ou WebP, até 20 MB. Quem trouxe o cliente sabe que você anexou, mas não abre o arquivo. Depois de enviado, não dá para trocar.`}
            error={errors.file?.message}
            file={value}
            onChange={(file) => {
              form.clearErrors("file");
              onChange(file);
            }}
            disabled={isSubmitting}
          />
        )}
      />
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
      <FormSheetFooter
        destructive
        dirty={isDirty}
        pending={isSubmitting || checking}
        isChecking={checking}
        pendingLabel={checking ? "Verificando…" : progress > 0 ? `Enviando… ${Math.floor(progress * 100)}%` : "Enviando…"}
        describedBy={described.join(" ")}
      >
        Enviar pedido
      </FormSheetFooter>
    </form>
  );
}
