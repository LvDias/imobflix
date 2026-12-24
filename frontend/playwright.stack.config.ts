import { defineConfig, devices } from "@playwright/test";
import { webUrl } from "./e2e-stack/stack";

export default defineConfig({
  testDir: "./e2e-stack",
  fullyParallel: true,
  workers: 3,
  timeout: 120_000,
  expect: { timeout: 20_000 },
  reporter: "list",
  use: {
    ...devices["Desktop Chrome"],
    baseURL: webUrl,
    locale: "pt-BR",
    actionTimeout: 30_000,
    trace: "retain-on-failure",
    // Voltar as in a real browser, which may bring back the page as it was left. The headless shell never does.
    channel: "chromium",
    launchOptions: { ignoreDefaultArgs: ["--disable-back-forward-cache"] },
  },
});
