# Morning e-mail

**Status, 2026-12-27: written with its code, waiting for review.** Behind `MORNING_EMAIL_ENABLED`, on in production.

Marks: **[B]** in the brief. **[R]** our choice, the most conservative one, for Luan to confirm. **†** a text that waits for his reading.

## Goal

The broker knows, before opening the product, how many follow-ups and visits the day has, and at what hours.

## Out of scope

Late follow-ups, birthdays, charges and customers waiting for an answer; a reminder before each visit; choosing the hour or the days; the same by WhatsApp or push; an e-mail to the customer; a link that turns it off without signing in; sending again by request.

## Criteria

### What it says

1. One e-mail a day, with the day and, **for each account that has something today**, its name, how many visits with their hours, and how many follow-ups with their hours. A follow-up without an hour is counted as "sem hora".
2. **It never has the name of a customer, a phone, an address, a property, an amount, the text of a follow-up or a note** [B]: not in the subject, in the first line that the mail program shows, in the links nor in the log. The reading asks the database only whether each one is a visit and its hour, so nothing else is there to leak.
3. The subject is always the same, "Sua agenda de hoje no Imobflix" †. The first line of the body is the day.
4. The name of the account is there because one person may have several. It is the name that the person already chose or sees in the product, never of a customer. In the log, only the id of the e-mail.
5. Only what is open and is for today. What is late is on the screen [R]: it would come every day, and would turn a silent day into an e-mail.
6. **No e-mail on a day with nothing** [B].
7. Each account has a link to its Agenda. In another account, the product asks before changing, as with the other e-mails.

### Who gets it

8. **It starts off for each person** [R]. Nobody starts to receive an e-mail that they did not ask for, and what the day has never reaches an inbox shared with somebody else by surprise. Who wants it turns it on in Configurações → Segurança, "E-mail da manhã" †.
9. Turned on, the first one is **on the next day**. So turning it off and on again never gives two on the same day.
10. Turned off, it stops from the next sending on. The e-mail says where to turn it off, with a link to that place, which asks to sign in [R]: an open link would let whoever got the e-mail forwarded change a choice of the person.
11. It is a choice of the **person**, not of the account: one e-mail with all their accounts.
12. In each account, only what is in the person's own name and that they may see at that moment, by the same rule of the Agenda. The follow-ups of somebody else are never counted, not even for a manager.
13. An account that the person left, that was closed or that Imobflix suspended is out. Without any other, no e-mail.
14. No e-mail to an unconfirmed address or to an erased person. It goes to the address the person has at that moment.
15. Who has a new version of the Termos to accept gets none that day: the product would not open. Until they accept, the card is not there and its routes are closed.

### When

16. Between **7h and 12h of São Paulo** [R], which is the only time zone of the product. The routine looks every 5 minutes.
17. **Once per person and day**, with two routines at once, or a restart: the day is claimed in the database before anything is read, and the id of the e-mail comes from the person and the day, so a restored copy sends the same one. The mail service refuses to deliver the same id twice.
18. With the mail service down, it tries again after 5, 10, 20, 40 and then 60 minutes, with the same id and the hours of that moment. **After 12h that day is given up** [R]: the morning is over, and the next e-mail is the one of the next day. If the service says that its quota is over, the day of that person is given up at once.
    - A retry whose text changed meanwhile may be taken by the service as already sent: that day may then have none, never two.
    - **At most 30 people a day, over all accounts** [R], because the plan of the mail service has a daily limit and the codes, the password recovery and the security notices share it. A person with nothing in the day also takes a place. The log warns when the 30th is taken, without names. Who was left out comes first the next day.
19. The day is looked at once. With nothing at 7h, a follow-up created at 9h gives no e-mail.

### Visits

20. The visits are counted apart by their mark, also with `VISITS_ENABLED` off: as in `visits.md`, criterion 22, the ones already scheduled go on as visits.

### Record, copy, erasure and restoring

21. Turning it on and off is in "Atividade de segurança" of the person. The audit of an account says nothing: it is not of an account.
22. The copy of the person's own data says whether it is on, when there was ever a choice. Erasing the person erases it.
23. Kept: the choice, the last day, the id and the attempts of that day. Never what the e-mail said.
24. Restoring a copy with `restore-after-changes.md` keeps the choice as it is now, and what was already sent today. A plain restore (`backup.md`) brings back the choices of the copy, like everything else. Merging customers, a broker leaving an agency and closing an account change nothing here: the accounts are read at the moment of sending.

### Switch

25. With `MORNING_EMAIL_ENABLED` off, nothing is sent, the card is not on the screen, `/api/me` has no `morning_email_enabled` and turning it on is refused with 422. Turning it off is always taken. Turning the switch off erases no choice.

## Texts †

```
Hoje, 15/01/2026, você tem na agenda:

Conta Exemplo
- 2 visitas: 10:00 e 15:30
- 3 follow-ups: 09:00 e 2 sem hora
Abrir a agenda: <address>/agenda?conta=<id>

Você recebe este e-mail porque ligou o "E-mail da manhã". Para desligar, entre em Configurações, Segurança:
<address>/configuracoes/seguranca

O Imobflix nunca pede sua senha ou código por e-mail.
```

The card: title "E-mail da manhã"; "Um e-mail por dia, de manhã, com quantos follow-ups e visitas você tem e os horários. Sem nomes de clientes. Em dia sem nada, não enviamos."; "Quero receber o e-mail da manhã"; "Pronto. O primeiro chega amanhã de manhã, se houver algo na agenda."; "E-mail da manhã desligado."; refused, "O e-mail da manhã não está disponível agora.". In the record: "E-mail da manhã ligado" and "E-mail da manhã desligado".

## To confirm with Luan

- It starts off for each person (8). The other way reaches more people, and surprises them.
- From 7h to 12h (16, 18).
- What is late stays out (5).
- **Limit:** 30 people a day (18), because the free plan of the mail service stops at 100 e-mails a day (`../ops/gateways.md`). Which plan Imobflix has was not checked. With more than 30 people, some get none on some days, until the number is raised in the code.
- **[confirmar]** whether an e-mail about the person's own work, that they turned on, needs anything else under the LGPD.
