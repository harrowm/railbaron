//! A railway company's money: what it may borrow, repay and charge for carriage.

use crate::num::Money;
use crate::world::{Company, CompanyId, Game, Reject};

/// Lowest freight tariff, basis points.
pub const TARIFF_MIN_BP: i64 = 5_000;
/// Highest freight tariff, basis points.
pub const TARIFF_MAX_BP: i64 = 15_000;

impl Game {
    fn company_mut(&mut self, c: CompanyId) -> Result<&mut Company, Reject> {
        self.w
            .companies
            .get_mut(c as usize)
            .ok_or(Reject::BadCompany)
    }

    /// Takes money that is owed whether or not the company has it (running costs, fuel, upkeep).
    pub(crate) fn charge(&mut self, c: CompanyId, amount: Money) {
        if let Ok(co) = self.company_mut(c) {
            co.cash = co.cash.saturating_sub(amount);
            co.spend_year = co.spend_year.saturating_add(amount);
        }
    }

    /// Pays for something the company chooses to buy.
    pub(crate) fn spend(&mut self, c: CompanyId, amount: Money) -> Result<(), Reject> {
        let co = self.company_mut(c)?;
        if amount < 0 || co.cash < amount {
            return Err(Reject::CannotAfford);
        }
        co.cash -= amount;
        co.spend_year = co.spend_year.saturating_add(amount);
        Ok(())
    }

    pub(crate) fn earn(&mut self, c: CompanyId, amount: Money) {
        if let Ok(co) = self.company_mut(c) {
            co.cash = co.cash.saturating_add(amount);
            co.income_year = co.income_year.saturating_add(amount);
        }
    }

    pub(crate) fn cmd_take_loan(&mut self, c: CompanyId, amount: Money) -> Result<(), Reject> {
        let max = self.defs.rules.max_loan;
        let co = self.company_mut(c)?;
        if amount <= 0 || co.loan.saturating_add(amount) > max {
            return Err(Reject::BadAmount);
        }
        co.loan += amount;
        co.cash = co.cash.saturating_add(amount);
        Ok(())
    }

    pub(crate) fn cmd_repay_loan(&mut self, c: CompanyId, amount: Money) -> Result<(), Reject> {
        let co = self.company_mut(c)?;
        if amount <= 0 || amount > co.loan {
            return Err(Reject::BadAmount);
        }
        if amount > co.cash {
            return Err(Reject::CannotAfford);
        }
        co.loan -= amount;
        co.cash -= amount;
        Ok(())
    }

    pub(crate) fn cmd_set_tariff(&mut self, c: CompanyId, bp: i64) -> Result<(), Reject> {
        if !(TARIFF_MIN_BP..=TARIFF_MAX_BP).contains(&bp) {
            return Err(Reject::BadAmount);
        }
        self.company_mut(c)?.tariff_bp = bp;
        Ok(())
    }
}
