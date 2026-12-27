# Key of the reminders with the site closed

`PUSH_VAPID_PRIVATE_KEY` signs the notices that leave for the push services of the browsers (Web Push, VAPID). The API makes the public one from it and gives it to the browsers, so there is no pair to copy.

1. On your own computer, in the terminal: `openssl rand -hex 32`.
2. Copy the result straight into `PUSH_VAPID_PRIVATE_KEY`, in EasyPanel, and into the password manager. Never in a chat, an e-mail, an issue or the repository, and never the same as an `AUTH_*` key.
3. **Deploy.** The log of the start says `notices_to_devices="on"`.

If the API says that it is not a key of the curve, make another one: about one in four thousand million is not.

## Change it, or a leaked key

Whoever has the key still needs the address of each device, which is encrypted in the database. Change it all the same:

1. Put a new value in `PUSH_VAPID_PRIVATE_KEY` and press **Deploy**.
2. The devices were turned on for the old key, and the push services refuse the new one. Erase them: `docker exec -i <postgres> psql -U imobflix -d imobflix -c 'DELETE FROM auth.push_devices'`.
3. Each person turns it on again in Configurações → "Avisos da agenda". Nobody is signed out.
