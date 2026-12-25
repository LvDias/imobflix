"use client"

"use client"

import * as React from "react"
import { cn } from "cn"
import { CircleIcon } from "lucide-react"
import { RadioGroup as RadioGroupPrimitive } from "radix-ui"

// Radix moves the focus in a timer, and only marks the option when the arrow is still down by then. A quick press, or
// one that waited for a busy page, is already up: the option had the focus and stayed unmarked.
function markAfterRelease(event: React.KeyboardEvent<HTMLElement>) {
  const { key, currentTarget: group, target: from } = event
  if (!key.startsWith("Arrow") || event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return
  let released = false
  document.addEventListener("keyup", () => (released = true), { once: true })
  // Queued after the timer of the option, whose handler runs first.
  setTimeout(() => {
    const option = document.activeElement
    if (!released || option === from || !(option instanceof HTMLElement) || !group.contains(option)) return
    if (option.getAttribute("aria-checked") === "false") option.click()
  })
}

function RadioGroup({
  className,
  onKeyDown,
  ...props
}: React.ComponentProps<typeof RadioGroupPrimitive.Root>) {
  return (
    <RadioGroupPrimitive.Root
      data-slot="radio-group"
      className={cn("grid gap-3", className)}
      onKeyDown={(event) => {
        onKeyDown?.(event)
        markAfterRelease(event)
      }}
      {...props}
    />
  )
}

function RadioGroupItem({
  className,
  ...props
}: React.ComponentProps<typeof RadioGroupPrimitive.Item>) {
  return (
    <RadioGroupPrimitive.Item
      data-slot="radio-group-item"
      className={cn(
        "aspect-square size-5 shrink-0 rounded-full border border-input text-primary shadow-xs transition-[color,box-shadow] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-destructive/20 dark:bg-input/30 dark:aria-invalid:ring-destructive/40",
        className
      )}
      {...props}
    >
      <RadioGroupPrimitive.Indicator
        data-slot="radio-group-indicator"
        className="relative flex items-center justify-center"
      >
        <CircleIcon className="absolute top-1/2 left-1/2 size-2 -translate-x-1/2 -translate-y-1/2 fill-primary" />
      </RadioGroupPrimitive.Indicator>
    </RadioGroupPrimitive.Item>
  )
}

export { RadioGroup, RadioGroupItem }
