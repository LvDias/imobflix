# Who looks for a property like this one

**Status, 2026-12-27: written with its code, waiting for review.** Behind `PROPERTY_MATCH_ENABLED`, off.

Marks: **[A]** asked for in the request. **[R]** our choice, the most conservative one, for Luan to confirm. **†** a text that Luan has not read. **[confirmar]** a legal doubt. The brief does not have this feature.

## Goal

The broker writes down, in fields, what a customer looks for. From the customer, sees the properties that fit; from a property, the customers it may suit. Always with the reason, in words.

## Out of scope

A note from 0 to 100, or any order by how well it fits; almost matches; messages, e-mails, notices or anything sent to the customer or to the broker; more than one search for each customer; a free text; filling the search from the site or from a lead; searches in the list of customers or in a spreadsheet; the units and floor plans of a development; what changed in the search, in the history of the customer; the chat.

## Criteria

### What the customer looks for

1. A customer has at most one search, with: comprar or alugar; state and city; up to 10 districts of that city; one or more kinds of property, from the list that properties use; the least number of bedrooms, from 1 to 5; the lowest and the highest price. Every field is optional. **There is no free text** [A].
2. What does not make sense alone is refused with 422, on the field: a price without comprar or alugar, a city without its state or a state without a city, a district without a city, a highest price below the lowest.
3. It can be changed and emptied at any time. Changed elsewhere meanwhile, 409, and nothing is saved. The same content sent again, after a lost answer, is accepted and changes nothing.
4. Seen and changed by who sees and changes the customer. Any other customer answers 404, as one that does not exist.

### When a property fits

5. **It fits when every field that is filled is satisfied.** One that is not satisfied is enough to leave it out:

   | Filled | The property |
   |---|---|
   | comprar / alugar | is for sale / for rent. One for both fits either |
   | city | is in that city of that state |
   | districts | is in any of them |
   | kinds | is any of them |
   | bedrooms | has that many or more |
   | price, comprar | has a **sale** price in the range, with both ends |
   | price, alugar | has a **rent** in the range, with both ends, without condomínio and IPTU |

   Cities and districts are compared without accents, capital letters or repeated spaces.
6. **What the property does not say does not fit** [R]: without a price it never fits a search with a price, nor without bedrooms one with bedrooms. The screen says so.
7. **A search with nothing filled matches nothing** [A]. One with only comprar or alugar also matches nothing [R]: it would bring every property of the account.
8. Only a property that is **Disponível** [R]. Reserved, sold, rented, off the market, removed, with its data erased, or leaving with its broker: never. On the page of one that is not available, the block says why it is empty, and never how many customers there would be.

### Who sees what

9. **From a property, only the customers that the list of customers shows to that person** [A]: in an agency, a broker sees the ones they brought or attend. The number says how many of those, and nothing says that there are others, in the screen or in the API.
10. **From a customer, only the properties that the list of properties shows to that person.** In an agency it includes the ones they see only in the overview, with nothing that the overview does not have: never the owner or the exact address.
11. A removed, merged or erased customer, or one who left with a broker, is in no list.
12. It needs `customer:read`, `customer:write` to change, and `property:read` for both lists. The chat reads none of it.
13. **Limit:** the owner of a property who also looks for one like it is in the list of their own property. Leaving them out would tell a broker who sees only the overview that they are the owner.

### The reasons

14. Each line says, in words, what made it fit: one reason for each filled field, as "Quer comprar" and "Bairro que procura: Moema". There is no note and no "best".
15. The properties come with the last changed first, and the customers with the search last changed first. 10 at a time.

### The data of the person

16. It is personal data, typed by the broker, only for this search [confirmar: legal basis, the same of the record]. It is never used for anything else.
17. **Export:** whole, in `property_search`. **Erasure:** deleted, with the customer. **Merge:** the kept record stays with its own when it matches something (criterion 7); otherwise the more filled of the two stays, and the one of the kept record when both are alike: one with only comprar or alugar never deletes a complete one; the one that does not stay is deleted. The sheet says so before.
18. **Removing** a customer keeps the search, out of every list, and restoring brings it back.
19. **Departure of a broker** [R]: it goes with their customer only when nobody else wrote in it, as a referral. Otherwise it stays in the copy of the agency until that copy is erased, and does not arrive.
20. **Closing the account** deletes it. **Going back to a backup** keeps the ones of now: one emptied or erased since does not come back.
21. The audit says who changed the search of which customer and which fields, never the values. No log has them.

### Cost

22. With 10,000 customers with a search and 2,000 properties in one account, each list answers in less than one second in the database of the tests. `property_searches_city_idx` finds the searches of a city. No index of the properties has the city: one that begins with the account finds them, and every property of the account is compared.

### Switch

23. With `PROPERTY_MATCH_ENABLED` off, or in an account without properties, nothing new shows, `/api/me` has no `property_match_enabled`, and the four routes answer 404. Turning it off erases nothing, and what is stored is still exported and erased. With it off, a merge also keeps one search (17), and the sheet does not say so.

## To confirm with Luan

- Every text, in `screens/phase-2-contacts.md` and `screens/properties.md`.
- 6, 7, 8 and 19.
