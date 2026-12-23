"use client";

import { ArrowDown, ArrowUp, CircleAlert, Lock, Pencil, Trash2 } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { useStages, type Stage } from "@/features/customers/shared/api/use-stages";
import { rowAfter, useRemovalLanding } from "@/features/customers/shared/components/focus-next";
import { EditItemForm, NewItemForm } from "@/features/customers/shared/components/item-forms";
import { ItemAction, ItemOptions } from "@/features/customers/shared/components/item-options";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { ApiError } from "@/lib/api/client";
import { useStageWrites } from "../api/use-stage-writes";
import { isFixed, maxStages, stageSchema } from "../schemas/stage";
import { changedElsewhere } from "./changed-elsewhere";
import { usePermissions } from "./page-frame";

function reportFailure(error: unknown) {
  if (!(error instanceof Error)) return;
  const status = error instanceof ApiError ? error.status : undefined;
  if (status === 404) toast.error("Esta etapa já foi removida.");
  else if (status === 409) toast.error(changedElsewhere);
  else toast.error(failureText(error));
}

export function StagesSection() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [message, setMessage] = useState("");
  const query = useStages();
  const { move, add, rename, remove } = useStageWrites();
  const canManage = usePermissions().includes("workspace:write");

  async function moveStage({ id, name }: Stage, by: 1 | -1) {
    try {
      const place = await move(id, by);
      if (place) setMessage(`${name}, posição ${place.position} de ${place.total}.`);
    } catch (error) {
      reportFailure(error);
    }
  }

  return (
    <RecordSection id="etapas" title="Etapas" headingRef={headingRef}>
      {!canManage && (
        <p className="text-sm text-muted-foreground">Só o titular e os administradores mudam as etapas.</p>
      )}
      <RecordBlock query={query} headingRef={headingRef}>
        {(stages) => (
          <>
            <ol className="divide-y">
              {stages.map((stage, index) => (
                <StageRow
                  key={stage.id}
                  stage={stage}
                  canManage={canManage}
                  isFirst={index > 0 && isFixed(stages[index - 1])}
                  isLast={index < stages.length - 1 && isFixed(stages[index + 1])}
                  headingRef={headingRef}
                  onMove={(by) => void moveStage(stage, by)}
                  onRename={(name) => rename({ id: stage.id, name })}
                  onRemove={() => remove(stage.id)}
                />
              ))}
            </ol>
            <p role="status" className="sr-only">
              {message}
            </p>
            {canManage && stages.length < maxStages && (
              <NewItemForm
                label="Nova etapa"
                noun="etapa"
                schema={stageSchema}
                onFailure={reportFailure}
                onAdd={async (name) => {
                  await add(name);
                  setMessage(`${name}, posição ${stages.length - 1} de ${stages.length + 1}.`);
                }}
                onAdded={() => {
                  if (stages.length + 1 >= maxStages) headingRef.current?.focus();
                }}
              />
            )}
            {canManage && stages.length >= maxStages && (
              <p className="text-sm text-muted-foreground">O funil chegou a {maxStages} etapas.</p>
            )}
          </>
        )}
      </RecordBlock>
    </RecordSection>
  );
}

function StageRow({
  stage,
  canManage,
  isFirst,
  isLast,
  headingRef,
  onMove,
  onRename,
  onRemove,
}: {
  stage: Stage;
  canManage: boolean;
  isFirst: boolean;
  isLast: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
  onMove: (by: 1 | -1) => void;
  onRename: (name: string) => Promise<unknown>;
  onRemove: () => Promise<unknown>;
}) {
  const { id, name, kind } = stage;
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRemovalLanding();
  const [showsOptions, setShowsOptions] = useState(false);
  const [editing, setEditing] = useState(false);
  const [refusal, setRefusal] = useState<string>();
  const documentation = kind === "documentation";

  function closeEditing() {
    setEditing(false);
    requestAnimationFrame(() => rowRef.current?.querySelector<HTMLElement>("[data-edit]")?.focus());
  }

  function moveBy(by: 1 | -1) {
    setRefusal(undefined);
    onMove(by);
  }

  async function confirmRemoval() {
    setRefusal(undefined);
    landingRef.current = (rowRef.current && rowAfter(rowRef.current)) ?? headingRef.current;
    try {
      await onRemove();
      toast.success("Etapa removida.");
    } catch (error) {
      if (error instanceof ApiError && error.status === 409 && error.detail?.code === "refused") {
        setRefusal(error.detail.message);
      } else reportFailure(error);
    }
  }

  if (editing) {
    return (
      <li ref={rowRef} tabIndex={-1} className="py-3">
        <EditItemForm
          label="Nome da etapa"
          schema={stageSchema}
          text={name}
          onSave={onRename}
          onFailure={reportFailure}
          onClose={closeEditing}
        />
      </li>
    );
  }
  return (
    <li ref={rowRef} tabIndex={-1} className="flex flex-wrap items-center gap-x-2 py-1 text-sm">
      <div className="flex min-h-11 min-w-0 flex-1 flex-col justify-center py-1">
        <p className="wrap-anywhere">{name}</p>
        {documentation && (
          <p className="text-muted-foreground">
            A partir daqui, o cartão destaca o que falta para fechar.
          </p>
        )}
      </div>
      {isFixed(stage) && (
        <p className="flex items-center gap-1 text-muted-foreground">
          <Lock className="size-4" aria-hidden />
          Etapa fixa
        </p>
      )}
      {!isFixed(stage) && canManage && (
        <ItemOptions item={name} open={showsOptions} onOpenChange={setShowsOptions}>
          <ItemAction icon={ArrowUp} label="Subir" item={name} disabled={isFirst} onClick={() => moveBy(-1)} />
          <ItemAction icon={ArrowDown} label="Descer" item={name} disabled={isLast} onClick={() => moveBy(1)} />
          <ItemAction data-edit icon={Pencil} label="Renomear" item={name} onClick={() => setEditing(true)} />
          <ConfirmDialog
            trigger={<ItemAction icon={Trash2} label="Remover" item={name} />}
            title={`Remover a etapa ${name}?`}
            description={
              documentation
                ? "Ela sai do quadro. O destaque do que falta para fechar passará a aparecer em todas as etapas."
                : "Ela sai do quadro."
            }
            confirmLabel="Remover etapa"
            onConfirm={() => void confirmRemoval()}
            headingRef={landingRef}
          />
        </ItemOptions>
      )}
      {refusal && (
        <p role="alert" className="flex w-full items-start gap-1.5 pb-2">
          <CircleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
          <span>
            {refusal}{" "}
            <Link href={`/negocios?ver=lista&etapa=${id}`} className="text-primary underline">
              Ver negócios <span className="sr-only">da etapa {name}</span>
            </Link>
          </span>
        </p>
      )}
    </li>
  );
}
