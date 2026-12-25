"use client";

import { cn } from "cn";
import { Ellipsis, type LucideIcon } from "lucide-react";
import { useId } from "react";
import { Button } from "@/components/ui/button";

export function ItemOptions({
  item,
  open,
  onOpenChange,
  children,
}: {
  item: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  children: React.ReactNode;
}) {
  const id = useId();
  return (
    <>
      <Button
        variant="outline"
        size="icon"
        className="size-11 md:hidden"
        aria-label={`Opções de ${item}`}
        aria-expanded={open}
        aria-controls={id}
        onClick={() => onOpenChange(!open)}
      >
        <Ellipsis aria-hidden />
      </Button>
      <div
        id={id}
        className={cn("max-md:grid max-md:w-full max-md:grid-cols-2 max-md:gap-2 max-md:py-2 md:flex md:gap-1 large-text:grid-cols-1", !open && "max-md:hidden")}
      >
        {children}
      </div>
    </>
  );
}

export function ItemAction({
  icon: Icon,
  label,
  item,
  disabled = false,
  className,
  onClick,
  ...props
}: Omit<React.ComponentProps<typeof Button>, "children"> & { icon: LucideIcon; label: string; item: string }) {
  return (
    <Button
      {...props}
      variant="outline"
      title={label}
      aria-label={`${label} ${item}`}
      aria-disabled={disabled}
      className={cn("h-11 aria-disabled:opacity-50 md:size-9 md:p-0", className)}
      onClick={disabled ? undefined : onClick}
    >
      <Icon aria-hidden />
      <span className="md:hidden">{label}</span>
    </Button>
  );
}
