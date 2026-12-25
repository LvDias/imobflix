import { useController, type Control, type FieldPath, type FieldValues } from "react-hook-form";
import { FieldProblem } from "@/components/shared/field-problem";
import { OwnershipField, useOwnershipStart } from "@/features/customers/shared/components/ownership-field";
import { useCurrentUser } from "@/lib/session";
import type { Property } from "../api/use-property";

// Who brought somebody registered from a property. A broker's own property only takes customers that its captor brought:
// the captor has nothing to answer, and nobody else can register one there.
export function useNewPersonOrigin({ listing }: Pick<Property, "listing">) {
  const start = useOwnershipStart();
  const canWrite = useCurrentUser().data?.workspace?.permissions.includes("customer:write") ?? false;
  const isCaptorsOwn = start !== null && listing?.belongs_to === "captor";
  const isOfSomebodyElse = isCaptorsOwn && !listing.is_captor;
  return {
    start: isCaptorsOwn ? ("me" as const) : start,
    canRegister: canWrite && !isOfSomebodyElse,
    captorsOnly: isOfSomebodyElse ? (listing.captor?.name ?? "quem capta o imóvel") : undefined,
  };
}

export type NewPersonOrigin = ReturnType<typeof useNewPersonOrigin>;

// What only the captor does: include an owner, or register somebody new where the search still includes a customer.
export function CaptorsOnly({
  origin: { captorsOnly },
  action,
}: {
  origin: NewPersonOrigin;
  action: "incluir" | "cadastrar";
}) {
  if (!captorsOnly) return null;
  return (
    <p className="text-sm text-muted-foreground wrap-anywhere">
      Neste imóvel só entram clientes trazidos por {captorsOnly}. Para {action} alguém novo, peça a essa pessoa.
    </p>
  );
}

// Said once under a list with somebody whose record the reader does not open.
export const NotYoursToRemove = () => (
  <p className="text-sm text-muted-foreground">Só o titular ou um administrador pode tirar quem não é seu cliente.</p>
);

export function OriginField<Values extends FieldValues, Output>({
  control,
  origin,
  onChanged,
}: {
  control: Control<Values, unknown, Output>;
  origin: NewPersonOrigin;
  onChanged?: () => void;
}) {
  const { error } = useController({ control, name: "ownership" as FieldPath<Values> }).fieldState;
  if (origin.start !== "me") return <OwnershipField control={control} onChanged={onChanged} />;
  return (
    <div className="space-y-2">
      <p className="text-sm">Este cliente entra como trazido por você.</p>
      {error && <FieldProblem>{error.message}</FieldProblem>}
    </div>
  );
}
