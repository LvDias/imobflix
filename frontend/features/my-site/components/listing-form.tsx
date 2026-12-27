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
  const mayOffer = useMayOffer();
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
  const { error } = useDeskDraft(props.id);
  return error instanceof ApiError && error.status === 404 ? <SiteForm {...props} /> : <OfferForm {...props} />;
}

function SiteForm({ id, onSaved, titleRef }: Props) {
  const { reloadDraft } = useSiteWrites();
  const query = useListingDraft(id);
  const [turn, setTurn] = useState(0);
  return (
    <RecordBlock query={query} headingRef={titleRef} what="este imóvel">
      {(draft) => (
        <DraftForm
          key={turn}
          draft={draft}
          onSaved={onSaved}
          onReload={async () => {
            await reloadDraft(id);
            setTurn((last) => last + 1);
          }}
        />
      )}
    </RecordBlock>
  );
}

function DraftForm({ draft, onSaved, onReload }: { draft: ListingDraft; onSaved: () => void; onReload: () => Promise<unknown> }) {
  const { saveListing } = useSiteWrites();
  const { is_chosen: isOnSite, property_id: id, site_description, site_title, version } = draft;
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
    const texts = textsOf(values);
    try {
      await saveListing(id, version, { ...copyToSave(values), accepts_findings: found?.texts === texts });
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
        <CopyFields property={draft} serves="site" isOnSite found={found} />
        <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
          {isOnSite ? "Salvar" : "Salvar e pôr no site"}
        </FormSheetFooter>
      </form>
    </FormProvider>
  );
}
