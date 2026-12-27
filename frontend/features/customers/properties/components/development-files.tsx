"use client";

import { useRef } from "react";
import { nothingYet } from "@/components/shared/record-rows";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { DocumentUpload } from "@/features/customers/shared/components/document-upload";
import { FileList } from "@/features/customers/shared/components/file-list";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useDevelopmentFiles, type DevelopmentFileKind } from "../api/use-development-files";

const kinds: Record<DevelopmentFileKind, string> = {
  book: "Book",
  price_list: "Tabela de preços",
  specifications: "Memorial descritivo",
  other: "Outro",
};

// Without `customer:document`: what the developer sent has nobody's data.
export function DevelopmentFiles({ development, ...section }: { id: string; title: string; development: { id: string } }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { query, reload, upload, remove, addressOf, previewOf } = useDevelopmentFiles(development.id);
  const { canWrite } = usePropertyAccess();
  const count = query.data?.length;
  return (
    <RecordSection {...section} headingRef={headingRef} summary={count === undefined ? undefined : count === 0 ? nothingYet : count === 1 ? "1 arquivo" : `${count} arquivos`}>
      <RecordBlock query={query} headingRef={headingRef} what="os arquivos">
        {(files) => (
          <>
            <FileList
              files={files}
              kinds={kinds}
              addressOf={addressOf}
              previewOf={previewOf}
              headingRef={headingRef}
              onRemove={canWrite ? remove : undefined}
              onGone={reload}
            />
            {canWrite && (
              <div className="border-t pt-4">
                <DocumentUpload kinds={kinds} savedCount={files.length} place="neste empreendimento" upload={upload}>
                  <div className="space-y-1 text-sm text-muted-foreground">
                    <p>Só material da construtora. Proposta, contrato e documento de cliente ficam no cadastro dele ou no negócio.</p>
                    <p>Se enviou um por engano, remova aqui: apagar o cliente não apaga este arquivo.</p>
                    <p>A tabela em PDF não muda os preços daqui: eles ficam em Plantas e preços.</p>
                  </div>
                </DocumentUpload>
              </div>
            )}
          </>
        )}
      </RecordBlock>
    </RecordSection>
  );
}
