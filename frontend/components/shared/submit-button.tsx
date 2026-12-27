"use client";

import { Button } from "@/components/ui/button";

export function SubmitButton({
  ref,
  form,
  destructive = false,
  pending,
  pendingLabel,
  describedBy,
  disabled,
  justOpened = false,
  children,
}: {
  ref?: React.Ref<HTMLButtonElement>;
  form?: string;
  destructive?: boolean;
  pending: boolean;
  pendingLabel: string;
  describedBy?: string;
  disabled?: boolean;
  // Of `useJustOpened`.
  justOpened?: boolean;
  children: React.ReactNode;
}) {
  return (
    <Button
      ref={ref}
      type="submit"
      form={form}
      variant={destructive ? "destructive" : "default"}
      className="h-11 w-full disabled:opacity-100"
      disabled={disabled}
      aria-disabled={pending || justOpened}
      data-just-opened={justOpened || undefined}
      aria-describedby={describedBy}
      onMouseDown={(event) => {
        if (justOpened) event.preventDefault();
      }}
      // Enter in a field also comes here.
      onClick={(event) => {
        if (pending || justOpened) event.preventDefault();
      }}
    >
      {pending ? pendingLabel : children}
    </Button>
  );
}
