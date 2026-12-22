use super::{BookKind, EntryGroup, Risk};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartingCategory {
    pub name: &'static str,
    pub group: EntryGroup,
    pub risk: Option<Risk>,
    pub subcategory: Option<&'static str>,
}

const BUSINESS: &[(EntryGroup, &[&str])] = &[
    (
        EntryGroup::Income,
        &[
            "Vendas diretas",
            "Vendas por parceiros",
            "Conteúdo e mídia",
            "Patrocínios e parcerias",
            "Outras receitas",
        ],
    ),
    (
        EntryGroup::Expense,
        &[
            "Marketing",
            "Pessoas",
            "Produção",
            "Logística",
            "Ferramentas e infraestrutura",
            "Administrativo",
            "Governo",
            "Projetos e P&D",
        ],
    ),
    (EntryGroup::Contribution, &["Aportes dos sócios"]),
    (EntryGroup::Withdrawal, &["Retiradas dos sócios"]),
];

const PERSONAL: &[(EntryGroup, &[&str])] = &[
    (
        EntryGroup::Income,
        &["Trabalho", "Outras receitas", "Outras vendas"],
    ),
    (
        EntryGroup::Expense,
        &[
            "Essencial",
            "Segurança",
            "Oportunidade",
            "Supérfluo",
            "Amortização",
            "Empresa",
        ],
    ),
];

const WITH_RISK: [(&str, EntryGroup, Risk); 6] = [
    ("Alto risco", EntryGroup::Investment, Risk::High),
    ("Médio risco", EntryGroup::Investment, Risk::Medium),
    ("Baixo risco", EntryGroup::Investment, Risk::Low),
    ("Resgate de alto risco", EntryGroup::Redemption, Risk::High),
    (
        "Resgate de médio risco",
        EntryGroup::Redemption,
        Risk::Medium,
    ),
    ("Resgate de baixo risco", EntryGroup::Redemption, Risk::Low),
];

pub fn starting_categories(kind: BookKind) -> Vec<StartingCategory> {
    let of_kind = match kind {
        BookKind::Business => BUSINESS,
        BookKind::Personal => PERSONAL,
    };
    let without_risk = of_kind.iter().flat_map(|(group, names)| {
        names.iter().map(|name| StartingCategory {
            name,
            group: *group,
            risk: None,
            subcategory: (*name == "Pessoas").then_some("Pró-labore"),
        })
    });
    let with_risk = WITH_RISK.map(|(name, group, risk)| StartingCategory {
        name,
        group,
        risk: Some(risk),
        subcategory: None,
    });
    without_risk.chain(with_risk).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn both_kinds_have_every_risk_to_invest_and_to_redeem_and_no_repeated_name() {
        for (kind, count) in [(BookKind::Business, 21), (BookKind::Personal, 15)] {
            let categories = starting_categories(kind);
            assert_eq!(categories.len(), count, "{kind:?}");
            let names: HashSet<String> = categories
                .iter()
                .map(|category| category.name.to_lowercase())
                .collect();
            assert_eq!(names.len(), count, "{kind:?}");
            for group in [EntryGroup::Investment, EntryGroup::Redemption] {
                let risks: Vec<Risk> = categories
                    .iter()
                    .filter(|category| category.group == group)
                    .filter_map(|category| category.risk)
                    .collect();
                assert_eq!(risks, Risk::ALL, "{kind:?} {group:?}");
            }
        }
    }
}
