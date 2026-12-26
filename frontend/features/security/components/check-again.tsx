import { Button } from "@/components/ui/button";
import { buttonClass } from "./inline-form";

// Only reads: it never sends again what was asked.
export function CheckAgain({
  pending,
  onPending,
  check,
}: {
  pending: boolean;
  onPending: (pending: boolean) => void;
  check: () => Promise<void>;
}) {
  return (
    <Button
      type="button"
      variant="outline"
      className={buttonClass}
      aria-disabled={pending}
      onClick={async () => {
        if (pending) return;
        onPending(true);
        await check();
        onPending(false);
      }}
    >
      Conferir de novo
    </Button>
  );
}
