import type { HeadingRef } from "../../shared/components/record-sheet";

const names = ["Arquivo", "Colunas", "Conferência", "Resultado"] as const;

export function StepHeading({
  name,
  steps,
  headingRef,
  children,
}: {
  name: (typeof names)[number];
  steps: number;
  headingRef: HeadingRef;
  children: React.ReactNode;
}) {
  const position = names.indexOf(name);
  const number = steps === 3 && position > 1 ? position : position + 1;
  return (
    <div className="space-y-1">
      <p className="text-sm text-muted-foreground tabular-nums">
        Passo {number} de {steps}: {name}
      </p>
      <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        {children}
      </h2>
    </div>
  );
}
