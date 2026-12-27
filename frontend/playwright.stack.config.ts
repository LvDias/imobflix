import { defineConfig, devices } from "@playwright/test";
import { webUrl } from "./e2e-stack/stack";

const asInTheSite = "**/*-off.spec.ts";
// It starts the APIs of the stack again, so it runs alone. A plain run has it after the others, when they all pass; GitHub gives it
// a step of its own, with `--project catalogue --no-deps`.
const catalogue = "**/catalogue.spec.ts";

export default defineConfig({
  testDir: "./e2e-stack",
  projects:
    process.env.DEPARTURES_ENABLED === "false"
      ? [{ name: "off", testMatch: asInTheSite }]
      : [
          { name: "stack", testIgnore: [asInTheSite, catalogue] },
          { name: "catalogue", testMatch: catalogue, dependencies: ["stack"] },
        ],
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
