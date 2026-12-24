# Proof of the chat behind the production Caddy

Repeat it before turning the chat on, and after a change to `deploy/Caddyfile`, to `answer.rs` or to `shutdown.rs`. It runs on one machine with Docker: the model is invented, no real key exists and nothing reaches Anthropic.

## Setup

1. Build the images of `backend/` and `frontend/`. Use `deploy/compose.prod.yml` and `deploy/Caddyfile` as they are, with an override outside the repository, under a project name of its own. Start only Postgres, RustFS, the migrations, the API, the web and Caddy.
2. Make a certificate authority for the day and, with it, a certificate for `api.anthropic.com`, `api.resend.com` and the address of `WEB_URL`. In the override, mount the authority in the API and point `SSL_CERT_FILE` to it.
3. Write a small server that answers for Anthropic, Resend and Evolution, and send the three names to it with `extra_hosts`. It logs when each line leaves and when a connection closes, and keeps the codes of the sign-up. The question chooses how many lines come and the pause between them.
4. Put a proxy with TLS and HTTP/2 in front of Caddy. It stands in for the one of EasyPanel and does not prove it.
5. Every key is invented, and `ANTHROPIC_API_KEY` is a text that cannot be mistaken for a real one.

## What must happen

| Case | Expected |
|---|---|
| 8 lines, one each 0.7 s, in HTTP/1.1 and HTTP/2, with `Accept-Encoding: gzip, br, zstd` | each line reaches the client a few ms after it left, never all at the end |
| 4 lines, one each 55 s | all arrive, and the answer ends with `done` |
| Silence above 60 s | the API ends it with `answer_cut` at 60 s |
| "Parar", and closing the tab | the connection to the model closes at once |
| `docker stop` with an answer running | the screen shows "A resposta parou no meio. Tente de novo." and never stays in "Pensando…"; the container ends in about a second, with exit code 0 |
| `docker kill` with an answer running | the same text on the screen |

In `assistant.model_calls`, a whole answer has its real cost. One that was stopped, by the person or by `docker stop`, has the real input plus the longest answer. After `docker kill`, `charged_micros` stays empty and the whole reserve counts.

## What it does not prove

The proxy of EasyPanel, the real model and a real phone. Check the three on the real address before opening the chat to anybody else.
