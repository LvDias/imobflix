"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ExternalLink } from "lucide-react";
import { useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useForm } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { nothingYet } from "@/components/shared/record-rows";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { filePreview, useFiles, type CustomerFile } from "@/features/customers/shared/api/use-files";
import { AskErasureProvider } from "@/features/customers/shared/components/ask-erasure";
import { DocumentUpload, documentKindLabels } from "@/features/customers/shared/components/document-upload";
import { FileList } from "@/features/customers/shared/components/file-list";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useDealWrites, type Deal } from "../api/use-deal";
import { contractSchema } from "../schemas/deal";
import { DealForm, DealSheet, type DealFormProps } from "./deal-sheet";
import { EditButton } from "./edit-button";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { useLostDocuments, useTyped, type OnTyped } from "@/features/customers/shared/components/use-lost-documents";
import { useSheet, type SheetControl } from "@/features/customers/shared/components/use-sheet";

type Section = { id: string; title: string; deal: Deal };
type ContractProps = { headingRef: React.RefObject<HTMLHeadingElement | null>; edit: SheetControl; onTyped: OnTyped };

export function FilesSection(section: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const edit = useSheet(headingRef);
  const onTyped = useLostDocuments(edit.sheet);
  const canSeeDocuments = useCanSeeDocuments();
  return (
    <AskErasureProvider headingRef={headingRef}>
      {canSeeDocuments && <Files {...section} headingRef={headingRef} edit={edit} onTyped={onTyped} />}
    </AskErasureProvider>
  );
}

function Files({ deal, headingRef, edit, onTyped, ...section }: Section & ContractProps) {
  const [chosen, setChosen] = useState("");
  const { query, uploadTo, reload, remove } = useFiles({ deal_id: deal.id });
  const owner = deal.parties.find(({ contact_id }) => contact_id === chosen)?.contact_id;
  const nameOf = (file: CustomerFile) => deal.parties.find(({ contact_id }) => contact_id === file.contact_id)?.name;
  const count = query.data?.length;
  return (
    <RecordSection {...section} headingRef={headingRef} summary={count === 0 ? nothingYet : count?.toString()}>
      <Contract deal={deal} edit={edit} onTyped={onTyped} />
      <RecordBlock query={query} headingRef={headingRef}>
        {(files) => (
          <>
            <FileList
              files={files}
              previewOf={filePreview}
              headingRef={headingRef}
              onRemove={remove}
              onGone={reload}
              nameOf={nameOf}
              details={(file) => {
                const name = nameOf(file);
                return name && <p className="text-muted-foreground wrap-anywhere">De {name}</p>;
              }}
            />
            <UploadPlace startsOpen={files.length === 0}>
              <DocumentUpload kinds={documentKindLabels} savedCount={files.length} upload={uploadTo({ deal_id: deal.id, contact_id: owner })}>
                <FormField label="De quem é?">
                  {(control) => (
                    <NativeSelect {...control} value={owner ?? ""} onChange={(event) => setChosen(event.target.value)}>
                      <NativeSelectOption value="">Do negócio</NativeSelectOption>
                      {deal.parties.map(({ contact_id, name }) => (
                        <NativeSelectOption key={contact_id} value={contact_id}>
                          {name}
                        </NativeSelectOption>
                      ))}
                    </NativeSelect>
                  )}
                </FormField>
              </DocumentUpload>
            </UploadPlace>
          </>
        )}
      </RecordBlock>
    </RecordSection>
  );
}

// Once open it stays: what is on its way, and its refusal, never leave the sight.
function UploadPlace({ startsOpen, children }: { startsOpen: boolean; children: React.ReactNode }) {
  const [isOpen, setOpen] = useState(startsOpen);
  const placeRef = useRef<HTMLDivElement>(null);
  return (
    <div ref={placeRef} className="border-t pt-4">
      {isOpen ? (
        children
      ) : (
        <Button
          variant="outline"
          className="h-11 md:h-9"
          onClick={() => {
            flushSync(() => setOpen(true));
            placeRef.current?.querySelector("select")?.focus();
          }}
        >
          Enviar arquivo
        </Button>
      )}
    </div>
  );
}

function Contract({ deal, edit, onTyped }: { deal: Deal } & Omit<ContractProps, "headingRef">) {
  const { contract_url } = deal;
  return (
    <div className="space-y-2 border-b pb-4 text-sm">
      <h3 className="font-semibold">Link do contrato</h3>
      {contract_url?.startsWith("https://") ? (
        <a
          href={contract_url}
          target="_blank"
          rel="noopener noreferrer"
          className="flex min-h-11 w-fit items-center gap-1 text-primary underline md:min-h-6"
        >
          Abrir contrato <span className="sr-only">(nova aba)</span>
          <ExternalLink className="size-4 shrink-0" aria-hidden />
        </a>
      ) : (
        <p className="text-muted-foreground">Não informado</p>
      )}
      <EditButton of="link do contrato" onClick={(event) => edit.show(event.currentTarget)} />
      <DealSheet title="Editar link do contrato" deal={deal} control={edit}>
        {(props) => <ContractForm {...props} onTyped={onTyped} />}
      </DealSheet>
    </div>
  );
}

function ContractForm({ onTyped, ...props }: DealFormProps & { onTyped: OnTyped }) {
  const { deal } = props;
  const { update } = useDealWrites(deal.id);
  const form = useForm({
    resolver: zodResolver(contractSchema),
    defaultValues: { contract_url: deal.contract_url ?? "" },
  });
  useTyped(form.formState, onTyped);
  return (
    <DealForm
      {...props}
      form={form}
      recordId={deal.id}
      save={({ contract_url }) => update(deal.version, { contract_url: contract_url || null })}
    >
      <FormField
        label="Link do contrato (opcional)"
        help="Exemplo: https://exemplo.com/contrato"
        error={form.formState.errors.contract_url?.message}
      >
        {(control) => (
          <Input {...control} {...form.register("contract_url")} type="url" inputMode="url" autoComplete="off" />
        )}
      </FormField>
    </DealForm>
  );
}
