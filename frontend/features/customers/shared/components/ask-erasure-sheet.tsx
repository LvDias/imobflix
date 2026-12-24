"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, isUnconfirmed, useLateFailure } from "@/components/shared/form-sheet";
import { requiredField } from "@/components/shared/messages";
import { PasswordField } from "@/components/shared/password-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { Textarea } from "@/components/ui/textarea";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import {
  useAnonymizationPreview,
  useErasures,
  useErasureWrites,
  type ErasureRequest,
  type ErasureTarget,
} from "../api/use-erasures";
import { text } from "../schemas/text";
import { formatDay } from "./dates";
import { erasureHeadingId } from "./erasure-status";
import { FileField } from "./file-field";
import { LoadingRows } from "./loading-rows";
import { MemberName } from "./member-name";
import type { Person } from "./privacy-slots";
import type { SheetControl } from "./use-sheet";

type Preview = components["schemas"]["AnonymizationPreviewDto"];
type Retained = { closed_on: string; allowed_on: string };
type Asked = {
  contact: Person;
  // Who brought the customer, when the page knows.
  brokerId?: string;
  // Without it, the whole customer; `children` then says what is erased.
  item?: { target: ErasureTarget; name: string };
  // Out of the lists: there is no record to open, merge or remove.
  isRemoved?: boolean;
  children?: (id: string, preview: Preview) => React.ReactNode;
};

const schema = z.object({
  reason: text(500).refine((reason) => reason !== "", "Diga por que os dados serão apagados."),
  file: z.custom<File | null>(),
  current_password: z.string().min(1, requiredField),
});

const unconfirmed = (isRemoved?: boolean) =>
  `Não deu para confirmar se o pedido foi enviado. Confira ${isRemoved ? "em Pedidos para apagar dados" : "na ficha"} antes de tentar de novo.`;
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

function Ask(props: Asked & { onDone: (id: string) => void }) {
  const { id } = props.contact;
  const preview = useAnonymizationPreview(id);
  const earlier = useErasures({ contact_id: id });
  const [retained, setRetained] = useState<Retained>();

  if (retained) {
    return (
      <Notice title="Nada foi pedido">
        Este cliente participou de um negócio fechado em {formatDay(retained.closed_on)}. Precisamos guardar estes dados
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
  if (!preview.data) {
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
      preview={preview.data}
      fileRequired={needsDocument(earlier.data?.data ?? [])}
      onRefused={async () => needsDocument((await earlier.refetch()).data?.data ?? [])}
      onRetained={setRetained}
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
  fileRequired,
  onRefused,
  onRetained,
  onDone,
}: Asked & {
  preview: Preview;
  fileRequired: boolean;
  // Whether the document is what was missing.
  onRefused: () => Promise<boolean>;
  onRetained: (retained: Retained) => void;
  onDone: (id: string) => void;
}) {
  const id = useId();
  const { ask } = useErasureWrites();
  const saidLate = useLateFailure(unconfirmed(isRemoved));
  const [failure, setFailure] = useState<Error>();
  const [progress, setProgress] = useState(0);
  const form = useForm({
    resolver: zodResolver(schema),
    defaultValues: { reason: "", file: null, current_password: "" },
  });
  const { errors, isDirty, isSubmitting } = form.formState;
  const [password, file] = useWatch({ control: form.control, name: ["current_password", "file"] });
  const broker = brokerId ? <MemberName id={brokerId} /> : "Quem trouxe o cliente";
  const { contest_until } = preview;
  const keepsFiles = preview.kept_property_files.length + preview.kept_property_photos.length > 0;
  const hasAuthorizations = preview.erased_property_authorizations.length + preview.kept_property_authorizations.length > 0;
  const hasProperties = hasAuthorizations || keepsFiles || preview.properties.length > 0;
  const described = item
    ? [`${id}-effect`]
    : [
        `${id}-erased`,
        ...(hasAuthorizations ? [`${id}-erased-properties-authorizations`] : []),
        ...(keepsFiles ? [`${id}-erased-properties-files`] : []),
        ...(hasProperties ? [`${id}-today`] : []),
        `${id}-effect`,
      ];
  const afterTerm = contest_until ? "dessa data" : "do prazo";

  const submit = form.handleSubmit(async ({ reason, file, current_password }) => {
    setFailure(undefined);
    if (fileRequired && !file) {
      form.setError("file", { message: "Escolha o arquivo." }, { shouldFocus: true });
      return;
    }
    setProgress(0);
    try {
      const { retained, id: requestId } = await ask(
        contact.id,
        { reason, password: current_password, target: item?.target, file: file ?? undefined },
        setProgress,
      );
      const isHere = document.getElementById(id);
      if (retained) {
        if (isHere) onRetained(retained);
        else toast.info("Nada foi pedido: um negócio fechado guarda estes dados.");
        return;
      }
      toast.success("Pedido enviado. Nada foi apagado ainda.");
      if (isHere && requestId) onDone(requestId);
    } catch (error) {
      if (saidLate(error) || !(error instanceof Error)) return;
      form.setValue("current_password", "");
      if (showFieldFailure(form, error)) return;
      const isRefused = error instanceof ApiError && error.status === 409;
      if (isRefused && !file && (await onRefused())) {
        form.setError("file", { message: error.detail?.message }, { shouldFocus: true });
      } else setFailure(error);
    }
  });

  return (
    <form id={id} noValidate className="space-y-6" onSubmit={submit}>
      {failure &&
        (isUnconfirmed(failure) ? (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>{unconfirmed(isRemoved)}</FormAlert>
          </div>
        ) : (
          <SaveFailure error={failure} />
        ))}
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
        pending={isSubmitting}
        pendingLabel={progress > 0 ? `Enviando… ${Math.floor(progress * 100)}%` : "Enviando…"}
        describedBy={described.join(" ")}
      >
        Enviar pedido
      </FormSheetFooter>
    </form>
  );
}
