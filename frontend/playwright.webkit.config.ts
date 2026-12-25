import { defineConfig, devices } from "@playwright/test";
import base from "./playwright.config";

export default defineConfig({
  ...base,
  // Divides the parts by test: one file alone has more than 150.
  fullyParallel: true,
  // Without a graphics card it draws several times slower than Chromium.
  timeout: 60_000,
  // What passes the second time is told apart as flaky, and what fails leaves a trace.
  retries: 1,
  use: { ...base.use, ...devices["Desktop Safari"], deviceScaleFactor: 1, trace: "on-first-retry" },
});
