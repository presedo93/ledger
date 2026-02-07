use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Deserialize, Serialize)]
pub struct ClientID(pub u16);

#[derive(Clone, Debug, Serialize)]
pub struct Client {
    #[serde(rename = "client")]
    pub id: ClientID,
    pub available: Decimal,
    pub held: Decimal,
    pub total: Decimal,
    pub locked: bool,
}

impl Client {
    pub fn new(id: ClientID) -> Self {
        Self {
            id,
            available: Decimal::ZERO,
            held: Decimal::ZERO,
            total: Decimal::ZERO,
            locked: false,
        }
    }

    fn check_locked(&self, name: &str) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.locked,
            "Client {} is locked, cannot process {name}",
            self.id.0
        );

        Ok(())
    }

    pub fn deposit(&mut self, amount: Decimal) -> anyhow::Result<()> {
        self.check_locked("deposit")?;

        self.available += amount;
        self.total += amount;

        Ok(())
    }

    pub fn withdrawal(&mut self, amount: Decimal) -> anyhow::Result<()> {
        self.check_locked("withdrawal")?;

        anyhow::ensure!(
            self.available >= amount,
            "Client {} Can't withdrawal: {} (avail) < {amount}",
            self.id.0,
            self.available
        );

        self.available -= amount;
        self.total -= amount;

        Ok(())
    }

    pub fn dispute(&mut self, amount: Decimal) -> anyhow::Result<()> {
        self.check_locked("dispute")?;

        anyhow::ensure!(
            self.available >= amount,
            "Client {} Can't dispute: {} (avail) < {amount}",
            self.id.0,
            self.available
        );

        self.available -= amount;
        self.held += amount;

        Ok(())
    }

    pub fn resolve(&mut self, amount: Decimal) -> anyhow::Result<()> {
        self.check_locked("resolve")?;

        anyhow::ensure!(
            self.held >= amount,
            "Client {} Can't resolve: {} (held) < {amount}",
            self.id.0,
            self.held
        );

        self.held -= amount;
        self.available += amount;

        Ok(())
    }

    pub fn chargeback(&mut self, amount: Decimal) -> anyhow::Result<()> {
        self.check_locked("chargeback")?;

        anyhow::ensure!(
            self.held >= amount,
            "Client {} Can't chargeback: {} (held) < {amount}",
            self.id.0,
            self.held
        );

        self.held -= amount;
        self.total -= amount;
        self.locked = true;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> Client {
        Client::new(ClientID(1))
    }

    fn dec(unscaled: i64, scale: u32) -> Decimal {
        Decimal::new(unscaled, scale)
    }

    // --- new ---

    #[test]
    fn new_client_has_zero_balances_and_is_unlocked() {
        let c = client();
        assert_eq!(c.id, ClientID(1));
        assert_eq!(c.available, Decimal::ZERO);
        assert_eq!(c.held, Decimal::ZERO);
        assert_eq!(c.total, Decimal::ZERO);
        assert!(!c.locked);
    }

    // --- deposit ---

    #[test]
    fn deposit_increases_available_and_total() {
        let mut c = client();
        c.deposit(dec(105, 1)).unwrap();
        assert_eq!(c.available, dec(105, 1));
        assert_eq!(c.total, dec(105, 1));
        assert_eq!(c.held, Decimal::ZERO);
    }

    #[test]
    fn multiple_deposits_accumulate() {
        let mut c = client();
        c.deposit(dec(5, 0)).unwrap();
        c.deposit(dec(325, 2)).unwrap();
        assert_eq!(c.available, dec(825, 2));
        assert_eq!(c.total, dec(825, 2));
    }

    #[test]
    fn deposit_on_locked_account_fails() {
        let mut c = client();
        c.locked = true;
        let err = c.deposit(dec(1, 0)).unwrap_err();
        assert!(err.to_string().contains("locked"));
    }

    // --- withdrawal ---

    #[test]
    fn withdrawal_decreases_available_and_total() {
        let mut c = client();
        c.deposit(dec(20, 0)).unwrap();
        c.withdrawal(dec(7, 0)).unwrap();
        assert_eq!(c.available, dec(13, 0));
        assert_eq!(c.total, dec(13, 0));
    }

    #[test]
    fn withdrawal_exact_balance_succeeds() {
        let mut c = client();
        c.deposit(dec(10, 0)).unwrap();
        c.withdrawal(dec(10, 0)).unwrap();
        assert_eq!(c.available, Decimal::ZERO);
        assert_eq!(c.total, Decimal::ZERO);
    }

    #[test]
    fn withdrawal_insufficient_funds_fails() {
        let mut c = client();
        c.deposit(dec(5, 0)).unwrap();
        let err = c.withdrawal(dec(10, 0)).unwrap_err();
        assert!(err.to_string().contains("Can't withdrawal"));
    }

    #[test]
    fn withdrawal_on_locked_account_fails() {
        let mut c = client();
        c.deposit(dec(100, 0)).unwrap();
        c.locked = true;
        let err = c.withdrawal(dec(1, 0)).unwrap_err();
        assert!(err.to_string().contains("locked"));
    }

    // --- dispute ---

    #[test]
    fn dispute_moves_funds_from_available_to_held() {
        let mut c = client();
        c.deposit(dec(50, 0)).unwrap();
        c.dispute(dec(20, 0)).unwrap();
        assert_eq!(c.available, dec(30, 0));
        assert_eq!(c.held, dec(20, 0));
        assert_eq!(c.total, dec(50, 0));
    }

    #[test]
    fn dispute_insufficient_available_fails() {
        let mut c = client();
        c.deposit(dec(5, 0)).unwrap();
        let err = c.dispute(dec(10, 0)).unwrap_err();
        assert!(err.to_string().contains("Can't dispute"));
    }

    #[test]
    fn dispute_on_locked_account_fails() {
        let mut c = client();
        c.deposit(dec(50, 0)).unwrap();
        c.locked = true;
        let err = c.dispute(dec(10, 0)).unwrap_err();
        assert!(err.to_string().contains("locked"));
    }

    // --- resolve ---

    #[test]
    fn resolve_moves_funds_from_held_to_available() {
        let mut c = client();
        c.deposit(dec(50, 0)).unwrap();
        c.dispute(dec(20, 0)).unwrap();
        c.resolve(dec(20, 0)).unwrap();
        assert_eq!(c.available, dec(50, 0));
        assert_eq!(c.held, Decimal::ZERO);
        assert_eq!(c.total, dec(50, 0));
    }

    #[test]
    fn resolve_partial_held_amount() {
        let mut c = client();
        c.deposit(dec(50, 0)).unwrap();
        c.dispute(dec(30, 0)).unwrap();
        c.resolve(dec(10, 0)).unwrap();
        assert_eq!(c.available, dec(30, 0));
        assert_eq!(c.held, dec(20, 0));
        assert_eq!(c.total, dec(50, 0));
    }

    #[test]
    fn resolve_insufficient_held_fails() {
        let mut c = client();
        c.deposit(dec(10, 0)).unwrap();
        c.dispute(dec(5, 0)).unwrap();
        let err = c.resolve(dec(10, 0)).unwrap_err();
        assert!(err.to_string().contains("Can't resolve"));
    }

    #[test]
    fn resolve_on_locked_account_fails() {
        let mut c = client();
        c.deposit(dec(50, 0)).unwrap();
        c.dispute(dec(20, 0)).unwrap();
        c.locked = true;
        let err = c.resolve(dec(10, 0)).unwrap_err();
        assert!(err.to_string().contains("locked"));
    }

    // --- chargeback ---

    #[test]
    fn chargeback_removes_held_reduces_total_and_locks() {
        let mut c = client();
        c.deposit(dec(100, 0)).unwrap();
        c.dispute(dec(40, 0)).unwrap();
        c.chargeback(dec(40, 0)).unwrap();
        assert_eq!(c.available, dec(60, 0));
        assert_eq!(c.held, Decimal::ZERO);
        assert_eq!(c.total, dec(60, 0));
        assert!(c.locked);
    }

    #[test]
    fn chargeback_insufficient_held_fails() {
        let mut c = client();
        c.deposit(dec(10, 0)).unwrap();
        c.dispute(dec(5, 0)).unwrap();
        let err = c.chargeback(dec(10, 0)).unwrap_err();
        assert!(err.to_string().contains("Can't chargeback"));
        assert!(!c.locked);
    }

    #[test]
    fn chargeback_on_locked_account_fails() {
        let mut c = client();
        c.deposit(dec(100, 0)).unwrap();
        c.dispute(dec(50, 0)).unwrap();
        c.locked = true;
        let err = c.chargeback(dec(50, 0)).unwrap_err();
        assert!(err.to_string().contains("locked"));
    }

    // --- edge cases ---

    #[test]
    fn all_operations_rejected_after_chargeback_locks_account() {
        let mut c = client();
        c.deposit(dec(100, 0)).unwrap();
        c.dispute(dec(30, 0)).unwrap();
        c.chargeback(dec(30, 0)).unwrap();
        assert!(c.locked);

        assert!(c.deposit(dec(1, 0)).is_err());
        assert!(c.withdrawal(dec(1, 0)).is_err());
        assert!(c.dispute(dec(1, 0)).is_err());
        assert!(c.resolve(dec(1, 0)).is_err());
        assert!(c.chargeback(dec(1, 0)).is_err());
    }

    #[test]
    fn deposit_zero_amount() {
        let mut c = client();
        c.deposit(dec(0, 0)).unwrap();
        assert_eq!(c.available, Decimal::ZERO);
        assert_eq!(c.total, Decimal::ZERO);
    }

    #[test]
    fn withdrawal_zero_from_zero_balance() {
        let mut c = client();
        c.withdrawal(dec(0, 0)).unwrap();
        assert_eq!(c.available, Decimal::ZERO);
    }

    #[test]
    fn high_precision_amounts() {
        let mut c = client();
        c.deposit(Decimal::new(100000001, 8)).unwrap();
        c.deposit(Decimal::new(299999999, 8)).unwrap();
        assert_eq!(c.available, Decimal::new(400000000, 8));
        assert_eq!(c.total, Decimal::new(400000000, 8));
    }

    #[test]
    fn dispute_then_resolve_then_dispute_again() {
        let mut c = client();
        c.deposit(dec(100, 0)).unwrap();
        c.dispute(dec(40, 0)).unwrap();
        c.resolve(dec(40, 0)).unwrap();
        c.dispute(dec(60, 0)).unwrap();
        assert_eq!(c.available, dec(40, 0));
        assert_eq!(c.held, dec(60, 0));
        assert_eq!(c.total, dec(100, 0));
    }

    #[test]
    fn multiple_disputes_accumulate_held() {
        let mut c = client();
        c.deposit(dec(100, 0)).unwrap();
        c.dispute(dec(20, 0)).unwrap();
        c.dispute(dec(30, 0)).unwrap();
        assert_eq!(c.available, dec(50, 0));
        assert_eq!(c.held, dec(50, 0));
        assert_eq!(c.total, dec(100, 0));
    }

    #[test]
    fn dispute_entire_available_balance() {
        let mut c = client();
        c.deposit(dec(50, 0)).unwrap();
        c.dispute(dec(50, 0)).unwrap();
        assert_eq!(c.available, Decimal::ZERO);
        assert_eq!(c.held, dec(50, 0));
        assert_eq!(c.total, dec(50, 0));
    }

    #[test]
    fn chargeback_partial_held() {
        let mut c = client();
        c.deposit(dec(100, 0)).unwrap();
        c.dispute(dec(60, 0)).unwrap();
        c.chargeback(dec(30, 0)).unwrap();
        assert_eq!(c.available, dec(40, 0));
        assert_eq!(c.held, dec(30, 0));
        assert_eq!(c.total, dec(70, 0));
        assert!(c.locked);
    }
}
