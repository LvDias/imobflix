import { defineConfig, devices } from "@playwright/test";
import { webUrl } from "./e2e-stack/stack";

export default defineConfig({
  testDir: "./e2e-stack",
  workers: 3,
  timeout: 60_000,
  expect: { timeout: 10_000 },
  reporter: "list",
  use: { ...devices["Desktop Chrome"], baseURL: webUrl, locale: "pt-BR", trace: "retain-on-failure" },
});
