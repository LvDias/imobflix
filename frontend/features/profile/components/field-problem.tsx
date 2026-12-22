import { CircleAlert } from "lucide-react";
import { FieldError } from "@/components/ui/field";

export function FieldProblem({ id, children }: { id?: string; children: React.ReactNode }) {
  return (
    <FieldError id={id} className="flex items-start gap-1.5">
      <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
      <span>{children}</span>
    </FieldError>
  );
}
