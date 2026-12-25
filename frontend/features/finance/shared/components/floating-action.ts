// On the phone the main action floats above the bottom bar; what is below it must keep room for the button.
// The notices (`providers.tsx`) stay above it.
export const floatingAction =
  "max-md:fixed max-md:right-4 max-md:bottom-[calc(5rem+env(safe-area-inset-bottom))] max-md:z-30 max-md:h-12 max-md:shadow-lg";
export const underFloatingAction = "max-md:pb-14 max-md:[&_:is(a,button,input,select,summary)]:scroll-mb-16";
