"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { FieldProblem } from "@/components/shared/field-problem";
import { focusNext, rowAfter, useAfterRedraw, useRemovalLanding } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { RecordBlock } from "@/components/shared/record-block";
import { RecordSection } from "@/components/shared/record-section";
import { shownElement } from "@/components/shared/shown-element";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { usePropertyPermissions, type Property } from "../../shared/api/use-properties";
import { tooLong } from "../../shared/text";
import { photoFailure } from "../api/use-photo-uploads";
import { usePhotos, usePhotoWrites, type Photo } from "../api/use-photos";
import { PhotoUpload } from "./photo-upload";
import { PropertyForm, PropertySheet, type PropertyFormProps } from "./property-form";
import { useEditors, type Editor } from "./use-editors";

const orderChanged = "As fotos deste imóvel mudaram em outro lugar. Confira a ordem e tente de novo.";
const captionSchema = z.object({
  caption: z.string().superRefine((caption, context) => {
    const message = tooLong(caption, 120);
    if (message) context.addIssue({ code: "custom", message });
  }),
});

export function PhotosSection({ property, ...section }: { id: string; title: string; property: Property }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { canWrite } = usePropertyPermissions();
  const query = usePhotos(property.id);
  const { reorder } = usePhotoWrites(property.id);
  const editorOf = useEditors();
  const afterRedraw = useAfterRedraw();
  const [moving, setMoving] = useState(false);
  const [moved, setMoved] = useState("");
  const photos = query.data?.data ?? [];

  function land(id: string, label: string) {
    const row = shownElement(`[id="${id}"]`);
    if (!row) {
      if (document.activeElement === document.body) headingRef.current?.focus();
      return;
    }
    focusNext(row, row.querySelector<HTMLElement>(`[data-move="${label}"][aria-disabled="false"]`) ?? row);
  }

  async function move(id: string, label: string, to: number) {
    if (!query.data || moving) return;
    const ids = photos.map((photo) => photo.id).filter((other) => other !== id);
    ids.splice(to, 0, id);
    setMoving(true);
    setMoved("");
    try {
      await reorder(query.data.meta.version, ids);
      setMoved(`Foto movida para a posição ${to + 1} de ${ids.length}.`);
    } catch (error) {
      const changed = error instanceof ApiError && (error.detail?.code === "conflict" || error.status === 422);
      toast.error(changed ? orderChanged : photoFailure(error));
    } finally {
      setMoving(false);
      afterRedraw(() => land(id, label));
    }
  }

  return (
    <RecordSection {...section} headingRef={headingRef}>
      {canWrite && <PhotoUpload propertyId={property.id} savedCount={query.data && photos.length} />}
      <RecordBlock query={query} headingRef={headingRef} what="as fotos">
        {() =>
          photos.length === 0 ? (
            <p className="text-sm text-muted-foreground">Nenhuma foto.</p>
          ) : (
            <ul className="grid gap-4 sm:grid-cols-2 2xl:grid-cols-3">
              {photos.map((photo, index) => (
                <PhotoCard
                  key={photo.id}
                  photo={photo}
                  position={index + 1}
                  count={photos.length}
                  property={property}
                  canWrite={canWrite}
                  moving={moving}
                  editor={editorOf(photo.id)}
                  headingRef={headingRef}
                  onMove={(label, to) => void move(photo.id, label, to)}
                />
              ))}
            </ul>
          )
        }
      </RecordBlock>
      <p role="status" className="sr-only">
        {moved}
      </p>
    </RecordSection>
  );
}

