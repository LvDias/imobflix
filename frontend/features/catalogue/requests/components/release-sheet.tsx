"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormSheet, useLateFailure } from "@/components/shared/form-sheet";
import { FormSteps, useFormSteps } from "@/components/shared/form-steps";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { RadioField } from "@/components/shared/radio-field";
import { rereadAfter } from "@/components/shared/read-again";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import type { SheetControl } from "@/components/shared/use-sheet";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { useParticipation } from "../../shared/api/use-catalogue";
import { FullAddress } from "../../shared/components/full-address";
import type { FullAddress as Address } from "../../shared/text";
import { useOwnAddress, useRequestWrites, type ReceivedRequest } from "../api/use-requests";
import { changedText, hasChanged } from "./words";

// The number goes up with any change of the text of the mark: the API keeps which one the person read.
const ownerAgreed = { version: 1, text: "O proprietário concordou em mostrar o endereço a este corretor." };
const outdatedText = "O endereço ou o seu WhatsApp para parceiros mudou. Feche e confira de novo antes de liberar.";
const unsure = "Não deu para confirmar se o endereço foi liberado. Confira na lista antes de repetir.";

const releaseSchema = z.object({
  days: z.string().min(1, "Escolha por quanto tempo."),
  owner_agreed: z.boolean().refine((agreed) => agreed, "Confirme com o proprietário antes de liberar."),
});
type Release = z.infer<typeof releaseSchema>;
const fieldsOfSteps = [[], ["days"], ["owner_agreed"]] as const;

type Props = {
  request: ReceivedRequest;
  propertyId: string;
  // Asked before the answer takes the card away.
  nextCard: () => () => HTMLElement | null;
  onDone: (next: () => HTMLElement | null) => void;
};

export function ReleaseSheet({ sheet, ...props }: Props & { sheet: SheetControl["sheet"] }) {
  const { asker_name, code } = props.request;
  return (
    <FormSheet title="Liberar endereço" description={`${code}, para ${asker_name}`} startsAtTitle {...sheet}>
      <Reading {...props} />
    </FormSheet>
  );
}

// The person never says yes to what was not on the screen.
function Reading(props: Props) {
  const address = useOwnAddress(props.propertyId);
  const participation = useParticipation();
  const both = [address, participation];
  // As they were when the steps opened. What the memory had from before may be old, so it opens nothing.
  const [shown, setShown] = useState<{ address: Address; whatsapp?: string | null }>();
  const now = address.data && participation.data && { address: address.data, whatsapp: participation.data.partner_whatsapp };
  if (!shown && now && both.every((query) => query.isSuccess && query.isFetchedAfterMount)) setShown(now);
  if (shown) return <ReleaseForm {...props} {...shown} isOutdated={JSON.stringify(now) !== JSON.stringify(shown)} />;
  if (!both.some((query) => query.isError && query.isFetchedAfterMount)) return <LoadingRows />;
  return (
    <LoadFailure
      retrying={both.some((query) => query.isFetching)}
      onRetry={() => both.forEach((query) => query.isError && void query.refetch())}
    >
      Não foi possível carregar o endereço do imóvel.
    </LoadFailure>
  );
}

function ReleaseForm({
  request,
  propertyId,
  nextCard,
  address,
  whatsapp,
  isOutdated,
  onDone,
}: Props & { address: Address; whatsapp?: string | null; isOutdated: boolean }) {
  const formRef = useRef<HTMLFormElement>(null);
  const { release, reload } = useRequestWrites();
  const isLate = useLateFailure(unsure, { recordId: request.id });
  const [failure, setFailure] = useState<Error>();
  const form = useForm<Release>({ resolver: zodResolver(releaseSchema), defaultValues: { days: "", owner_agreed: false } });
  const { control, formState } = form;
  const { isDirty, isSubmitting } = formState;
  const steps = useFormSteps(form, fieldsOfSteps);

  const save = () => form.handleSubmit(async ({ days }) => {
    const next = nextCard();
    setFailure(undefined);
    try {
      await release(request.id, { version: request.version, days: Number(days), owner_agreed_version: ownerAgreed.version });
    } catch (error) {
      // What is behind the sheet says how the request is now.
      void reload();
      if (isLate(error)) return;
      if (showFieldFailure(form, error, { owner_agreed_version: "owner_agreed" })) steps.showProblem();
      else if (error instanceof Error) setFailure(error);
      return;
    }
    isLate.answered();
    toast.success("Endereço liberado.");
    await rereadAfter(reload);
    // An answer that is late must not close the sheet of another request.
    if (formRef.current) onDone(next);
  }, steps.showProblem)();

  const ending = hasChanged(failure) ? changedText : isOutdated && !isSubmitting ? outdatedText : undefined;
  if (ending) {
    return (
      <div className="space-y-4">
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{ending}</FormAlert>
        </div>
        <SheetClose asChild>
          <Button variant="outline" className="h-11 w-full md:h-9 md:w-auto">
            Fechar
          </Button>
        </SheetClose>
      </div>
    );
  }
  return (
    <form
      ref={formRef}
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (!isSubmitting) void steps.submit(save);
      }}
    >
      {failure && <SaveFailure error={failure} unconfirmed={unsure} />}
      <FormSteps
        control={steps}
        dirty={isDirty}
        pending={isSubmitting}
        saveLabel="Liberar"
        pendingLabel="Liberando…"
        onSave={() => void save()}
        steps={[
          {
            title: `O que ${request.asker_name} vai ver`,
            content: (
              <>
                <FullAddress address={address} />
                {(!address.street || !address.street_number) && (
                  <div className="space-y-2 text-sm">
                    <p>
                      O endereço do seu imóvel está incompleto. Se você completar, este pedido é cancelado e o corretor precisa pedir
                      de novo.
                    </p>
                    <Button asChild variant="outline" className="h-11 md:h-9">
                      <a href={`/imoveis/${propertyId}`} target="_blank" rel="noopener">
                        Completar{" "}
                        <span className="sr-only">(abre em nova aba)</span>
                      </a>
                    </Button>
                  </div>
                )}
                {whatsapp && <p className="text-sm wrap-anywhere">WhatsApp para parceiros: {formatInternationalPhone(whatsapp)}</p>}
              </>
            ),
          },
          {
            title: "Por quanto tempo?",
            content: (
              <>
                <Controller
                  control={control}
                  name="days"
                  render={({ field: { onChange, ...field }, fieldState }) => (
                    <RadioField
                      {...field}
                      legend="Por quanto tempo?"
                      hidesLegend
                      options={["7", "15", "30"].map((days) => ({ value: days, label: `${days} dias` }))}
                      error={fieldState.error?.message}
                      onValueChange={onChange}
                      className="gap-0"
                    />
                  )}
                />
                <p className="text-sm text-muted-foreground">
                  O acesso também termina se a autorização, o proprietário ou o endereço mudar, se você tirar este corretor de Quem vê,
                  ou se um de vocês deixar o catálogo.
                </p>
              </>
            ),
          },
          {
            title: "O proprietário concordou?",
            content: (
              <>
                <Controller
                  control={control}
                  name="owner_agreed"
                  render={({ field: { onChange, value, ...field }, fieldState }) => (
                    <CheckboxRow
                      {...field}
                      checked={value}
                      onCheckedChange={(checked) => onChange(checked === true)}
                      label={ownerAgreed.text}
                      error={fieldState.error?.message}
                    />
                  )}
                />
                <p className="text-sm">
                  Você pode encerrar o acesso quando quiser, mas quem já leu o endereço pode ter anotado.
                </p>
              </>
            ),
          },
        ]}
      />
    </form>
  );
}
