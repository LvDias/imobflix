import { CircleAlert } from "lucide-react";
import { Alert, AlertDescription } from "@/components/ui/alert";

export function FormAlert({ children, role }: { children: React.ReactNode; role?: "presentation" }) {
  return (
    <Alert variant="destructive" {...(role && { role })}>
      <CircleAlert aria-hidden />
      <AlertDescription>{children}</AlertDescription>
    </Alert>
  );
}

// For what comes with something else that has the focus: read after it, and not over it.
export function QuietAlert({ children }: { children?: React.ReactNode }) {
  return (
    <div role="status" className="empty:sr-only">
      {children && <FormAlert role="presentation">{children}</FormAlert>}
    </div>
  );
}
