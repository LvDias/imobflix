# Decisions

Newest first. Each entry: date, decision, who decided, why. Overrides `docs/product/brief.md` where they differ.

## 2026-12-21

- **No `party` crate for now.** Luan. `customers` and `referrals` own their own person entities; create it only when a concrete need appears.
- **Phase 0 example module is `audit`** (record and list audit entries). Luan. It is real, every phase uses it, and nothing gets thrown away.
- **Same-origin deployment: the web app serves the API under `/api`** through one reverse proxy. Luan. Auth cookies stay `SameSite=Lax` with no CORS. The real domain is chosen at deploy time.
- **Transactional email starts as a fake gateway plus Mailpit in Compose.** Maestro. No paid provider until Luan's GO, before the first deploy.
- **CI on GitHub Actions, pull requests only**, running lint and tests. Maestro. Keeps private-repo minutes low.
- **Repository made private** before the first push. Luan.
