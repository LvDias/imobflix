"use client";

import { useRef } from "react";
import { nothingYet } from "@/components/shared/record-rows";
import { filePreview, useFiles } from "@/features/customers/shared/api/use-files";
import { DealLink } from "@/features/customers/shared/components/deal-link";
import { DocumentUpload, documentKindLabels } from "@/features/customers/shared/components/document-upload";
import { FileList } from "@/features/customers/shared/components/file-list";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useContactDeals } from "../api/use-record";

export function FilesBlock({
  contactId,
  name,
  ...section
}: {
  id: string;
  title: string;
  contactId: string;
  name: string;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { query, uploadTo, reload, remove } = useFiles({ contact_id: contactId });
  const { data: deals } = useContactDeals(contactId);
  const count = query.data?.length;
  return (
    <RecordSection {...section} headingRef={headingRef} summary={count === 0 ? nothingYet : count?.toString()}>
      <RecordBlock query={query} headingRef={headingRef}>
        {(files) => (
          <>
            <FileList
              files={files}
              previewOf={filePreview}
              headingRef={headingRef}
              onRemove={remove}
              onGone={reload}
              nameOf={(file) => (file.contact_id === contactId ? name : undefined)}
              details={({ deal_id }) =>
                deal_id && (
                  <p>
                    <DealLink
                      deal={{
                        id: deal_id,
                        property_title: deals?.rows.find(({ id }) => id === deal_id)?.property_title,
                      }}
                    />
                  </p>
                )
              }
            />
            <div className="border-t pt-4">
              <DocumentUpload kinds={documentKindLabels} savedCount={files.length} upload={uploadTo({ contact_id: contactId })} />
            </div>
          </>
        )}
      </RecordBlock>
    </RecordSection>
  );
}
