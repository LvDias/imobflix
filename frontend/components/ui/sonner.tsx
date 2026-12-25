"use client"

import {
  CircleCheckIcon,
  InfoIcon,
  Loader2Icon,
  OctagonXIcon,
  TriangleAlertIcon,
} from "lucide-react"
import { useTheme } from "next-themes"
import { Toaster as Sonner, type ToasterProps } from "sonner"

// The library writes its sizes in pixels, which do not grow with the text of the browser: here they are the same, in rem.
// With large text the buttons go below, and a text taller than the screen scrolls, with them in sight.
const sizes =
  "[&_[data-sonner-toast]]:text-[0.8125rem]! [&_[data-button]]:text-[0.75rem]! [&_[data-icon]]:size-4! " +
  "large-text:[&_[data-sonner-toast]]:flex-wrap! large-text:[&_[data-content]]:grow! large-text:[&_[data-content]]:basis-[calc(100%-2rem)]! " +
  "large-text:[&_[data-content]]:max-h-[calc(100dvh-16rem)] large-text:[&_[data-content]]:overflow-y-auto large-text:[&_[data-content]]:touch-pan-y"

const Toaster = ({ ...props }: ToasterProps) => {
  const { theme = "system" } = useTheme()

  return (
    <Sonner
      theme={theme as ToasterProps["theme"]}
      // An open sheet turns the pointer off for the page. Only the button of a notice gets it back: the rest may cover the sheet.
      // The size needs "!" because the styles of the library stand outside the layers of Tailwind.
      className={`toaster group [&_[data-button]]:h-11! md:[&_[data-button]]:h-9! [&_[data-visible=true]_[data-button]]:pointer-events-auto ${sizes}`}
      icons={{
        success: <CircleCheckIcon className="size-4" />,
        info: <InfoIcon className="size-4" />,
        warning: <TriangleAlertIcon className="size-4" />,
        error: <OctagonXIcon className="size-4" />,
        loading: <Loader2Icon className="size-4 animate-spin" />,
      }}
      style={
        {
          "--normal-bg": "var(--popover)",
          "--normal-text": "var(--popover-foreground)",
          "--normal-border": "var(--border)",
          "--border-radius": "var(--radius)",
          // 356 px of the library, and never wider than the screen.
          "--width": "min(22.25rem, calc(100vw - 2rem))",
        } as React.CSSProperties
      }
      {...props}
    />
  )
}

export { Toaster }
