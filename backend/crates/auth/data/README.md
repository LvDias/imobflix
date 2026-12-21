# common-passwords.txt

Passwords refused at sign-up, reset and change, in lower case, one per line. The comparison ignores case.

- **Source:** [SecLists](https://github.com/danielmiessler/SecLists), commit `3075205c4515516f99ce22eddb2271a2ff4dd609`, files `Passwords/Common-Credentials/xato-net-10-million-passwords-1000000.txt` and `Pwdb_top-1000000.txt`, read on 2026-12-21.
- **Licence:** MIT, copyright (c) 2018 Daniel Miessler. Full text in `LICENSE`.
- **Filter:** only entries that already pass the other password rules (10 to 128 characters, at least one special character), since every other entry is refused anyway. Entries shaped like an e-mail address or a URL were left out.
- **Added by hand:** about 40 predictable Brazilian passwords, such as `senha@1234` and `brasil@2026`, which the source does not have.
