"use client";

import { useRef } from "react";
import { nothingYet } from "@/components/shared/record-rows";
import { useCanChangeProperty } from "@/features/customers/shared/api/use-property-access";
import { DocumentUpload } from "@/features/customers/shared/components/document-upload";
import { FileList } from "@/features/customers/shared/components/file-list";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { propertyFileKinds } from "@/features/customers/shared/components/property-file-kinds";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import type { Property } from "../api/use-property";
import { usePropertyFiles } from "../api/use-property-files";

type Section = { id: string; title: string; property: Property };

export function FilesSection(section: Section) {
  return useCanSeeDocuments() ? <Files {...section} /> : null;
}

function Files({ property, ...section }: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { query, reload, upload, remove, addressOf, previewOf } = usePropertyFiles(property.id);
  const canWrite = useCanChangeProperty(property);
  const count = query.data?.length;
  return (
    <RecordSection {...section} headingRef={headingRef} summary={count === undefined ? undefined : count === 0 ? nothingYet : count === 1 ? "1 arquivo" : `${count} arquivos`}>
      <RecordBlock query={query} headingRef={headingRef} what="os arquivos">
        {(files) => (
          <>
            <FileList
              files={files}
              kinds={propertyFileKinds}
              addressOf={addressOf}
              previewOf={previewOf}
              headingRef={headingRef}
              onRemove={canWrite ? remove : undefined}
              onGone={reload}
            />
            {canWrite && (
              <div className="border-t pt-4">
                <DocumentUpload kinds={propertyFileKinds} savedCount={files.length} upload={upload}>
                  <p className="text-sm text-muted-foreground">
                    A planta que você quer mostrar com as fotos vai em Fotos, como imagem.
                  </p>
                </DocumentUpload>
              </div>
            )}
          </>
        )}
      </RecordBlock>
    </RecordSection>
  );
}
