// On the root once the page has to go, because its data can no longer be shown.
export const pageHasToGo = "data-page-has-to-go";

// The only way to make the browser ask before the page is left. Every guard reads the same mark: stopping their
// listeners from another one depends on who registered first, and Chromium then asks anyway.
export function holdBrowser() {
  const hold = (event: BeforeUnloadEvent) => {
    if (!document.documentElement.hasAttribute(pageHasToGo)) event.preventDefault();
  };
  window.addEventListener("beforeunload", hold);
  return () => window.removeEventListener("beforeunload", hold);
}

export function letBrowserGo() {
  document.documentElement.setAttribute(pageHasToGo, "");
}
