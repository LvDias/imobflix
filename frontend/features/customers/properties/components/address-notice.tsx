import { useState } from "react";
import { focusOnMount } from "@/components/shared/failure-text";
import { Alert, AlertDescription } from "@/components/ui/alert";

// Whether what the address asks for is not there. Not when it leaves after it was found: the person saw it leave.
export function useIsMissing(wanted: string | null | undefined, isThere: boolean | undefined) {
  const [found, setFound] = useState<string>();
  if (wanted && isThere && found !== wanted) setFound(wanted);
  return Boolean(wanted) && !isThere && found !== wanted;
}

// It takes the focus, as the month would: the section is far below the top of the page.
export function AddressNotice({ children }: { children: React.ReactNode }) {
  return (
    <Alert role="note" ref={focusOnMount} tabIndex={-1}>
      <AlertDescription className="text-foreground">{children}</AlertDescription>
    </Alert>
  );
}
