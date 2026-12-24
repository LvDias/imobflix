import type { BrowserContext } from "@playwright/test";

/** WebKit has no permission to write: it lets a page write without asking. */
export const allowClipboard = (context: BrowserContext) =>
  context.grantPermissions(
    context.browser()?.browserType().name() === "webkit" ? ["clipboard-read"] : ["clipboard-read", "clipboard-write"],
  );
