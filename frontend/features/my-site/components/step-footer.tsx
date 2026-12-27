import { SubmitButton } from "@/components/shared/submit-button";
import { TermsChanged } from "@/components/shared/terms-watch";
import { Button } from "@/components/ui/button";
import { useEarlyStep } from "@/lib/use-early-step";

export function StepFooter({ pending, dirty, onBack }: { pending: boolean; dirty: boolean; onBack?: () => void }) {
  const isEarly = useEarlyStep("shown", "");
  return (
    <>
      <TermsChanged dirty={dirty} />
      <div className="flex flex-col gap-3 md:flex-row-reverse md:justify-end">
        <div className="md:w-52">
          <SubmitButton pending={pending} pendingLabel="Salvando…" disabled={isEarly}>
            Continuar
          </SubmitButton>
        </div>
        {onBack && (
          <Button type="button" variant="outline" className="h-11" aria-disabled={pending} onClick={pending ? undefined : onBack}>
            Voltar
          </Button>
        )}
      </div>
    </>
  );
}
