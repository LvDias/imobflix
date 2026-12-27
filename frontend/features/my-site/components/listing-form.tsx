"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { toast } from "sonner";
import type { z } from "zod";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { formatDay } from "@/components/shared/dates";
import { focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { FilledValues } from "@/components/shared/filled-values";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { Money } from "@/components/shared/money-text";
import { categoryLabels, guaranteeLabels } from "@/components/shared/property-text";
import { RecordBlock } from "@/components/shared/record-block";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { ApiError } from "@/lib/api/client";
import { photosLast, useListedProperty, useListingDraft, useSiteWrites, type ListingDraft } from "../api/use-my-site";
import { listingSchema } from "../schemas/site";
import { photoLate } from "./words";

const notRead = "Os dados do imóvel ainda não apareceram. Espere, ou tente de novo acima, antes de salvar.";
const unconfirmed = "Não deu para confirmar se o imóvel foi para o site. Confira na lista antes de repetir.";

export function ListingForm({
  id,
  titleRef,
  onSaved,
}: {
  id: string;
  titleRef: React.RefObject<HTMLElement | null>;
  onSaved: () => void;
}) {
  const { reloadDraft } = useSiteWrites();
  const query = useListingDraft(id);
  const { dataUpdatedAt } = query;
  const [turn, setTurn] = useState(0);
  return (
    <RecordBlock query={query} headingRef={titleRef} what="este imóvel">
      {(draft) => (
        <DraftForm
          key={turn}
          draft={draft}
          onSaved={onSaved}
          // After the computer slept. A photo that fails with a new address is not asked for again and again.
          onPhotoError={() => {
            if (Date.now() - dataUpdatedAt > photosLast) void query.refetch({ cancelRefetch: false });
          }}
          onReload={async () => {
            await reloadDraft(id);
            setTurn((last) => last + 1);
          }}
        />
      )}
    </RecordBlock>
  );
}

type Checked = z.output<typeof listingSchema>;

const textsOf = ({ description, photos, title }: Checked) =>
  JSON.stringify([title, description, photos.map(({ caption, is_chosen }) => is_chosen && caption)]);

function DraftForm({
  draft: current,
  onSaved,
  onReload,
  onPhotoError,
}: {
  draft: ListingDraft;
  onSaved: () => void;
  onReload: () => Promise<unknown>;
  onPhotoError: () => void;
}) {
  const { saveListing } = useSiteWrites();
  // As it was opened: read again under the form, a newer version would go with the texts of the one before.
  const [draft] = useState(current);
  const newest = new Map(current.photos.map(({ images, photo_id }) => [photo_id, images]));
  // Only the addresses of the photos are of the last reading.
  const photos = draft.photos.map((photo) => ({
    ...photo,
    images: photo.images.length > 0 ? (newest.get(photo.photo_id) ?? photo.images) : [],
  }));
  const { code, has_changed_text, is_chosen: isOnSite, new_photos, property_id: id, source_hash, version } = draft;
  const [failure, setFailure] = useState<Error>();
  // What the server found in these texts. With another text it looks again.
  const [found, setFound] = useState<{ texts: string; message: string }>();
  const [isCompared, setCompared] = useState(false);
  const isCopiedRead = useListedProperty(id).data !== undefined;
  const [isEarly, setEarly] = useState(false);
  // The address that did not open, of each photo: one read again is tried again. Nobody saw it, so it is not published.
  const [broken, setBroken] = useState<Record<string, string>>({});
  const isSeen = ({ images, photo_id }: Pick<(typeof photos)[number], "images" | "photo_id">) =>
    images.length > 0 && broken[photo_id] !== images[0].url;
  const ref = useRef<HTMLFormElement>(null);
  const saidLate = useLateFailure(unconfirmed, { recordId: id });
  const form = useForm<z.input<typeof listingSchema>, unknown, Checked>({
    resolver: zodResolver(listingSchema),
    defaultValues: {
      title: draft.site_title ?? "",
      description: draft.site_description ?? "",
      // Never chosen before, all of them start marked. One without an image is still being prepared, or failed, and the
      // server refuses it: it has no box to be unmarked.
      photos: photos.map(({ caption, images, is_chosen, photo_id }) => ({
        photo_id,
        is_chosen: images.length > 0 && (is_chosen || version === 0),
        caption: caption ?? "",
      })),
      is_checked: false,
    },
  });
  const { control, register } = form;
  const { errors, isDirty, isSubmitting } = form.formState;

  async function save(values: Checked) {
    setFailure(undefined);
    // Who saves says that everything the public will see was read.
    setEarly(!isCopiedRead);
    if (!isCopiedRead) return;
    const texts = textsOf(values);
    try {
      await saveListing(id, version, {
        source_hash,
        title: values.title || null,
        description: values.description || null,
        photos: values.photos
          .filter(({ is_chosen }, index) => is_chosen && isSeen(photos[index]))
          .map(({ caption, photo_id }) => ({ photo_id, caption: caption || null })),
        is_checked: values.is_checked,
        accepts_findings: found?.texts === texts,
        // One without an image, or that did not open, was not offered: the list goes on telling of it.
        seen_photo_ids: photos.filter(isSeen).map(({ photo_id }) => photo_id),
      });
    } catch (error) {
      if (saidLate(error)) return;
      if (error instanceof ApiError && error.status === 422 && error.detail?.field === "accepts_findings") {
        form.setValue("is_checked", false);
        setFound({ texts, message: error.detail.message });
        return;
      }
      if (!showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success(isOnSite ? "Textos e fotos salvos." : "Imóvel escolhido para o site.");
    // Closed while it was being saved: another one may be open now.
    if (ref.current?.isConnected) onSaved();
  }

  return (
    <form
      ref={ref}
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (!isSubmitting) void form.handleSubmit(save)();
      }}
    >
      {failure && (
        <SaveFailure error={failure} unconfirmed={maybeDone(failure, "o imóvel foi para o site", "confira na lista antes de repetir")} onReload={onReload} />
      )}
      <div className="space-y-1 text-sm">
        <p className="font-semibold wrap-anywhere">
          {draft.title}, {code}
        </p>
        <p>O público vê só o que está aqui e o dia em que o imóvel entrou no site.</p>
      </div>
      <Copied id={id} />
      <FormField label="Título no site" help={`Sem título próprio, aparece: ${draft.automatic_title}.`} error={errors.title?.message}>
        {(field) => <Input {...field} {...register("title")} autoComplete="off" />}
      </FormField>
      <FormField label="Descrição no site" error={errors.description?.message}>
        {(field) => <Textarea {...field} {...register("description")} rows={8} />}
      </FormField>
      {has_changed_text && !isCompared && (
        <Compared
          text={draft.property_description}
          onUse={() => {
            form.setValue("description", draft.property_description ?? "", { shouldDirty: true });
            setCompared(true);
            form.setFocus("description");
          }}
          onKeep={() => {
            setCompared(true);
            form.setFocus("description");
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
            Tire fotos com pessoas, placas, documentos, o nome do condomínio ou o número do imóvel. Abra a foto para ver no tamanho do site. {photoLate}
          </p>
        )}
        {new_photos > 0 && (
          <p className="text-sm font-semibold">
            {new_photos === 1 ? "1 foto nova não está no site." : `${new_photos} fotos novas não estão no site.`} Marque as que devem aparecer.
          </p>
        )}
        {/* Only of the server: the marks and the captions have their own place. */}
        {errors.photos?.message && (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>{errors.photos.message}</FormAlert>
          </div>
        )}
        <ul className="grid gap-4 sm:grid-cols-2">
          {photos.map(({ images, photo_id }, index) => (
            <li key={photo_id} className="min-w-0 space-y-2 rounded-lg border p-3 text-sm">
              {isSeen({ images, photo_id }) ? (
                <a
                  href={images.at(-1)?.url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="block rounded-md focus-visible:outline-2 focus-visible:outline-ring"
                >
                  {/* The browser asks the storage directly: the image cache of Next would keep a copy. */}
                  {/* eslint-disable-next-line @next/next/no-img-element */}
                  <img
                    src={images[0].url}
                    srcSet={images.map(({ url, width }) => `${url} ${width}w`).join(", ")}
                    sizes="(min-width: 640px) 24rem, 100vw"
                    alt={`Foto ${index + 1} de ${photos.length}`}
                    loading="lazy"
                    onError={() => {
                      setBroken((known) => ({ ...known, [photo_id]: images[0].url }));
                      onPhotoError();
                    }}
                    className="aspect-4/3 w-full rounded-md bg-muted object-contain"
                  />{" "}
                  <span className="sr-only">(abre em outra aba)</span>
                </a>
              ) : images[0] ? (
                <p role="status">
                  A foto {index + 1} não abriu, e fica fora do site se você salvar assim. Para tentar de novo, feche e abra esta conferência.
                </p>
              ) : (
                <p>A foto {index + 1} ainda está sendo preparada, ou não deu para preparar.</p>
              )}
              {isSeen({ images, photo_id }) && (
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
      {isEarly && !isCopiedRead && (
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
      <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
        {isOnSite ? "Salvar" : "Salvar e pôr no site"}
      </FormSheetFooter>
    </form>
  );
}

function Compared({ text, onUse, onKeep }: { text: string | null | undefined; onUse: () => void; onKeep: () => void }) {
  return (
    <div className="space-y-3 rounded-lg border p-4 text-sm">
      <p>O texto do imóvel mudou depois que você conferiu o do site. O do site está no campo acima.</p>
      <div className="space-y-1">
        <p className="font-semibold">No imóvel</p>
        <p className="whitespace-pre-line wrap-anywhere">{text || "Sem descrição."}</p>
      </div>
      <div className="flex flex-wrap gap-3">
        <Button type="button" variant="outline" className="h-11 md:h-9" onClick={onUse}>
          Usar o do imóvel
        </Button>
        <Button type="button" variant="outline" className="h-11 md:h-9" onClick={onKeep}>
          Manter o do site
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

// What goes to the site as it is in the property. Its private data are not here, and are not told as missing.
function Copied({ id }: { id: string }) {
  const headingRef = useRef<HTMLParagraphElement>(null);
  const query = useListedProperty(id);
  return (
    <div className="space-y-3 rounded-lg border p-4">
      <p ref={headingRef} tabIndex={-1} className="text-sm font-semibold">
        Vem do imóvel. Mudou no imóvel, muda no site.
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
