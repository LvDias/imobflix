"use client";

import { useRef, useState } from "react";
import { Controller, useFormContext } from "react-hook-form";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { formatDay } from "@/components/shared/dates";
import { focusOnMount } from "@/components/shared/failure-text";
import { FilledValues } from "@/components/shared/filled-values";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/money-text";
import { categoryLabels, guaranteeLabels } from "@/components/shared/property-text";
import { RecordBlock } from "@/components/shared/record-block";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import type { CopyValues, Finding } from "./copy-schema";
import { useOwnProperty } from "./use-own-property";
import type { SeenPhotos } from "./use-seen-photos";

export const notRead = "Os dados do imóvel ainda não apareceram. Espere, ou tente de novo acima, antes de salvar.";
export const photoLate = "Quem já abriu o site pode ver a foto por até 1 hora.";

const words = {
  site: {
    intro: "O público vê só o que está aqui e o dia em que o imóvel entrou no site.",
    copied: "Vem do imóvel. Mudou no imóvel, muda no site.",
    title: "Título no site",
    description: "Descrição no site",
    changed: "O texto do imóvel mudou depois que você conferiu o do site. O do site está no campo acima.",
    keep: "Manter o do site",
    out: ["não está no site", "não estão no site"],
    size: "no tamanho do site",
    broken: "fica fora do site",
  },
  both: {
    intro: "Os outros veem só o que está aqui e o dia em que o imóvel entrou no catálogo ou no site.",
    copied: "Vem do imóvel. Mudou no imóvel, muda também para quem vê.",
    title: "Título",
    description: "Descrição",
    changed: "O texto do imóvel mudou depois que você conferiu. O que os outros veem está no campo acima.",
    keep: "Manter o de cima",
    out: ["ainda não aparece para os outros", "ainda não aparecem para os outros"],
    size: "no tamanho em que os outros veem",
    broken: "não aparece para os outros",
  },
};

export type CheckedProperty = {
  property_id: string;
  code: string;
  title: string;
  automatic_title: string;
  property_description?: string | null;
  // What changed in the property after the last check.
  has_changed_text?: boolean;
  new_photos?: number;
};

