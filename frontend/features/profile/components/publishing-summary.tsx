import { CircleCheck } from "lucide-react";
import { useState } from "react";
import { Fold } from "@/components/shared/fold";
import { Card } from "@/components/ui/card";
import type { Profile } from "../api/use-profile";
import { StepLink, type OpenStep } from "./step-link";
import { creci, publishingGaps } from "./steps";

export function PublishingSummary({ profile, onOpen }: { profile: Profile; onOpen: OpenStep }) {
  const [isOpen, setIsOpen] = useState(false);
  const gaps = publishingGaps(profile);
  if (gaps.length === 0) {
    return (
      <Card className="flex-row items-center gap-3 p-4">
        <CircleCheck className="size-5 shrink-0 text-success" aria-hidden />
        <div className="text-sm">
          <p className="text-base font-semibold">Seu perfil está completo.</p>
          {profile.creci_check && profile.creci_check.state !== "checked" && (
            <p>
              Falta a conferência do CRECI.{" "}
              <StepLink
                step={creci}
                onOpen={onOpen}
                className="inline-flex min-h-11 items-center rounded-md text-primary underline underline-offset-4 md:min-h-0"
              >
                Ver <span className="sr-only">a conferência do CRECI</span>
              </StepLink>
            </p>
          )}
        </div>
      </Card>
    );
  }
  return (
    <Card className="gap-2 px-4 py-1 [&>div]:border-t-0">
      <Fold
        title={`${gaps.length === 1 ? "Falta 1 item" : `Faltam ${gaps.length} itens`} no seu perfil`}
        summary={gaps.map(({ label }) => label).join(", ")}
        isOpen={isOpen}
        onToggle={() => setIsOpen(!isOpen)}
      >
        <ul className="flex flex-col md:flex-row md:flex-wrap md:gap-x-6">
          {gaps.map(({ item, label, step, field }) => (
            <li key={item}>
              <StepLink
                step={step}
                field={field}
                onOpen={onOpen}
                className="inline-flex min-h-11 items-center rounded-md text-sm text-primary underline underline-offset-4"
              >
                {label}
              </StepLink>
            </li>
          ))}
        </ul>
        <p className="text-sm text-muted-foreground">Você pode usar o sistema normalmente. Isso será pedido quando der para publicar imóveis.</p>
      </Fold>
      {/* Why what was filled does not count: in sight also with the list closed. */}
      {gaps.map(({ item, note }) => note && <p key={item} className="pb-3 text-sm">{note}</p>)}
    </Card>
  );
}
