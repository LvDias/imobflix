"use client";

import { Button } from "@/components/ui/button";

export function SubmitButton({
  form,
  pending,
  pendingLabel,
  children,
}: {
  form?: string;
  pending: boolean;
  pendingLabel: string;
  children: React.ReactNode;
}) {
  return (
    <Button
      type="submit"
      form={form}
      className="h-11 w-full"
      aria-disabled={pending}
      onClick={(event) => {
        if (pending) event.preventDefault();
      }}
    >
      {pending ? pendingLabel : children}
    </Button>
  );
}