// "Conferir textos e fotos", inside the `FormProvider` of the form that saves it.
export function CopyFields({
  property,
  seen: { isSeen, onBroken, photos },
  serves,
  isOnSite,
  isEarly = false,
  found,
}: {
  property: CheckedProperty;
  seen: SeenPhotos;
  serves: keyof typeof words;
  // Or going there: a photo taken off the site may still be seen for a while.
  isOnSite: boolean;
  // Somebody tried to save before the data of the property were on the screen.
  isEarly?: boolean;
  found: Finding | undefined;
}) {
  const { automatic_title, code, has_changed_text, new_photos = 0, property_description, property_id: id, title } = property;
  const texts = words[serves];
  const { control, formState, register, setFocus, setValue } = useFormContext<CopyValues>();
  const { errors } = formState;
  const [isCompared, setCompared] = useState(false);
  return (
    <>
      <div className="space-y-1 text-sm">
        <p className="font-semibold wrap-anywhere">
          {title}, {code}
        </p>
        <p>{texts.intro}</p>
      </div>
      <Copied id={id} note={texts.copied} />
      <FormField label={texts.title} help={`Sem título próprio, aparece: ${automatic_title}.`} error={errors.title?.message}>
        {(field) => <Input {...field} {...register("title")} autoComplete="off" />}
      </FormField>
      <FormField label={texts.description} error={errors.description?.message}>
        {(field) => <Textarea {...field} {...register("description")} rows={8} />}
      </FormField>
      {has_changed_text && !isCompared && (
        <Compared
          words={texts}
          text={property_description}
          onUse={() => {
            setValue("description", property_description ?? "", { shouldDirty: true });
            setCompared(true);
            setFocus("description");
          }}
          onKeep={() => {
            setCompared(true);
            setFocus("description");
          }}
        />
      )}
      <FieldSet className="gap-3">
        <FieldLegend variant="label" className="mb-0">
          Fotos
        </FieldLegend>
        {photos.length === 0 && <p className="text-sm">Este imóvel ainda não tem foto.</p>}
        {photos.length > 0 && (
          <p className="text-sm text-muted-foreground">
            Tire fotos com pessoas, placas, documentos, o nome do condomínio ou o número do imóvel. Abra a foto para ver {texts.size}.{" "}
            {isOnSite && photoLate}
          </p>
        )}
        {new_photos > 0 && (
          <p className="text-sm font-semibold">
            {new_photos === 1 ? `1 foto nova ${texts.out[0]}.` : `${new_photos} fotos novas ${texts.out[1]}.`} Marque as que devem aparecer.
          </p>
        )}
        {/* Only of the server: the marks and the captions have their own place. */}
        {errors.photos?.message && (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>{errors.photos.message}</FormAlert>
          </div>
        )}
        <ul className="grid gap-4 sm:grid-cols-2">
          {photos.map((photo, index) => (
            <li key={photo.photo_id} className="min-w-0 space-y-2 rounded-lg border p-3 text-sm">
              {isSeen(photo) ? (
                <a
                  href={photo.images.at(-1)?.url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="block rounded-md focus-visible:outline-2 focus-visible:outline-ring"
                >
                  {/* The browser asks the storage directly: the image cache of Next would keep a copy. */}
                  {/* eslint-disable-next-line @next/next/no-img-element */}
                  <img
                    src={photo.images[0].url}
                    srcSet={photo.images.map(({ url, width }) => `${url} ${width}w`).join(", ")}
                    sizes="(min-width: 640px) 24rem, 100vw"
                    alt={`Foto ${index + 1} de ${photos.length}`}
                    loading="lazy"
                    onError={() => onBroken(photo)}
                    className="aspect-4/3 w-full rounded-md bg-muted object-contain"
                  />{" "}
                  <span className="sr-only">(abre em outra aba)</span>
                </a>
              ) : photo.images[0] ? (
                <p role="status">
                  A foto {index + 1} não abriu, e {texts.broken} se você salvar assim. Para tentar de novo, feche e abra esta conferência.
                </p>
              ) : (
                <p>A foto {index + 1} ainda está sendo preparada, ou não deu para preparar.</p>
              )}
              {isSeen(photo) && (
                <>
                  <Controller
                    control={control}
                    name={`photos.${index}.is_chosen`}
                    render={({ field: { onChange, value, ...field } }) => (
                      <CheckboxRow {...field} label={`Mostrar a foto ${index + 1}`} checked={value} onCheckedChange={(checked) => onChange(checked === true)} />
                    )}
                  />
                  <FormField label={`Legenda da foto ${index + 1} (opcional)`} error={errors.photos?.[index]?.caption?.message}>
                    {(field) => <Input {...field} {...register(`photos.${index}.caption`)} autoComplete="off" />}
                  </FormField>
                </>
              )}
            </li>
          ))}
        </ul>
      </FieldSet>
      {found && (
        <div key={found.texts} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>
            <p className="font-semibold">Confira antes de publicar:</p>
            <p className="wrap-anywhere">{found.message}</p>
            <p>Se estiver certo, marque de novo que você conferiu e salve.</p>
          </FormAlert>
        </div>
      )}
      {isEarly && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{notRead}</FormAlert>
        </div>
      )}
      <Controller
        control={control}
        name="is_checked"
        render={({ field: { onChange, value, ...field }, fieldState }) => (
          <CheckboxRow
            {...field}
            label="Conferi os textos e as fotos: não têm nome, telefone nem endereço do proprietário, nem o condomínio, o bloco ou a unidade do imóvel."
            checked={value}
            onCheckedChange={(checked) => onChange(checked === true)}
            error={fieldState.error?.message}
          />
        )}
      />
    </>
  );
}

