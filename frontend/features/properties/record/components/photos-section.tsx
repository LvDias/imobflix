"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { FieldProblem } from "@/components/shared/field-problem";
import { focusNext, rowAfter, useAfterRedraw, useRemovalLanding } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { dropDoubt, saidDoubt } from "@/components/shared/lasting-notice";
import { RecordBlock } from "@/components/shared/record-block";
import { nothingYet, useRowNote } from "@/components/shared/record-rows";
import { RecordSection } from "@/components/shared/record-section";
import { shownElement } from "@/components/shared/shown-element";
import { useLostReading, useTyped, type OnTyped } from "@/components/shared/use-lost-reading";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { useCanEditProperty, type Property } from "../../shared/api/use-properties";
import { counted } from "../../shared/format";
import { tooLong } from "../../shared/text";
import { capitalized, propertyAlbum, type PhotoAlbum } from "../api/photo-album";
import { photoFailure } from "../api/use-photo-uploads";
import { usePhotos, usePhotoWrites, type Photo, type PhotosWaiting } from "../api/use-photos";
import { PhotoUpload } from "./photo-upload";
import { RecordForm, RecordSheet, type RecordFormProps } from "./record-form";
import { useEditors, type Editor } from "./use-editors";

const captionSchema = z.object({
  caption: z.string().superRefine((caption, context) => {
    const message = tooLong(caption, 120);
    if (message) context.addIssue({ code: "custom", message });
  }),
});

export function PhotosSection({ property, ...section }: { id: string; title: string; property: Property }) {
  return <AlbumSection {...section} album={propertyAlbum(property.id)} canWrite={useCanEditProperty(property)} />;
}

export function AlbumSection({
  album,
  canWrite,
  ...section
}: {
  id: string;
  title: string;
  album: PhotoAlbum;
  canWrite: boolean;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <RecordSection {...section} headingRef={headingRef}>
      <AlbumPhotos album={album} canWrite={canWrite} headingRef={headingRef} />
    </RecordSection>
  );
}

