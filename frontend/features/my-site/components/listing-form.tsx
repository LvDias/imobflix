"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
import { FormProvider, useForm } from "react-hook-form";
import { toast } from "sonner";
import { maybeDone } from "@/components/shared/failure-text";
import { FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { CopyFields } from "@/components/shared/listing-copy/copy-fields";
import {
  copySchema,
  copyToSave,
  copyValues,
  textsOf,
  type CheckedCopy,
  type CopyValues,
  type Finding,
} from "@/components/shared/listing-copy/copy-schema";
import { OfferForm } from "@/components/shared/listing-copy/offer-form";
import type { Preview } from "@/components/shared/listing-copy/offer-review";
import { useDeskDraft, useMayOffer } from "@/components/shared/listing-copy/use-desk";
import { useOwnProperty } from "@/components/shared/listing-copy/use-own-property";
import { photosLast, useSeenPhotos } from "@/components/shared/listing-copy/use-seen-photos";
import { RecordBlock } from "@/components/shared/record-block";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { ApiError } from "@/lib/api/client";
import { useListingDraft, useSiteWrites, type ListingDraft } from "../api/use-my-site";

const unconfirmed = "Não deu para confirmar se o imóvel foi para o site. Confira na lista antes de repetir.";

type Props = {
  id: string;
  titleRef: React.RefObject<HTMLElement | null>;
  onSaved: () => void;
};

export function ListingForm({ Preview, ...props }: Props & { Preview?: Preview }) {
  // As it was when it opened: the other form would start without what was typed.
  const [mayOffer] = useState(useMayOffer());
  return mayOffer && Preview ? <FormOfBoth {...props} Preview={Preview} /> : <SiteForm {...props} />;
}

// A property only for rent never goes to the catalogue, whose reading is written in the audit: the purpose comes first.
function FormOfBoth(props: Props & { Preview: Preview }) {
  const property = useOwnProperty(props.id);
  return (
    <RecordBlock query={property} headingRef={props.titleRef} what="este imóvel">
      {({ purpose }) => (purpose === "rent" ? <SiteForm {...props} /> : <SaleForm {...props} />)}
    </RecordBlock>
  );
}

// The catalogue answers 404 to who does not take part.
function SaleForm(props: Props & { Preview: Preview }) {
  const { data, error } = useDeskDraft(props.id);
  // Read again under a form that is open, it does not take away what was typed.
  const [isOnlyOfSite, setOnlyOfSite] = useState(false);
  if (!isOnlyOfSite && !data && error instanceof ApiError && error.status === 404) setOnlyOfSite(true);
  return isOnlyOfSite ? <SiteForm {...props} /> : <OfferForm {...props} />;
}

function SiteForm({ id, onSaved, titleRef }: Props) {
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
  const seen = useSeenPhotos(draft.photos, current.photos, onPhotoError);
  const { is_chosen: isOnSite, property_id: id, site_description, site_title, source_hash, version } = draft;
  const isCopiedRead = useOwnProperty(id).data !== undefined;
  const [isEarly, setEarly] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const [found, setFound] = useState<Finding>();
  const ref = useRef<HTMLFormElement>(null);
  const saidLate = useLateFailure(unconfirmed, { recordId: id });
  const form = useForm<CopyValues, unknown, CheckedCopy>({
    resolver: zodResolver(copySchema),
    defaultValues: copyValues({ ...draft, title: site_title, description: site_description }),
  });
  const { isDirty, isSubmitting } = form.formState;

  async function save(values: CheckedCopy) {
    setFailure(undefined);
    // Who saves says that everything the public will see was read.
    setEarly(!isCopiedRead);
    if (!isCopiedRead) return;
    const texts = textsOf(values);
    try {
      await saveListing(id, version, { source_hash, ...copyToSave(values, seen.seenIds), accepts_findings: found?.texts === texts });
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
    <FormProvider {...form}>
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
        <CopyFields property={draft} seen={seen} serves="site" isOnSite isEarly={isEarly && !isCopiedRead} found={found} />
        <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
          {isOnSite ? "Salvar" : "Salvar e pôr no site"}
        </FormSheetFooter>
      </form>
    </FormProvider>
  );
}