function PhotoCard({
  photo,
  position,
  count,
  property,
  canWrite,
  moving,
  editor,
  headingRef,
  onMove,
}: {
  photo: Photo;
  position: number;
  count: number;
  property: Property;
  canWrite: boolean;
  moving: boolean;
  editor: Editor;
  headingRef: React.RefObject<HTMLElement | null>;
  onMove: (label: string, to: number) => void;
}) {
  const { caption, id, is_cover, status } = photo;
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRemovalLanding();
  const { prepareAgain, remove } = usePhotoWrites(property.id);
  const [busy, setBusy] = useState(false);

  async function act(action: () => Promise<unknown>, done?: string) {
    setBusy(true);
    try {
      await action();
      if (done) toast.success(done);
    } catch (error) {
      if (!(error instanceof ApiError && error.status === 404)) toast.error(photoFailure(error));
    } finally {
      setBusy(false);
    }
  }

  function confirmRemoval() {
    const row = rowRef.current;
    landingRef.current = (row && rowAfter(row)) ?? headingRef.current;
    void act(() => remove(id), "Foto removida.");
  }

  const mover = (label: string, to: number) => {
    const off = moving || to < 0 || to >= count || to === position - 1;
    return (
      <Button
        variant="outline"
        className="h-11 aria-disabled:opacity-50 md:h-9"
        aria-label={`${label} foto ${position}`}
        aria-disabled={off}
        data-move={label}
        onClick={() => {
          if (!off) onMove(label, to);
        }}
      >
        {label}
      </Button>
    );
  };

  return (
    <li
      id={id}
      ref={rowRef}
      tabIndex={-1}
      aria-label={`Foto ${position} de ${count}`}
      className="flex min-w-0 flex-col gap-2 rounded-lg border p-2 text-sm"
    >
      <div className="relative flex aspect-4/3 items-center justify-center overflow-hidden rounded-md bg-muted p-4 text-center">
        <PhotoImage photo={photo} position={position} />
        {is_cover && <Badge className="absolute top-2 left-2">Capa</Badge>}
      </div>
      {caption && <p className="wrap-anywhere">{caption}</p>}
      {canWrite && (
        <div className="mt-auto flex flex-wrap gap-2">
          {status === "failed" && (
            <Button
              variant="outline"
              className="h-11 aria-disabled:opacity-50 md:h-9"
              aria-label={`Tentar novamente foto ${position}`}
              aria-disabled={busy}
              onClick={() => {
                if (!busy) void act(() => prepareAgain(id));
              }}
            >
              Tentar novamente
            </Button>
          )}
          {count > 1 && (
            <>
              {mover("Antes", position - 2)}
              {mover("Depois", position)}
              {position > 2 && mover("Para o início", 0)}
            </>
          )}
          <Button
            variant="outline"
            className="h-11 md:h-9"
            aria-label={`Legenda da foto ${position}`}
            onClick={(event) => editor.show(event.currentTarget)}
          >
            Legenda
          </Button>
          <ConfirmDialog
            trigger={
              <Button
                variant="outline"
                className="h-11 aria-disabled:opacity-50 md:h-9"
                aria-label={`Remover foto ${position}`}
                aria-disabled={busy}
              >
                Remover
              </Button>
            }
            title="Remover esta foto?"
            description="Ela será apagada de vez. Não é possível restaurar."
            confirmLabel="Remover foto"
            onConfirm={confirmRemoval}
            headingRef={landingRef}
          />
          <PropertySheet title={`Legenda da foto ${position}`} property={property} editor={editor}>
            {(props) => <CaptionForm {...props} photo={photo} />}
          </PropertySheet>
        </div>
      )}
    </li>
  );
}

function PhotoImage({ photo, position }: { photo: Photo; position: number }) {
  const { caption, status, versions } = photo;
  if (status === "preparing") return <p className="text-muted-foreground">Preparando…</p>;
  if (status === "failed") return <FieldProblem>Não foi possível preparar esta foto.</FieldProblem>;
  return (
    // The browser asks the storage directly: the image cache of Next would keep a copy.
    // eslint-disable-next-line @next/next/no-img-element
    <img
      src={versions[0]?.url}
      srcSet={versions.map(({ url, width }) => `${url} ${width}w`).join(", ")}
      sizes="(min-width: 640px) 24rem, 90vw"
      alt={caption || `Foto ${position}`}
      loading="lazy"
      className="absolute inset-0 size-full object-contain"
    />
  );
}

function CaptionForm({ photo, ...props }: PropertyFormProps & { photo: Photo }) {
  const { saveCaption } = usePhotoWrites(props.property.id);
  const form = useForm({ resolver: zodResolver(captionSchema), defaultValues: { caption: photo.caption ?? "" } });
  return (
    <PropertyForm {...props} form={form} save={({ caption }) => saveCaption(photo.id, caption)} done="Legenda salva.">
      <FormField
        label="Legenda"
        help="Não escreva nome, telefone nem o número do imóvel."
        error={form.formState.errors.caption?.message}
      >
        {(aria) => <Input {...aria} {...form.register("caption")} autoComplete="off" />}
      </FormField>
    </PropertyForm>
  );
}
