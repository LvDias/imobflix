import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { request } from "node:http";
import { createServer } from "node:https";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test as base } from "./test";

/** WebKit keeps a `__Host-` cookie only over https, also on localhost, so there the site is read through an https address. */
export const test = base.extend<object, { httpsSite: string | undefined }>({
  httpsSite: [
    async ({ browserName }, provide, { project }) => {
      if (browserName !== "webkit") return provide(undefined);
      const folder = mkdtempSync(join(tmpdir(), "e2e-https-"));
      const [key, cert] = [join(folder, "key.pem"), join(folder, "cert.pem")];
      const certificate = ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj", "/CN=localhost"];
      execFileSync("openssl", [...certificate, "-keyout", key, "-out", cert], { stdio: "ignore" });
      const { hostname, port } = new URL(project.use.baseURL ?? "");
      const server = createServer({ key: readFileSync(key), cert: readFileSync(cert) }, (asked, answer) => {
        const { method, url: path, headers } = asked;
        const passed = request({ hostname, port, method, path, headers }, (response) => {
          answer.writeHead(response.statusCode ?? 502, response.headers);
          response.pipe(answer);
        });
        passed.on("error", () => answer.destroy());
        asked.pipe(passed);
      });
      rmSync(folder, { recursive: true });
      await new Promise<void>((resolve) => server.listen(0, "localhost", resolve));
      await provide(`https://localhost:${(server.address() as AddressInfo).port}`);
      server.closeAllConnections();
      server.close();
    },
    { scope: "worker" },
  ],
  baseURL: async ({ baseURL, httpsSite }, provide) => provide(httpsSite ?? baseURL),
  ignoreHTTPSErrors: async ({ httpsSite }, provide) => provide(httpsSite !== undefined),
});
