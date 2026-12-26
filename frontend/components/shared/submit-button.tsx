"use client";

import { Button } from "@/components/ui/button";

export function SubmitButton({
  form,
  destructive = false,
  pending,
  pendingLabel,
  describedBy,
  disabled,
  children,
}: {
  form?: string;
  destructive?: boolean;
  pending: boolean;
  pendingLabel: string;
  describedBy?: string;
  disabled?: boolean;
  children: React.ReactNode;
}) {
  return (
    <Button
      type="submit"
      form={form}
      variant={destructive ? "destructive" : "default"}
      className="h-11 w-full disabled:opacity-100"
      disabled={disabled}
      aria-disabled={pending}
      aria-describedby={describedBy}
      onClick={(event) => {
        if (pending) event.preventDefault();
      }}
    >
      {pending ? pendingLabel : children}
    </Button>
  );
}