function Compared({
  words: { changed, keep },
  text,
  onUse,
  onKeep,
}: {
  words: { changed: string; keep: string };
  text: string | null | undefined;
  onUse: () => void;
  onKeep: () => void;
}) {
  return (
    <div className="space-y-3 rounded-lg border p-4 text-sm">
      <p>{changed}</p>
      <div className="space-y-1">
        <p className="font-semibold">No imóvel</p>
        <p className="whitespace-pre-line wrap-anywhere">{text || "Sem descrição."}</p>
      </div>
      <div className="flex flex-wrap gap-3">
        <Button type="button" variant="outline" className="h-11 md:h-9" onClick={onUse}>
          Usar o do imóvel
        </Button>
        <Button type="button" variant="outline" className="h-11 md:h-9" onClick={onKeep}>
          {keep}
        </Button>
      </div>
    </div>
  );
}

const units = { square_meter: "m²", hectare: "hectares" };
const area = (value: string | null | undefined, unit: keyof typeof units) =>
  value && `${Number(value).toLocaleString("pt-BR")} ${units[unit]}`;
const yes = (value: boolean | null | undefined) => typeof value === "boolean" && (value ? "Sim" : "Não");
const isTold = (value: unknown) => value !== null && value !== undefined;
const money = (cents: number | null | undefined, after = "") =>
  typeof cents === "number" && (
    <>
      <Money cents={cents} />
      {after}
    </>
  );

// What goes out as it is in the property. Its private data are not here, and are not told as missing.
function Copied({ id, note }: { id: string; note: string }) {
  const headingRef = useRef<HTMLParagraphElement>(null);
  const query = useOwnProperty(id);
  return (
    <div className="space-y-3 rounded-lg border p-4">
      <p ref={headingRef} tabIndex={-1} className="text-sm font-semibold">
        {note}
      </p>
      <RecordBlock query={query} headingRef={headingRef} what="os dados do imóvel">
        {(property) => {
          const { purpose } = property;
          return (
            <FilledValues
              rows={[
                { label: "Tipo", value: categoryLabels[property.category] },
                property.status === "reserved" && { label: "Situação", value: "Reservado" },
                purpose !== "rent" && { label: "Preço de venda", value: money(property.sale_price_cents) },
                purpose !== "rent" && { label: "Aceita financiamento", value: yes(property.accepts_financing) },
                purpose !== "rent" && { label: "Aceita permuta", value: yes(property.accepts_exchange) },
                purpose !== "sale" && { label: "Aluguel", value: money(property.rent_cents, " por mês") },
                purpose !== "sale" && {
                  label: "Garantias aceitas",
                  value: property.guarantees.map((guarantee) => guaranteeLabels[guarantee]).join(", "),
                },
                purpose !== "sale" && { label: "Livre a partir de", value: property.available_from && formatDay(property.available_from) },
                { label: "Condomínio", value: money(property.condominium_fee_cents, " por mês") },
                {
                  label: "IPTU",
                  value: money(property.property_tax_cents, property.property_tax_period === "yearly" ? " por ano" : " por mês"),
                },
                { label: "Área privativa", value: area(property.private_area, "square_meter") },
                { label: "Área total", value: area(property.total_area, property.total_area_unit) },
                { label: "Quartos", value: property.bedrooms },
                { label: "Suítes", value: property.suites },
                { label: "Banheiros", value: property.bathrooms },
                { label: "Vagas", value: property.parking_spaces },
                // Few properties have these: they are told only when there is something to show.
                isTold(property.rooms) && { label: "Salas", value: String(property.rooms) },
                isTold(property.floors) && { label: "Andares do imóvel", value: String(property.floors) },
                isTold(property.built_in) && { label: "Ano de construção", value: property.built_in },
                isTold(property.private_bathroom) && { label: "Banheiro privativo", value: yes(property.private_bathroom) },
                isTold(property.furnished) && { label: "Mobiliado", value: yes(property.furnished) },
                { label: "Bairro", value: property.district },
                { label: "Cidade", value: `${property.city}, ${property.state}` },
              ]}
            />
          );
        }}
      </RecordBlock>
    </div>
  );
}