// `headingRef` takes the focus when the photo that had it is gone.
export function AlbumPhotos({
  album,
  canWrite,
  headingRef,
}: {
  album: PhotoAlbum;
  canWrite: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  const query = usePhotos(album);
  const { reorder } = usePhotoWrites(album);
  const editorOf = useEditors();
  const [captioned, setCaptioned] = useState("");
  const [isTyped, setTyped] = useState(false);
  useLostReading({ ...editorOf(captioned), isTyped }, Boolean(query.data), headingRef);
  const afterRedraw = useAfterRedraw();
  const [moving, setMoving] = useState(false);
  const [moved, setMoved] = useState("");
  const photos = query.data?.data ?? [];
  const { photos_waiting: waiting } = query.data?.meta ?? {};
  const failed = photos.filter(({ status }) => status === "failed").length;
  const nameOf = (count: number) => counted(count, album.one, album.many);
  useRowNote(query.data && failed === 0 && (photos.length > 0 ? nameOf(photos.length) : nothingYet));
  useRowNote(failed > 0 && `${failed} de ${nameOf(photos.length)} com problema`, true);
  useRowNote(waiting && `${waiting.count === 1 ? "Falta" : "Faltam"} ${nameOf(waiting.count)}`, true);

  function land(id: string, label: string) {
    const row = shownElement(`[id="${id}"]`);
    const button = row?.querySelector<HTMLElement>(`[data-move="${label}"][aria-disabled="false"]`);
    focusNext(row, button ?? row ?? headingRef.current);
  }

  const orderKey = album.photosKey.join();
  async function move(id: string, label: string, to: number) {
    if (!query.data || moving) return;
    const ids = photos.map((photo) => photo.id).filter((other) => other !== id);
    ids.splice(to, 0, id);
    setMoving(true);
    setMoved("");
    try {
      await reorder(query.data.meta.version, ids);
      dropDoubt(orderKey);
      setMoved(`${capitalized(album.one)} movida para a posição ${to + 1} de ${ids.length}.`);
    } catch (error) {
      if (saidDoubt(error, orderKey, `a ordem das ${album.many} mudou`, "confira a ordem antes de repetir")) return;
      const changed = error instanceof ApiError && (error.detail?.code === "conflict" || error.status === 422);
      toast.error(changed ? `As ${album.many} ${album.ofPlace} mudaram em outro lugar. Confira a ordem e tente de novo.` : photoFailure(error));
    } finally {
      setMoving(false);
      afterRedraw(() => land(id, label));
    }
  }

  return (
    <>
      {canWrite && <PhotoUpload album={album} savedCount={query.data && photos.length} />}
      {query.data?.meta.photos_waiting && <Waiting {...query.data.meta.photos_waiting} max={album.max} />}
      <RecordBlock query={query} headingRef={headingRef} what={`as ${album.many}`}>
        {() =>
          photos.length === 0 ? (
            <p className="text-sm text-muted-foreground">Nenhuma {album.one}.</p>
          ) : (
            // By the room of the section, and not of the screen: at 1024px the column beside it takes half.
            <div className="@container">
              <ul className="grid gap-3 @min-[17rem]:grid-cols-2 @min-[44rem]:grid-cols-3">
                {photos.map((photo, index) => (
                  <PhotoCard
                    key={photo.id}
                    photo={photo}
                    position={index + 1}
                    count={photos.length}
                    album={album}
                    canWrite={canWrite}
                    moving={moving}
                    editor={editorOf(photo.id)}
                    onCaption={setCaptioned}
                    onTyped={setTyped}
                    headingRef={headingRef}
                    onMove={(label, to) => void move(photo.id, label, to)}
                  />
                ))}
              </ul>
            </div>
          )
        }
      </RecordBlock>
      <p role="status" className="sr-only">
        {moved}
      </p>
    </>
  );
}

// Of a property that came from an agency. A state, and not a task: it leaves when none is missing.
function Waiting({ count, reason, max }: PhotosWaiting & { max: number }) {
  const one = count === 1;
  const missing = one ? "Falta 1 foto deste imóvel" : `Faltam ${count} fotos deste imóvel`;
  const texts: Record<PhotosWaiting["reason"], string> = {
    arriving: `${missing}. ${one ? "Ela chega sozinha" : "Elas chegam sozinhas"}.`,
    paused: `${missing}.`,
    no_space: `${missing}. Libere espaço para ${one ? "recebê-la" : "recebê-las"}.`,
    too_many: `${missing}, que já tem ${max}. ${one ? "Remova uma para recebê-la" : "Remova alguma para receber as que faltam"}.`,
  };
  return <p className="text-sm">{texts[reason]}</p>;
}

// Two photos in a line leave little room: the words go to a second line, and do not push the button out.
const action = "h-auto min-h-11 px-3 whitespace-normal aria-disabled:opacity-50 md:min-h-9";

function PhotoCard({
  photo,
  position,
  count,
  album,
  canWrite,
  moving,
  editor,
  onCaption,
  onTyped,
  headingRef,
  onMove,
}: {
  photo: Photo;
  position: number;
  count: number;
  album: PhotoAlbum;
  canWrite: boolean;
  moving: boolean;
  editor: Editor;
  onCaption: (id: string) => void;
  onTyped: OnTyped;
  headingRef: React.RefObject<HTMLElement | null>;
  onMove: (label: string, to: number) => void;
}) {
  const { caption, id, is_cover, status } = photo;
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRemovalLanding();
  const { prepareAgain, readAgain, remove } = usePhotoWrites(album);
  const name = `${album.one} ${position}`;
  const [busy, setBusy] = useState(false);
  const [isOpen, setOpen] = useState(false);
  const actionsId = useId();

  const preparation = `a ${album.one} está sendo preparada`;
  // `what`: "a foto foi removida". With the photo, it is the key of the action.
  async function act(what: string, action: () => Promise<unknown>, done?: string, next = `confira as ${album.many} antes de repetir`) {
    const key = `${id}-${what}`;
    setBusy(true);
    try {
      await action();
      dropDoubt(key);
      if (done) toast.success(done);
    } catch (error) {
      if (saidDoubt(error, key, what, next)) return;
      if (!(error instanceof ApiError && error.status === 404)) toast.error(photoFailure(error));
    } finally {
      setBusy(false);
    }
  }

  function confirmRemoval() {
    const row = rowRef.current;
    landingRef.current = (row && rowAfter(row)) ?? headingRef.current;
    void act(`a ${album.one} foi removida`, async () => {
      await remove(id);
      dropDoubt(`${id}-${preparation}`);
    }, `${capitalized(album.one)} removida.`);
  }

  const mover = (label: string, to: number) => {
    const off = moving || to < 0 || to >= count || to === position - 1;
    return (
      <Button
        variant="outline"
        className={action}
        aria-label={`${label} ${name}`}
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
      aria-label={`${capitalized(name)} de ${count}`}
      className="flex min-w-0 flex-col gap-2 self-start rounded-lg border p-2 text-sm"
    >
      <div className="relative flex aspect-4/3 min-h-fit items-center justify-center overflow-hidden rounded-md bg-muted p-2 text-center">
        <PhotoImage photo={photo} position={position} album={album} />
        {is_cover && <Badge className="absolute top-2 left-2">Capa</Badge>}
      </div>
      {caption && <p className="wrap-anywhere">{caption}</p>}
      {canWrite && status === "failed" && <p>Se tentar de novo não resolver, remova e envie um print dela.</p>}
      {canWrite && status === "failed" && (
        <Button
          variant="outline"
          className={action}
          aria-label={`Tentar novamente ${name}`}
          aria-disabled={busy}
          onClick={() => {
            if (busy) return;
            // The button leaves when the photo is being prepared, or is ready.
            const next = "se Tentar novamente ainda aparecer, toque nele";
            void act(preparation, () => prepareAgain(id), undefined, next);
          }}
        >
          Tentar novamente
        </Button>
      )}
      {canWrite && (
        <Button
          variant="outline"
          className={action}
          aria-label={`Mais ações da ${name}`}
          aria-expanded={isOpen}
          aria-controls={actionsId}
          onClick={() => setOpen(!isOpen)}
        >
          Mais ações
        </Button>
      )}
      {/* Only hidden: the focus comes back to the button that opened the caption or the question. */}
      {canWrite && (
        <div id={actionsId} hidden={!isOpen && status !== "failed"} className="grid gap-2">
          <div hidden={!isOpen} className="grid gap-2">
            {position > 1 && !is_cover && mover(status === "ready" ? "Tornar capa" : "Para o início", 0)}
            {count > 1 && (
              <>
                {mover("Antes", position - 2)}
                {mover("Depois", position)}
              </>
            )}
            <Button
              variant="outline"
              className={action}
              aria-label={`Legenda da ${name}`}
              onClick={(event) => {
                onCaption(id);
                editor.show(event.currentTarget);
              }}
            >
              Legenda
            </Button>
          </div>
          {/* In one place, so that its question stays when the photo fails behind it. Then the sentence above asks for it. */}
          <ConfirmDialog
            trigger={
              <Button
                variant="outline"
                className={action}
                aria-label={`Remover ${name}`}
                aria-disabled={busy}
              >
                Remover
              </Button>
            }
            title={`Remover esta ${album.one}?`}
            description="Ela será apagada de vez. Não é possível restaurar."
            confirmLabel={`Remover ${album.one}`}
            onConfirm={confirmRemoval}
            headingRef={landingRef}
          />
          <RecordSheet
            title={`Legenda da ${name}`}
            record={photo}
            reload={async () => (await readAgain())?.data.find((other) => other.id === id)}
            editor={editor}
          >
            {(props) => <CaptionForm {...props} album={album} onTyped={onTyped} />}
          </RecordSheet>
        </div>
      )}
    </li>
  );
}

function PhotoImage({ photo, position, album }: { photo: Photo; position: number; album: PhotoAlbum }) {
  const { caption, status, versions } = photo;
  if (status === "preparing") return <p className="text-muted-foreground">Preparando…</p>;
  if (status === "failed") return <FieldProblem>Não foi possível preparar esta {album.one}.</FieldProblem>;
  if (versions.length === 0) return null;
  const image = (
    // The browser asks the storage directly: the image cache of Next would keep a copy.
    // eslint-disable-next-line @next/next/no-img-element
    <img
      src={versions[0].url}
      srcSet={versions.map(({ url, width }) => `${url} ${width}w`).join(", ")}
      sizes="(min-width: 640px) 24rem, 50vw"
      alt={caption || album.altOf(position)}
      loading="lazy"
      className="absolute inset-0 size-full object-contain"
    />
  );
  const whole = versions.at(-1);
  if (!album.opensWhole || !whole) return image;
  return (
    <a
      href={whole.url}
      target="_blank"
      rel="noopener noreferrer"
      className="absolute inset-0 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
    >
      {image}{" "}
      <span className="sr-only">(abre em outra aba)</span>
    </a>
  );
}

function CaptionForm({
  record: photo,
  album,
  onTyped,
  ...props
}: RecordFormProps<Photo> & { album: PhotoAlbum; onTyped: OnTyped }) {
  const { readRecord, saveCaption } = usePhotoWrites(album);
  const form = useForm({ resolver: zodResolver(captionSchema), defaultValues: { caption: photo.caption ?? "" } });
  useTyped(form.formState, onTyped);
  return (
    <RecordForm
      {...props}
      form={form}
      onGone={() => void readRecord()}
      save={({ caption }) => saveCaption(photo.id, caption)}
      done="Legenda salva."
    >
      <FormField
        label="Legenda"
        help={album.captionHelp}
        error={form.formState.errors.caption?.message}
      >
        {(aria) => <Input {...aria} {...form.register("caption")} autoComplete="off" />}
      </FormField>
    </RecordForm>
  );
}
