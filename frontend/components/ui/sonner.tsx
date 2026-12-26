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

// On a computer, above the buttons of an open sheet, which stands on the same side: a notice that stays would hide "Salvar".
// Without a sheet it goes back to the corner. A pointer that stays on a notice stops its clock, and higher up it would be
// where "Salvar" was, and over the buttons of the page.
const aboveSheet = "lg:in-[body:has([data-slot=sheet-content][data-state=open])]:bottom-24!"

// While a finger holds a notice the library stops the clock of all of them, and it only knows a touch that ends well.
// When the browser takes the touch to scroll, this ends it, from where it began: a notice is not thrown away for that.
function endTouch({ target }: React.PointerEvent) {
  const notice = (target as Element).closest<HTMLElement>("[data-sonner-toast]")
  if (!notice) return
  for (const side of ["x", "y"]) notice.style.setProperty(`--swipe-amount-${side}`, "0px")
  target.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }))
}

// After a touch the browser moves a mouse to it that never leaves, and the clock of the other notices would stay stopped.
function leaveButton({ target, nativeEvent }: React.MouseEvent) {
  if (!(target as Element).closest("[data-button]") || (nativeEvent as PointerEvent).pointerType === "mouse") return
  target.dispatchEvent(new MouseEvent("mouseout", { bubbles: true }))
}

// A notice stays for a moment after its button is pressed, and the library would take a second press as another one.
function pressOnce(event: React.MouseEvent) {
  if (!(event.target as Element).closest("[data-removed=true]")) return
  leaveButton(event)
  event.stopPropagation()
}

const Toaster = ({ ...props }: ToasterProps) => {
  const { theme = "system" } = useTheme()

  return (
    <div className="contents" onPointerCancel={endTouch} onClickCapture={pressOnce} onClick={leaveButton}>
      <Sonner
        theme={theme as ToasterProps["theme"]}
        // An open sheet turns the pointer off for the page. Only the button of a notice gets it back: the rest may cover the sheet.
        // The size needs "!" because the styles of the library stand outside the layers of Tailwind.
        className={`toaster group [&_[data-button]]:h-11! md:[&_[data-button]]:h-9! [&_[data-visible=true]_[data-button]]:pointer-events-auto ${aboveSheet} ${sizes}`}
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
    </div>
  )
}

export { Toaster }
