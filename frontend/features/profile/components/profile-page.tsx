"use client";

import { useRouter } from "next/navigation";
import { useQueryState } from "nuqs";
import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { cn } from "cn";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { useAfterSuccess } from "@/components/shared/form-sheet";
import { focusField } from "@/components/shared/focus-field";
import { LeaveDialog, useLeaveGuard } from "@/components/shared/leave-dialog";
import { pageForbidden, tooManyAttempts } from "@/components/shared/messages";
import { PageHeader } from "@/components/shared/page-header";
import { SettingsBackLink } from "@/components/shared/settings-back-link";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { useProfile, type Profile } from "../api/use-profile";
import { BankDetailsStep } from "./bank-details-step";
import { ContactStep } from "./contact-step";
import { CreciStep } from "./creci-step";
import { IdentificationStep } from "./identification-step";
import { PresentationStep } from "./presentation-step";
import { PublishingSummary } from "./publishing-summary";
import { ServiceAreaStep } from "./service-area-step";
import type { ImproveText, StepProps } from "./step-form";
import { StepList } from "./step-list";
import { firstIncomplete, steps, type Step, type StepKey } from "./steps";

const forms: Record<StepKey, React.ComponentType<StepProps>> = {
  identification: IdentificationStep,
  creci: CreciStep,
  contact: ContactStep,
  service_area: ServiceAreaStep,
  presentation: PresentationStep,
  bank_details: BankDetailsStep,
};

export function ProfilePage({ improveText }: { improveText?: ImproveText }) {
  return (
    <div className="space-y-6">
      <PageHeader
        title="Perfil"
        description="Preencha aos poucos. Cada etapa fica salva."
        before={<SettingsBackLink />}
      />
      <ProfileContent improveText={improveText} />
    </div>
  );
}

function ProfileContent({ improveText }: { improveText?: ImproveText }) {
  const { data: profile, error, isFetching, refetch } = useProfile();
  const [visit, setVisit] = useState(0);
  const draftRef = useRef(false);
  const focusTargetRef = useRef<string | null>(null);

  useLayoutEffect(
    () => () => {
      if (!draftRef.current) setVisit((current) => current + 1);
    },
    [],
  );

  const status = error instanceof ApiError ? error.status : undefined;
  if (status === 401 || status === 403) return <ErrorState {...pageForbidden} />;
  if (error && !profile) {
    return (
      <ErrorState
        description={
          error instanceof ApiError && status === 429
            ? tooManyAttempts(error.retryAfter)
            : "Não foi possível carregar seu perfil."
        }
        onRetry={() => void refetch()}
        retrying={isFetching}
      />
    );
  }
  if (!profile) return <ProfileSkeleton />;
  return (
    <ProfileSteps
      key={visit}
      profile={profile}
      improveText={improveText}
      draftRef={draftRef}
      focusTargetRef={focusTargetRef}
      onSavedAway={() => setVisit((current) => current + 1)}
      onReload={async () => {
        const { isError } = await refetch();
        if (isError) return;
        draftRef.current = false;
        focusTargetRef.current = "heading";
        setVisit((current) => current + 1);
      }}
    />
  );
}

function ProfileSteps({
  profile,
  improveText,
  draftRef,
  focusTargetRef,
  onSavedAway,
  onReload,
}: {
  profile: Profile;
  improveText?: ImproveText;
  draftRef: React.RefObject<boolean>;
  focusTargetRef: React.RefObject<string | null>;
  // Saved with this page left behind: the way back starts over, on the same step.
  onSavedAway: () => void;
  onReload: () => Promise<void>;
}) {
  const router = useRouter();
  const listId = useId();
  const [slug, setSlug] = useQueryState("etapa", { history: "push" });
  const requested = steps.find((step) => step.slug === slug);
  const [shown, setShown] = useState(() => requested ?? firstIncomplete(profile));
  const [dirty, setDirty] = useState(false);
  const [exit, setExit] = useState<string>();
  const [listOpen, setListOpen] = useState(false);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const lastShown = useRef(shown);

  const switching = requested !== undefined && requested !== shown;
  if (switching && !dirty) setShown(requested);

  useEffect(() => {
    if (!requested) void setSlug(shown.slug, { history: "replace" });
  }, [requested, shown, setSlug]);

  useEffect(() => {
    const target = focusTargetRef.current ?? (lastShown.current !== shown ? "heading" : null);
    lastShown.current = shown;
    focusTargetRef.current = null;
    if (target && !focusField(panelRef.current?.querySelector("form"), target)) headingRef.current?.focus();
  }, [shown, focusTargetRef]);

  useLeaveGuard(dirty, setExit);

  function changeDirty(next: boolean) {
    draftRef.current = next;
    setDirty(next);
  }

  function open(step: Step, field?: string) {
    setListOpen(false);
    if (step !== shown) {
      focusTargetRef.current = field ?? null;
      void setSlug(step.slug);
    } else if (!field || !focusField(panelRef.current?.querySelector("form"), field)) headingRef.current?.focus();
  }

  function stay() {
    setExit(undefined);
    focusTargetRef.current = null;
    if (switching) void setSlug(shown.slug, { history: "replace" });
  }

  function leave() {
    changeDirty(false);
    if (exit) router.push(exit);
    setExit(undefined);
  }

  const afterSuccess = useAfterSuccess();
  function saved() {
    changeDirty(false);
    const next = steps[steps.indexOf(shown) + 1];
    toast.success(next ? "Etapa salva." : "Perfil salvo.");
    afterSuccess(() => {
      if (next) void setSlug(next.slug);
      else router.push("/configuracoes");
    }, onSavedAway);
  }

  const StepFields = forms[shown.key];
  return (
    <>
      <PublishingSummary profile={profile} onOpen={open} />
      <div className="grid gap-6 lg:grid-cols-[15rem_minmax(0,42rem)] lg:gap-8">
        <div className="flex items-center justify-between gap-3 large-text:flex-wrap lg:col-start-2">
          <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
            Etapa {steps.indexOf(shown) + 1} de {steps.length}: {shown.title}
          </h2>
          <Button
            variant="outline"
            className="h-11 lg:hidden"
            aria-expanded={listOpen}
            aria-controls={listId}
            onClick={() => setListOpen(!listOpen)}
          >
            {listOpen ? "Ocultar etapas" : "Ver etapas"}
          </Button>
        </div>
        <StepList
          id={listId}
          profile={profile}
          current={shown}
          onOpen={open}
          className={cn("lg:col-start-1 lg:row-span-2 lg:row-start-1 lg:block", !listOpen && "hidden")}
        />
        <div ref={panelRef} className="lg:col-start-2">
          <StepFields
            key={shown.key}
            profile={profile}
            improveText={improveText}
            onDirtyChange={changeDirty}
            onSaved={saved}
            onReload={onReload}
            onOpen={open}
          />
        </div>
      </div>
      <LeaveDialog
        open={exit !== undefined || (switching && dirty)}
        onStay={stay}
        onLeave={leave}
        fallbackFocus={headingRef}
        title="Sair sem salvar?"
        description="As alterações desta etapa serão perdidas."
        leaveLabel="Sair sem salvar"
      />
    </>
  );
}

function ProfileSkeleton() {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-6">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-16 w-full" />
        <div className="grid gap-6 lg:grid-cols-[15rem_minmax(0,42rem)] lg:gap-8">
          <Skeleton className="h-11 w-full lg:h-72" />
          <div className="space-y-6">
            {[0, 1, 2, 3].map((field) => (
              <Skeleton key={field} className="h-16 w-full" />
            ))}
          </div>
        </div>
      </div>
    </Delayed>
  );
}
