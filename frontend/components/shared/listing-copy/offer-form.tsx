"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { FormProvider, useForm, useWatch, type Path } from "react-hook-form";
import { toast } from "sonner";
import { maybeDone } from "@/components/shared/failure-text";
import { FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { FormSteps, useFormSteps, type FormStep } from "@/components/shared/form-steps";
import { RecordBlock } from "@/components/shared/record-block";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { CopyFields, notRead } from "./copy-fields";
import { copyToSave, copyValues, textsOf, type Finding } from "./copy-schema";
import { blockOf, holdWords, type DeskDraft, type DeskRow } from "./holds";
import { AudienceFields, NoAuthorization, PartnersFields, PlacesFields } from "./offer-fields";
import { OfferReview, type Preview } from "./offer-review";
import { crecisOf, offerSchema, type CheckedOffer, type OfferValues } from "./offer-schema";
import { useDeskDraft, useDeskWrites } from "./use-desk";
import { useOwnProperty } from "./use-own-property";
import { photosLast, renewsPhotos, useSeenPhotos } from "./use-seen-photos";

type Part = "readers" | "partners";
type Props = {
  onSaved: () => void;
  Preview: Preview;
  // From "Pôr um imóvel", where the catalogue is what the person came for.
  isOffering?: boolean;
  // Only one of its blocks, without the texts.
  only?: Part;
};

const unconfirmed = "Não deu para confirmar se o imóvel foi para o catálogo. Confira na lista antes de repetir.";

const partSaved = { readers: "Quem vê foi salvo.", partners: "Autorização confirmada." };

const isWithoutAuthorization = (hold: DeskDraft["holds"][number]) => hold === "no_authorization" || hold === "authorization_without_file";

// The steps of `docs/product/screens/catalogue-offer.md`: one decision in each, and one request at the end.
export function OfferForm({
  id,
  titleRef,
  ...props
}: Props & {
  id: string;
  titleRef: React.RefObject<HTMLElement | null>;
}) {
  const { reloadDraft } = useDeskWrites();
  // One block shows no photo.
  const query = useDeskDraft(id, props.only ? undefined : renewsPhotos);
  const { dataUpdatedAt } = query;
  const [turn, setTurn] = useState(0);
  return (
    <RecordBlock query={query} headingRef={titleRef} what="este imóvel">
      {(draft) => {
        const ended = props.only === "partners" && draft.holds.find(isWithoutAuthorization);
        if (ended) return <NoAuthorization reason={holdWords[ended].reason} propertyId={id} />;
        return (
          <DraftForm
            key={turn}
            {...props}
            draft={draft}
            // After the computer slept. A photo that fails with a new address is not asked for again and again.
            onPhotoError={() => {
              if (Date.now() - dataUpdatedAt > photosLast) void query.refetch({ cancelRefetch: false });
            }}
            onReload={async () => {
              await reloadDraft(id);
              setTurn((last) => last + 1);
            }}
          />
        );
      }}
    </RecordBlock>
  );
}

function startOf(draft: DeskDraft, { hasSite, isOffering, part }: { hasSite: boolean; isOffering: boolean; part?: Part }): OfferValues {
  const { audience, copy_description, copy_title, is_on_site, photos, readers, version } = draft;
  const isNew = version === 0;
  return {
    ...copyValues({ title: copy_title, description: copy_description, photos, version }),
    // One block goes with the texts as they were checked.
    is_checked: part !== undefined,
    is_on_site: is_on_site || (isNew && hasSite),
    is_in_catalogue: Boolean(audience) || ((isNew || isOffering) && !blockOf(draft)),
    audience: audience ?? "everyone",
    readers,
    creci: "",
    confirms_partners: false,
  };
}

function toastOf(draft: DeskDraft, { is_in_catalogue, is_on_site }: CheckedOffer, saved: DeskRow) {
  if (is_in_catalogue && !draft.audience) {
    return saved.is_shown ? "Imóvel no catálogo." : "Escolha salva. Veja na lista o que falta.";
  }
  if (!is_in_catalogue && draft.audience) return "Imóvel fora do catálogo.";
  return is_on_site && !draft.is_on_site ? "Imóvel escolhido para o site." : "Textos e fotos salvos.";
}

function DraftForm({
  draft: current,
  onSaved,
  onReload,
  onPhotoError,
  Preview,
  isOffering = false,
  only,
}: Props & { draft: DeskDraft; onReload: () => Promise<unknown>; onPhotoError: () => void }) {
  // As it was opened: read again under the form, a newer version would go with the texts of the one before.
  const [draft] = useState(current);
  const seen = useSeenPhotos(draft.photos, current.photos, onPhotoError);
  const isCopiedRead = useOwnProperty(draft.property_id).data !== undefined;
  const { save: saveOffer } = useDeskWrites();
  const { audience: wasSeenBy, holds, is_on_site: wasOnSite, property_id: id, source_hash, version } = draft;
  // A save says that the texts were checked, so while they wait for it nobody saves without seeing them.
  const part = holds.includes("not_checked") ? undefined : only;
  const hasAuthorization = !holds.some(isWithoutAuthorization);
  // Taking somebody off the list never waits for the authorization.
  const asksPartners = part !== "readers" && (!wasSeenBy || (hasAuthorization && holds.includes("partners_not_confirmed")));
  const hasSite = useCurrentUser().data?.site_enabled === true;
  const [failure, setFailure] = useState<Error>();
  const [found, setFound] = useState<Finding>();
  const ref = useRef<HTMLFormElement>(null);
  const saidLate = useLateFailure(unconfirmed, { recordId: id });
  const form = useForm<OfferValues, unknown, CheckedOffer>({
    resolver: zodResolver(offerSchema(asksPartners)),
    defaultValues: startOf(draft, { hasSite, isOffering, part }),
  });
  const { control } = form;
  const { isDirty, isSubmitting } = form.formState;
  const [isInCatalogue, isOnSite] = useWatch({ control, name: ["is_in_catalogue", "is_on_site"] });

  type Step = FormStep & { fields: Path<OfferValues>[] };
  const readers: Step = { title: "Quem vê no catálogo", fields: ["audience", "readers", "creci"], content: <AudienceFields draft={draft} /> };
  // Confirming would save "chosen" with nobody, so the list comes first.
  const hasNobody = wasSeenBy === "chosen" && draft.readers.length === 0;
  const partners: Step = {
    title: "Autorização do proprietário",
    fields: ["confirms_partners"],
    content: <PartnersFields draft={draft} isAlone={part === "partners" && !hasNobody} />,
  };
  const whole: Step[] = [
    {
      title: "Textos e fotos",
      fields: ["title", "description", "photos", "is_checked"],
      content: <CopyFields property={draft} seen={seen} serves="both" isOnSite={wasOnSite} found={found} />,
    },
    { title: "Onde aparece", fields: ["is_on_site", "is_in_catalogue"], content: <PlacesFields draft={draft} /> },
    ...(isInCatalogue ? [readers, ...(asksPartners ? [partners] : [])] : []),
  ];
  const ofPart = { readers: [readers], partners: hasNobody ? [readers, partners] : [partners] };
  const chosen = part ? ofPart[part] : whole;
  const hasReview = !part && isInCatalogue;
  const steps = useFormSteps(form, [...chosen.map(({ fields }) => fields), ...(hasReview ? [[]] : [])]);
  const isReviewing = hasReview && steps.current === chosen.length;
  const review: FormStep = {
    title: "Como os outros vão ver",
    // Drawn from what is in the form, so only when the person gets there.
    content: isReviewing && (
      <OfferReview
        draft={{ ...draft, photos: seen.photos.map((photo) => (seen.isSeen(photo) ? photo : { ...photo, images: [] })) }}
        Preview={Preview}
      />
    ),
  };

  async function save(values: CheckedOffer) {
    setFailure(undefined);
    const texts = textsOf(values);
    const { audience, confirms_partners, is_in_catalogue, is_on_site } = values;
    let saved: DeskRow;
    try {
      saved = await saveOffer(id, version, {
        source_hash,
        ...copyToSave(values, seen.seenIds),
        is_on_site,
        is_in_catalogue,
        audience,
        readers: is_in_catalogue && audience === "chosen" ? crecisOf(values.readers) : [],
        confirms_partners: is_in_catalogue && confirms_partners,
        accepts_findings: part !== undefined || found?.texts === texts,
        keeps_new_photos: part !== undefined,
      });
    } catch (error) {
      if (saidLate(error)) return;
      if (error instanceof ApiError && error.status === 422 && error.detail?.field === "accepts_findings") {
        form.setValue("is_checked", false);
        setFound({ texts, message: error.detail.message });
        form.setError("is_checked", { message: "Confira o aviso acima e marque de novo." });
        return steps.showProblem();
      }
      const formNames = { is_on_site: "is_in_catalogue" };
      const refused = error instanceof ApiError ? error.detail?.field : undefined;
      const field = refused === "is_on_site" ? formNames[refused] : refused;
      // One of a block that is not open would be refused in silence.
      const isHere = chosen.some(({ fields }) => fields.some((name) => name === field));
      if (isHere && showFieldFailure(form, error, formNames)) steps.showProblem();
      else if (error instanceof Error) setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success(part ? partSaved[part] : toastOf(draft, values, saved));
    // Closed while it was being saved: another one may be open now.
    if (ref.current?.isConnected) onSaved();
  }

  const submit = () => form.handleSubmit(save, () => steps.showProblem())();
  function goOn() {
    if (part || isCopiedRead) {
      void steps.submit(submit);
      return;
    }
    // Who saves the texts says that everything the others will see was read.
    form.setError("is_checked", { message: notRead });
    steps.showProblem();
  }
  const goesToCatalogue = isInCatalogue && !wasSeenBy;
  const goesToSite = isOnSite && !wasOnSite;
  const saveLabel =
    part === "partners"
      ? "Confirmar"
      : goesToCatalogue && goesToSite
        ? "Salvar e publicar"
        : goesToCatalogue
          ? "Pôr no catálogo"
          : goesToSite
            ? "Salvar e pôr no site"
            : "Salvar";

  return (
    <FormProvider {...form}>
      <form
        ref={ref}
        noValidate
        className="space-y-6"
        onSubmit={(event) => {
          event.preventDefault();
          if (!isSubmitting) goOn();
        }}
      >
        {failure && (
          <SaveFailure
            error={failure}
            unconfirmed={maybeDone(failure, "o imóvel foi para o catálogo", "confira na lista antes de repetir")}
            onReload={onReload}
          />
        )}
        {chosen.length === 1 ? (
          <>
            {chosen[0].content}
            <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
              {saveLabel}
            </FormSheetFooter>
          </>
        ) : (
          <FormSteps
            control={steps}
            steps={hasReview ? [...chosen, review] : chosen}
            dirty={isDirty}
            pending={isSubmitting}
            saveLabel={saveLabel}
            onSave={() => void submit()}
          />
        )}
      </form>
    </FormProvider>
  );
}
