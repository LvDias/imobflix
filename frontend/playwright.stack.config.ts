import { defineConfig, devices } from "@playwright/test";
import { webUrl } from "./e2e-stack/stack";

const departuresOff = "**/departures-off.spec.ts";

export default defineConfig({
  testDir: "./e2e-stack",
  ...(process.env.DEPARTURES_ENABLED === "false" ? { testMatch: departuresOff } : { testIgnore: departuresOff }),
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
  },
});
