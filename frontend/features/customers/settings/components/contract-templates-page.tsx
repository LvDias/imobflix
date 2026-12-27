"use client";

import { Copy, FileText, Pencil, Plus, Trash2 } from "lucide-react";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { failureText } from "@/components/shared/failure-text";
import { rowAfter, useRemovalLanding } from "@/components/shared/focus-next";
import { FormSheet } from "@/components/shared/form-sheet";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { PageHeader } from "@/components/shared/page-header";
import { SettingsBackLink } from "@/components/shared/settings-back-link";
import { Button } from "@/components/ui/button";
import {
  templateKindLabels,
  useContractTemplate,
  useContractTemplates,
  type ContractTemplate,
  type ListedTemplate,
} from "@/features/customers/shared/api/use-contract-templates";
import { ItemAction, ItemOptions } from "@/features/customers/shared/components/item-options";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { useTemplateWrites } from "../api/use-template-writes";
import { maxTemplates } from "../schemas/contract-template";
import { TemplateForm } from "./template-form";

type View = { kind: "new" } | { kind: "edit" | "copy"; id: string };

const titles = { new: "Novo modelo", edit: "Editar modelo", copy: "Duplicar modelo" };
const alreadyRemoved = "Este modelo já foi removido.";

export function ContractTemplatesPage() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useContractTemplates();
  const { sheet, show } = useSheet(headingRef);
  const [view, setView] = useState<View>({ kind: "new" });
  const isFull = (query.data?.length ?? 0) >= maxTemplates;

  function open(button: HTMLElement, next: View) {
    setView(next);
    show(button);
  }

  const newTemplate = (
    <Button className="h-11 md:h-9" onClick={(event) => open(event.currentTarget, { kind: "new" })}>
      <Plus aria-hidden />
      Novo modelo
    </Button>
  );

  return (
    <div className="max-w-2xl space-y-6">
      <PageHeader
        title="Modelos de contrato"
        description="Guarde os textos que você já usa e preencha com os dados do negócio."
        before={<SettingsBackLink />}
      />
      <p role="note" className="rounded-md border p-4 text-sm">
        O texto é seu. O Imobflix não oferece modelo pronto nem confere se o seu serve para o caso. Peça a revisão de quem cuida da
        parte jurídica.
      </p>
      <section aria-labelledby="modelos" className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 id="modelos" ref={headingRef} tabIndex={-1} className="text-base font-semibold">
            Seus modelos
          </h2>
          {query.data && query.data.length > 0 && !isFull && newTemplate}
        </div>
        <RecordBlock query={query} headingRef={headingRef} what="seus modelos">
          {(templates) =>
            templates.length === 0 ? (
              <EmptyState
                icon={FileText}
                title="Nenhum modelo ainda"
                description="Cole um texto seu e troque os dados pelos campos."
                action={newTemplate}
              />
            ) : (
              <ul className="divide-y rounded-md border px-4">
                {templates.map((template) => (
                  <TemplateRow
                    key={template.id}
                    template={template}
                    canCopy={!isFull}
                    headingRef={headingRef}
                    onOpen={(button, kind) => open(button, { kind, id: template.id })}
                  />
                ))}
              </ul>
            )
          }
        </RecordBlock>
        {isFull && <p className="text-sm text-muted-foreground">Você chegou a {maxTemplates} modelos.</p>}
      </section>
      <FormSheet title={titles[view.kind]} roomy {...sheet}>
        {view.kind === "new" ? (
          <TemplateForm onClose={() => sheet.onOpenChange(false)} />
        ) : (
          <SavedTemplate id={view.id} isCopy={view.kind === "copy"} onClose={() => sheet.onOpenChange(false)} />
        )}
      </FormSheet>
    </div>
  );
}

// The list comes without the texts. The form only opens over what was read now: an older version would be refused on saving.
function SavedTemplate({ id, isCopy, onClose }: { id: string; isCopy: boolean; onClose: () => void }) {
  const query = useContractTemplate(id);
  const { reload } = useTemplateWrites();
  const [read, setRead] = useState<{ template?: ContractTemplate; times: number }>({ times: 0 });
  if (!read.template && query.data && !query.isFetching) setRead({ ...read, template: query.data });

  async function onReload() {
    await reload(id);
    setRead(({ times }) => ({ template: undefined, times: times + 1 }));
  }

  if (read.template) {
    return <TemplateForm key={read.times} template={read.template} isCopy={isCopy} onReload={onReload} onClose={onClose} />;
  }
  if (!query.isError) return <LoadingRows rows={4} />;
  if (query.error instanceof ApiError && query.error.status === 404) return <p role="alert">{alreadyRemoved}</p>;
  return (
    <ErrorState
      description="Não foi possível carregar este modelo."
      retrying={query.isFetching}
      onRetry={() => void query.refetch()}
    />
  );
}

function TemplateRow({
  template: { id, name, kind },
  canCopy,
  headingRef,
  onOpen,
}: {
  template: ListedTemplate;
  canCopy: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
  onOpen: (button: HTMLElement, kind: "edit" | "copy") => void;
}) {
  const [showsOptions, setShowsOptions] = useState(false);
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRemovalLanding();
  const { remove } = useTemplateWrites();

  async function confirmRemoval() {
    landingRef.current = (rowRef.current && rowAfter(rowRef.current)) ?? headingRef.current;
    const key = `remove-${id}`;
    try {
      await answered(key, remove(id));
      toast.success("Modelo removido.");
    } catch (error) {
      if (saidDoubt(error, key, "o modelo foi removido", "confira a lista de modelos antes de repetir")) return;
      if (error instanceof ApiError && error.status === 404) toast.error(alreadyRemoved);
      else if (error instanceof Error) toast.error(failureText(error));
    }
  }

  return (
    <li ref={rowRef} tabIndex={-1} className="flex flex-wrap items-center gap-2 py-3">
      <div className="min-w-0 flex-1 basis-40">
        <p className="font-medium wrap-anywhere">{name}</p>
        <p className="text-sm text-muted-foreground">{templateKindLabels[kind]}</p>
      </div>
      <ItemOptions item={name} open={showsOptions} onOpenChange={setShowsOptions}>
        <ItemAction icon={Pencil} label="Editar" item={name} onClick={(event) => onOpen(event.currentTarget, "edit")} />
        {canCopy && (
          <ItemAction icon={Copy} label="Duplicar" item={name} onClick={(event) => onOpen(event.currentTarget, "copy")} />
        )}
        <ConfirmDialog
          trigger={<ItemAction icon={Trash2} label="Remover" item={name} />}
          title={`Remover o modelo ${name}?`}
          description="O texto é apagado e não dá para desfazer. Os negócios não mudam."
          confirmLabel="Remover modelo"
          onConfirm={() => void confirmRemoval()}
          headingRef={landingRef}
        />
      </ItemOptions>
    </li>
  );
}
