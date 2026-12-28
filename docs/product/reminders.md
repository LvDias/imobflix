# Reminders of the agenda

**Status, 2026-12-27: written with its code, waiting for review.** Asked by Luan on 2026-12-27: the agenda should send notifications with sound. Two parts, which can be published apart. Screens: `screens/phase-2-agenda.md`, "Reminders".

Marks: **[R]** our choice, for Luan to confirm.

## Part 1: with Imobflix open

No variable: it is off on every device until the person turns it on there.

1. The person turns it on with "Ativar avisos com som", which plays the sound at once. The choice is of the device: on, or off. The volume is the one of the device.
2. For each open follow-up or visit of today with an hour, and with the signed-in person in charge in the active account, a notice appears 10 minutes before and another, in its place, at the hour, with a short sound.
3. A follow-up without an hour has no notice [R]: "Para hoje", of Início, already shows it when the person opens the app.
4. With several tabs open, each one shows the notice and only one makes the sound.
5. A page that is loaded again does not repeat a notice.
6. Before showing, the list is read again. What was completed, moved, erased or handed over has no notice, and one on the screen leaves within 5 minutes, or at once when it was done in the same tab.
7. A computer that slept shows on return what is up to 30 minutes late [R], and nothing older. A notice that nobody closed leaves then too.
8. Another account, another person, the end of the session or the loss of the permission takes the notices away.
9. The list is one request every 5 minutes, only while it is on, and one more right before a notice.
10. The browser may refuse the sound: the screen says so when the person turns it on or tests it, and the notice shows all the same.
11. The notice is announced by screen readers, never takes the focus, stays until it is closed or is too late, and leads to the agenda.

**Limits.** The tab has to stay open: a phone that locks, or a browser that puts the tab to sleep, holds the notice until the person comes back. A hidden tab may be up to a minute late. After a reload, most browsers only let the page sound once the person touches it. A follow-up registered for less than 10 minutes ahead is told right away. The list has up to 100 follow-ups with an hour in a day. Only today is read: one at 00:05 has no notice at 23:55, and is told up to 5 minutes after midnight.

## Part 2: with Imobflix closed

On by itself, with nothing to fill in: Luan does not want a screen that arrives hidden. `PUSH_NOTICES_ENABLED=false` is only to turn it off in a hurry: the API answers 404 in its routes, nothing is sent and the screen does not offer it.

12. The person turns it on in each device, and the browser asks for its permission. The choice is in the popup of the bell of the Agenda and in "Avisos da agenda", never as a card on the page. It says what each device needs: on an iPhone or iPad, Imobflix has to be on the home screen, and opened from there.
13. 10 minutes before each open follow-up or visit with an hour, the devices of who is in charge at that moment get "Você tem um compromisso às 14:30". Never the name, the action nor the place: it shows on a locked screen.
14. Only the account that is active in that session, and only what that person sees in it at that moment. A suspended or closed account, a person taken out of it and a login that was closed send nothing: this is looked at again right before each notice.
15. Each device gets one notice for each hour, also with several follow-ups at that hour and with two copies of the API. A push service that failed is tried again until the hour; after it, nothing is sent.
16. The device is linked to the session. Nothing is sent to it once the session ends, and it is erased within a minute: sign-out, "Encerrar" and "Encerrar todas", a password that was reset, an account that was erased. It is erased too when the push service says that it is gone (404 or 410), and when the person turns it off.
17. The address of the device comes from the browser, so the server only accepts the known push services, over HTTPS and port 443, follows no redirect and waits 10 seconds at most.
18. The address and the keys of the device are encrypted. The copy of the own data says which sessions get the notices, never the addresses.
19. The sound is of the system of the device: a page cannot choose it.
20. The key that signs the notices is made by the API from `AUTH_ENCRYPTION_KEY`. When it changes, or the browser drops its subscription, the device subscribes again by itself the next time its person opens Imobflix there, only if that session had it on and the browser still allows it.

**Limits.** The push service of the browser (Google, Mozilla, Apple or Microsoft) carries the message, encrypted, and knows the device and the time. A notice already with the push service cannot be called back: a device that was offline may still show it after a sign-out, until the hour. A session that was not used for 30 days ends, and the notices of that device with it. With Imobflix open, the notice of part 1 may show beside this one. A follow-up registered less than a minute ahead may have none. A browser that changes its address by itself gets nothing until Imobflix is opened there; if the push service said meanwhile that the old one is gone, the person turns it on again.

## Not proved yet

**On a real iPhone, opened from the home screen.** There Imobflix is an app of its own, with no button of the browser to go back. Try each one, and that there is a way back to where the person was:

- opening a file of a customer;
- exporting data;
- printing a contract template;
- reading the terms in the sign-up;
- the WhatsApp link of a customer;
- leaving for the code that arrives by e-mail, and coming back to type it.

An icon added before this version may go on opening the site in the browser: the popup asks to remove it and add it again.

**On any device:** a real notice, with Imobflix closed, on an iPhone, on Android, and on a computer with Chrome, Edge, Firefox and Safari.

## Out of scope

Choosing how long before; other sounds; e-mail or WhatsApp; reminders to the customer; a quiet period; external calendars.
