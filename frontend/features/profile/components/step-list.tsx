import { Circle, CircleCheck, CircleDashed } from "lucide-react";
import { cn } from "cn";
import type { Profile } from "../api/use-profile";
import { StepLink, type OpenStep } from "./step-link";
import { savedStep, steps, type Step } from "./steps";

const statuses = {
  complete: { label: "Completa", icon: CircleCheck, className: "text-success" },
  incomplete: { label: "Incompleta", icon: CircleDashed, className: "text-warning" },
  not_started: { label: "Não iniciada", icon: Circle, className: "text-muted-foreground" },
};

function statusOf(profile: Profile, step: Step) {
  const status = savedStep(profile, step.key)?.status;
  return status === "complete" || status === "incomplete" ? statuses[status] : statuses.not_started;
}

export function StepList({
  id,
  profile,
  current,
  onOpen,
  className,
}: {
  id: string;
  profile: Profile;
  current: Step;
  onOpen: OpenStep;
  className?: string;
}) {
  return (
    <nav id={id} aria-label="Etapas do perfil" className={className}>
      <ol className="space-y-1">
        {steps.map((step) => {
          const { label, icon: Icon, className: tone } = statusOf(profile, step);
          return (
            <li key={step.key}>
              <StepLink
                step={step}
                onOpen={onOpen}
                aria-current={step === current ? "step" : undefined}
                className={cn(
                  "flex min-h-11 items-center gap-3 rounded-md px-3 py-1 text-sm hover:bg-accent",
                  step === current && "bg-accent font-semibold text-accent-foreground",
                )}
              >
                <Icon className={cn("size-4 shrink-0", tone)} aria-hidden />
                <span>
                  <span className="block">{step.title}</span>{" "}
                  <span className="block text-xs font-normal">{label}</span>
                </span>
              </StepLink>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}
