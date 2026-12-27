"use client";

import { ArrowDown, ArrowUp, CircleAlert, Lock, Pencil, Trash2 } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { dropDoubt, saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { useStages, type Stage } from "@/features/customers/shared/api/use-stages";
import { rowAfter, useLandingAfterRow, useRemovalLanding } from "@/components/shared/focus-next";
import { EditItemForm, NewItemForm } from "@/features/customers/shared/components/item-forms";
import { ItemAction, ItemOptions } from "@/features/customers/shared/components/item-options";
import { isRental } from "@/features/customers/shared/components/history-text";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { simpleStages, type SimpleStage } from "@/components/shared/simple-stage";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { useStageWrites } from "../api/use-stage-writes";
import { isFixed, maxStages, stageSchema } from "../schemas/stage";
import { ChangeCaptorStage } from "./captor-stage";
import { changedElsewhere } from "./changed-elsewhere";
import { usePermissions } from "./page-frame";

const removed = "Esta etapa já foi removida.";

// `key` is of one action on one stage, because another one that works answers nothing about it.
function reportFailure(error: unknown, key: string, what: string) {
  if (!(error instanceof Error)) return;
  if (saidDoubt(error, key, what, "confira a lista de etapas antes de repetir", { hasName: true })) return;
  const status = error instanceof ApiError ? error.status : undefined;
  if (status === 404) toast.error(removed);
  else if (status === 409) toast.error(changedElsewhere);
  else toast.error(failureText(error));
}

export function StagesSection({ funnel }: { funnel?: "rent" }) {
  const rentals = funnel === "rent";
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [message, setMessage] = useState("");
  const query = useStages();
  const { move, add, rename, setSimple, remove } = useStageWrites();
  const canManage = usePermissions().includes("workspace:write");
  // Only an agency has it, and it only matters with Imóveis. No captor follows a rental deal yet.
  const hasProperties = useCurrentUser().data?.properties_enabled;
  const captorStageOf = ({ simple_stage }: Stage) => (hasProperties && !rentals && simple_stage) || undefined;

  const addKey = rentals ? "add-rent-stage" : "add-stage";

  async function moveStage({ id, name }: Stage, by: 1 | -1) {
    const key = `move-${id}`;
    try {
      const place = await move(id, by);
      // One in the queue behind a failure is not sent, and answers nothing.
      if (!place) return;
      dropDoubt(key);
      setMessage(`${name}, posição ${place.position} de ${place.total}.`);
    } catch (error) {
      reportFailure(error, key, `a etapa “${name}” mudou de lugar`);
    }
  }

  const stages = query.data?.filter((stage) => isRental(stage) === rentals) ?? [];
  if (rentals && stages.length === 0) return null;
  return (
    <RecordSection
      id={rentals ? "etapas-de-locacao" : "etapas"}
      title={rentals ? "Etapas de locação" : "Etapas"}
      headingRef={headingRef}
    >
      {!canManage && (
        <p className="text-sm text-muted-foreground">Só o titular e os administradores mudam as etapas.</p>
      )}
      <RecordBlock query={query} headingRef={headingRef}>
        {() => (
          <>
            {stages.some(captorStageOf) && (
              <p className="text-sm">
                O captador de um imóvel vê só estas etapas, e não os nomes do seu quadro. Vê também a data, o primeiro
                nome do comprador e a inicial do sobrenome.
              </p>
            )}
            <ol className="divide-y">
              {stages.map((stage, index) => (
                <StageRow
                  key={stage.id}
                  stage={stage}
                  captorStage={captorStageOf(stage)}
                  canManage={canManage}
                  isFirst={index > 0 && isFixed(stages[index - 1])}
                  isLast={index < stages.length - 1 && isFixed(stages[index + 1])}
                  headingRef={headingRef}
                  onMove={(by) => void moveStage(stage, by)}
                  onRename={(name) => answered(`rename-${stage.id}`, rename({ id: stage.id, name }))}
                  onCaptorStage={(simple_stage) => setSimple({ id: stage.id, simple_stage })}
                  onRemove={() => answered(`remove-${stage.id}`, remove(stage.id))}
                />
              ))}
            </ol>
            <p role="status" className="sr-only">
              {message}
            </p>
            {canManage && stages.length < maxStages && (
              <NewItemForm
                label={rentals ? "Nova etapa de locação" : "Nova etapa"}
                noun="etapa"
                schema={stageSchema}
                onFailure={(error) => reportFailure(error, addKey, "a etapa foi adicionada")}
                onAdd={async (name) => {
                  const seen = captorStageOf(await answered(addKey, add({ name, funnel })));
                  setMessage(
                    `${name}, posição ${stages.length - 1} de ${stages.length + 1}.${seen ? ` Para o captador: ${simpleStages[seen].label}.` : ""}`,
                  );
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
  captorStage,
  canManage,
  isFirst,
  isLast,
  headingRef,
  onMove,
  onRename,
  onCaptorStage,
  onRemove,
}: {
  stage: Stage;
  captorStage: SimpleStage | undefined;
  canManage: boolean;
  isFirst: boolean;
  isLast: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
  onMove: (by: 1 | -1) => void;
  onRename: (name: string) => Promise<unknown>;
  onCaptorStage: (stage: SimpleStage) => Promise<unknown>;
  onRemove: () => Promise<unknown>;
}) {
  const { id, name, kind } = stage;
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRemovalLanding();
  useLandingAfterRow(rowRef, headingRef);
  const [showsOptions, setShowsOptions] = useState(false);
  const [editing, setEditing] = useState(false);
  const [refusal, setRefusal] = useState<string>();
  const rental = isRental(stage);
  // Two stages may have one name, each in its funnel.
  const item = rental ? `${name}, de locação` : name;
  const documentation = kind === "documentation" && !rental;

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
      } else reportFailure(error, `remove-${id}`, `a etapa “${name}” foi removida`);
    }
  }

  if (editing) {
    return (
      <li ref={rowRef} tabIndex={-1} className="py-3">
        <EditItemForm
          label="Nome da etapa"
          schema={stageSchema}
          text={name}
          removed={removed}
          changed={changedElsewhere}
          onSave={onRename}
          onFailure={(error) => reportFailure(error, `rename-${id}`, `a etapa “${name}” foi renomeada`)}
          onClose={() => setEditing(false)}
        />
      </li>
    );
  }
  return (
    <li ref={rowRef} tabIndex={-1} className="flex flex-wrap items-center gap-x-2 py-1 text-sm">
      <div className="flex min-h-11 min-w-0 flex-1 flex-col justify-center py-1">
        <p className="wrap-anywhere">{name}</p>
        {captorStage && <p className="text-muted-foreground">Para o captador: {simpleStages[captorStage].label}</p>}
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
        <ItemOptions item={item} open={showsOptions} onOpenChange={setShowsOptions}>
          <ItemAction icon={ArrowUp} label="Subir" item={item} disabled={isFirst} onClick={() => moveBy(-1)} />
          <ItemAction icon={ArrowDown} label="Descer" item={item} disabled={isLast} onClick={() => moveBy(1)} />
          <ItemAction data-edit icon={Pencil} label="Renomear" item={item} onClick={() => setEditing(true)} />
          <ConfirmDialog
            trigger={<ItemAction icon={Trash2} label="Remover" item={item} />}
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
          {captorStage && (
            <ChangeCaptorStage
              stageId={stage.id}
              name={name}
              current={captorStage}
              headingRef={headingRef}
              onSave={onCaptorStage}
              onGone={() => toast.error(removed)}
            />
          )}
        </ItemOptions>
      )}
      {refusal && (
        <p role="alert" className="flex w-full items-start gap-1.5 pb-2">
          <CircleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
          <span>
            {refusal}{" "}
            <Link href={`/negocios?ver=lista${rental ? "&funil=locacao" : ""}&etapa=${id}`} className="text-primary underline">
              Ver negócios <span className="sr-only">da etapa {name}</span>
            </Link>
          </span>
        </p>
      )}
    </li>
  );
}
