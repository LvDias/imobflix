use crate::enterprise::value_objects::Risk;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RiskTotal {
    pub risk: Risk,
    pub invested: i64,
    pub redeemed: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetWorth {
    pub assets: i64,
    pub investments: i64,
    pub loans: i64,
    pub card_debts: i64,
}

impl NetWorth {
    pub fn new(assets: i64, risks: &[RiskTotal], loans: i64, card_debts: i64) -> Self {
        let investments = risks
            .iter()
            .map(|total| (total.invested - total.redeemed).max(0))
            .sum();
        Self {
            assets,
            investments,
            loans,
            card_debts,
        }
    }

    pub fn total(&self) -> i64 {
        self.assets + self.investments - self.loans - self.card_debts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_excess_redeemed_from_one_risk_never_lowers_another() {
        let risk = |risk, invested, redeemed| RiskTotal {
            risk,
            invested,
            redeemed,
        };
        let risks = [
            risk(Risk::High, 100_000, 130_000),
            risk(Risk::Medium, 0, 5_000),
            risk(Risk::Low, 200_000, 50_000),
        ];
        let worth = NetWorth::new(10_000, &risks, 300_000, 40_000);
        assert_eq!(worth.investments, 150_000);
        assert_eq!(worth.total(), -180_000);
    }
}
