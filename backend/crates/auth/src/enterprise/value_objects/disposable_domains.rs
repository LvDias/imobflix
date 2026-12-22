use std::collections::HashSet;
use std::sync::LazyLock;

use shared_kernel::UseCaseError;

use crate::enterprise::value_objects::Email;

static DISPOSABLE_DOMAINS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    include_str!("../../../data/disposable-email-domains.txt")
        .lines()
        .collect()
});

pub fn refuse_disposable(email: &Email) -> Result<(), UseCaseError> {
    if is_disposable(email) {
        return Err(UseCaseError::validation(
            "email",
            "Não aceitamos e-mails temporários. Use outro endereço.",
        ));
    }
    Ok(())
}

fn is_disposable(email: &Email) -> bool {
    let domain = email
        .normalized()
        .rsplit_once('@')
        .map(|(_, domain)| domain);
    std::iter::successors(domain, |domain| {
        domain.split_once('.').map(|(_, parent)| parent)
    })
    .any(|domain| DISPOSABLE_DOMAINS.contains(domain))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listed_domains_and_their_subdomains_are_disposable() {
        for (address, expected) in [
            ("ana@mailinator.com", true),
            ("ana@MAILINATOR.com", true),
            ("ana@caixa.mailinator.com", true),
            ("ana@inventadomailinator.com", false),
            ("ana@gmail.com", false),
            ("ana@hotmail.com", false),
            ("ana@outlook.com", false),
            ("ana@uol.com.br", false),
            ("ana@example.com", false),
        ] {
            assert_eq!(
                is_disposable(&Email::parse(address).unwrap()),
                expected,
                "{address}"
            );
        }
    }
}
