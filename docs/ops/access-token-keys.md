# Access token keys

`AUTH_JWT_KEY` signs the access token (JWT, Ed25519, 15 minutes). Generate it with `openssl rand -hex 32`. It must differ from every other `AUTH_*` key and never enters the repository.

## Planned rotation

1. Set `AUTH_JWT_PREVIOUS_KEY` to the current `AUTH_JWT_KEY`.
2. Set `AUTH_JWT_KEY` to a new value and restart the API. New tokens use the new key; the ones already issued keep working.
3. After 15 minutes, empty `AUTH_JWT_PREVIOUS_KEY` and restart.

Nobody is signed out.

## Leaked key

Replace `AUTH_JWT_KEY`, leave `AUTH_JWT_PREVIOUS_KEY` empty and restart. Every access token stops working at once, and each browser gets a new one with its refresh token.
