"use client";

import Link from "next/link";
import { TriangleAlert } from "lucide-react";
import { Controller, useFormContext, useWatch } from "react-hook-form";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { formatDay } from "@/components/shared/dates";
import { FormAlert } from "@/components/shared/form-alert";
import { RadioField } from "@/components/shared/radio-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { useCurrentUser } from "@/lib/session";
import { blockOf, type DeskDraft } from "./holds";
import type { OfferValues } from "./offer-schema";
import { isSame, ReadersList } from "./readers-list";
import { useOwnProperty } from "./use-own-property";

export function Warning({ children }: { children: React.ReactNode }) {
  return (
    <Alert role="note">
      <TriangleAlert className="text-warning" aria-hidden />
      <AlertDescription className="text-foreground">{children}</AlertDescription>
    </Alert>
  );
}

export function PlacesFields({ draft }: { draft: DeskDraft }) {
  const { control, formState } = useFormContext<OfferValues>();
  const [isOnSite, isInCatalogue] = useWatch({ control, name: ["is_on_site", "is_in_catalogue"] });
  const hasSite = useCurrentUser().data?.site_enabled === true || draft.is_on_site;
  const alsoRents = useOwnProperty(draft.property_id).data?.purpose === "sale_and_rent";
  const block = draft.audience ? undefined : blockOf(draft);
  const error = formState.errors.is_in_catalogue?.message;
  const leavesSite = draft.is_on_site && !isOnSite;
  const leavesCatalogue = Boolean(draft.audience) && !isInCatalogue;
  return (
    <>
      <FieldSet className="gap-3">
        <FieldLegend variant="label" className="sr-only">
          Onde aparece
        </FieldLegend>
        {hasSite && (
          <Controller
            control={control}
            name="is_on_site"
            render={({ field: { onChange, value, ...field } }) => (
              <CheckboxRow
                {...field}
                label="No meu site"
                hint="Qualquer pessoa com o endereço do site."
                checked={value}
                onCheckedChange={(checked) => onChange(checked === true)}
              />
            )}
          />
        )}
        {!block && (
          <Controller
            control={control}
            name="is_in_catalogue"
            render={({ field: { onChange, value, ...field } }) => (
              <CheckboxRow
                {...field}
                label="No catálogo"
                hint="Corretores que participam do catálogo. Eles veem o bairro e pedem o endereço a você."
                checked={value}
                onCheckedChange={(checked) => onChange(checked === true)}
              />
            )}
          />
        )}
        {block && <p className="text-sm">Não pode ir ao catálogo agora: {block.reason}.</p>}
      </FieldSet>
      {error && <FormAlert>{error}</FormAlert>}
      {!draft.audience && draft.is_on_site && !isInCatalogue && !block && (
        <p className="text-sm">Este imóvel não está no catálogo.</p>
      )}
      {alsoRents && isInCatalogue && (
        <p className="text-sm">
          {isOnSite
            ? "No catálogo aparece só a venda. O aluguel continua no seu site, que é público."
            : "No catálogo aparece só a venda."}
        </p>
      )}
      {draft.is_on_site && draft.audience && isOnSite && isInCatalogue && (
        <p className="text-sm">O texto e as fotos mudam nos dois lugares.</p>
      )}
      {leavesSite && isInCatalogue && <Warning>Ao salvar, ele sai do seu site e continua no catálogo.</Warning>}
      {leavesCatalogue && isOnSite && (
        <Warning>
          Ao salvar, ele sai do catálogo e continua no seu site. Pedidos sem resposta são cancelados e endereços liberados param de abrir.
        </Warning>
      )}
    </>
  );
}

const audiences = [
  { value: "everyone", label: "Todos os corretores do catálogo" },
  { value: "chosen", label: "Só quem eu escolher" },
];

export function AudienceFields({ draft }: { draft: DeskDraft }) {
  const { control } = useFormContext<OfferValues>();
  const [audience, readers] = useWatch({ control, name: ["audience", "readers"] });
  const isKept = ({ creci }: DeskDraft["readers"][number]) =>
    readers.some((reader) => isSame(reader.creci, creci));
  const somebodyLeaves =
    audience === "chosen" &&
    (draft.audience === "everyone" || (draft.audience === "chosen" && (draft.absent_readers > 0 || !draft.readers.every(isKept))));
  return (
    <>
      <Controller
        control={control}
        name="audience"
        render={({ field: { onChange, ...field } }) => (
          <RadioField {...field} legend="Quem vê no catálogo" hidesLegend options={audiences} onValueChange={onChange} />
        )}
      />
      {audience === "chosen" && (
        <>
          <ReadersList />
          <AbsentReaders count={draft.absent_readers} />
        </>
      )}
      {draft.has_askers && somebodyLeaves && (
        <Warning>Quem sair da lista perde agora o acesso ao endereço. Se voltar, precisa pedir de novo.</Warning>
      )}
    </>
  );
}

function AbsentReaders({ count }: { count: number }) {
  if (count === 0) return null;
  return (
    <p className="text-sm">
      {count === 1
        ? "1 corretor que você escolheu não participa do catálogo agora. Ao salvar, ele sai da lista."
        : `${count} corretores que você escolheu não participam do catálogo agora. Ao salvar, eles saem da lista.`}
    </p>
  );
}

// In place of "Confirmar", when there is nothing in force to confirm.
export function NoAuthorization({ reason, propertyId }: { reason: string; propertyId: string }) {
  return (
    <div className="space-y-3 text-sm">
      <p>Não dá para confirmar agora: {reason}.</p>
      <Button asChild variant="outline" className="h-11 md:h-9">
        <Link href={`/imoveis/${propertyId}#autorizacao`}>Abrir autorização</Link>
      </Button>
    </div>
  );
}

export function PartnersFields({
  draft: { absent_readers, audience, authorization_ends_on: day, property_id },
  // Without the block that shows who sees it.
  isAlone,
}: {
  draft: DeskDraft;
  isAlone: boolean;
}) {
  const { control } = useFormContext<OfferValues>();
  return (
    <>
      <div className="space-y-3 text-sm">
        <p>{day ? `Autorização de venda em vigor até ${formatDay(day)}.` : "Autorização de venda em vigor."}</p>
        <Button asChild variant="outline" className="h-11 md:h-9">
          {/* In another tab: here it would take what was typed. */}
          <a href={`/imoveis/${property_id}#autorizacao`} target="_blank" rel="noopener">
            Abrir autorização{" "}
            <span className="sr-only">(abre em nova aba)</span>
          </a>
        </Button>
        {audience && <p>Os endereços liberados com a autorização anterior foram encerrados. Quem precisar pede de novo.</p>}
        {isAlone && audience === "chosen" && <AbsentReaders count={absent_readers} />}
      </div>
      <Controller
        control={control}
        name="confirms_partners"
        render={({ field: { onChange, value, ...field }, fieldState }) => (
          <CheckboxRow
            {...field}
            label="A autorização assinada permite que outros corretores ofereçam este imóvel."
            checked={value}
            onCheckedChange={(checked) => onChange(checked === true)}
            error={fieldState.error?.message}
          />
        )}
      />
    </>
  );
}
