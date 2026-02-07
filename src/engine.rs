use std::collections::HashMap;

use crate::{
    adapters::{reader::open_csv, writer::write_stdout},
    domain::{
        client::{Client, ClientID},
        issue::Issue,
        transactions::{Transaction, TransactionID, TxType},
    },
};

#[derive(Debug, Default)]
pub struct Engine {
    clients: HashMap<ClientID, Client>,
    txs: HashMap<TransactionID, Transaction>,
    issues: HashMap<TransactionID, Issue>,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn run(&mut self, path: &str) -> anyhow::Result<()> {
        for (index, row) in open_csv(path)?.enumerate() {
            let tx = row?;
            if let Err(e) = self.apply_tx(tx) {
                // NOTE: +2 equals to row counting starting at 1 and skipping the header row
                eprintln!("{} -> Error processing transaction: {:?}", index + 2, e);
            }
        }

        let clients: Vec<Client> = self.clients.values().cloned().collect();
        write_stdout(&clients)?;
        Ok(())
    }

    fn apply_tx(&mut self, tx: Transaction) -> anyhow::Result<()> {
        let client = self
            .clients
            .entry(tx.client)
            .or_insert_with(|| Client::new(tx.client));

        match tx.tp {
            TxType::Deposit => {
                Self::check_duplicate_tx_id(&self.txs, &tx)?;

                let amount = tx.amount()?;
                client.deposit(amount)?;
            }
            TxType::Withdrawal => {
                Self::check_duplicate_tx_id(&self.txs, &tx)?;

                let amount = tx.amount()?;
                client.withdrawal(amount)?;
            }
            TxType::Dispute => {
                let parent_tx = self.txs.get(&tx.id).ok_or_else(|| {
                    anyhow::anyhow!("Transaction {:?} not found for dispute", tx.id)
                })?;

                Self::check_tx_ownership(&tx, parent_tx, "dispute")?;

                anyhow::ensure!(
                    matches!(parent_tx.tp, TxType::Deposit),
                    "Only deposit transactions can be disputed, got {:?}",
                    parent_tx.tp
                );

                if self.issues.contains_key(&parent_tx.id) {
                    anyhow::bail!("Transaction {:?} is already disputed", parent_tx.id)
                }

                let amount = parent_tx.amount()?;
                client.dispute(amount)?;
                self.issues.insert(parent_tx.id, Issue::new());
            }
            TxType::Resolve => {
                let parent_tx = self.txs.get(&tx.id).ok_or_else(|| {
                    anyhow::anyhow!("Transaction {:?} not found for resolve", tx.id)
                })?;

                Self::check_tx_ownership(&tx, parent_tx, "resolve")?;

                let issue = self.issues.get_mut(&parent_tx.id).ok_or_else(|| {
                    anyhow::anyhow!("No dispute found for transaction {:?}", parent_tx.id)
                })?;

                issue.resolve()?;
                let amount = parent_tx.amount()?;
                client.resolve(amount)?;
            }
            TxType::Chargeback => {
                let parent_tx = self.txs.get(&tx.id).ok_or_else(|| {
                    anyhow::anyhow!("Transaction {:?} not found for chargeback", tx.id)
                })?;

                Self::check_tx_ownership(&tx, parent_tx, "chargeback")?;

                let issue = self.issues.get_mut(&parent_tx.id).ok_or_else(|| {
                    anyhow::anyhow!("No dispute found for transaction {:?}", parent_tx.id)
                })?;

                issue.chargeback()?;
                let amount = parent_tx.amount()?;
                client.chargeback(amount)?;
            }
        }

        if !tx.is_issue() {
            self.txs.entry(tx.id).or_insert(tx);
        }

        Ok(())
    }

    fn check_duplicate_tx_id(
        txs: &HashMap<TransactionID, Transaction>,
        tx: &Transaction,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            !txs.contains_key(&tx.id),
            "Duplicate transaction ID {:?} detected",
            tx.id
        );

        Ok(())
    }

    fn check_tx_ownership(
        tx: &Transaction,
        parent_tx: &Transaction,
        action: &str,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            parent_tx.client == tx.client,
            "Client {:?} cannot {action} transaction {:?} owned by client {:?}",
            tx.client,
            tx.id,
            parent_tx.client
        );

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;

    impl Engine {
        fn client(&self, id: u16) -> &Client {
            self.clients.get(&ClientID(id)).expect("client not found")
        }
    }

    fn tx(tp: &str, client: u16, id: u32, amount: Option<&str>) -> Transaction {
        let amount_str = amount.unwrap_or("");
        let csv = format!(
            "type,client,tx,amount\n{},{},{},{}\n",
            tp, client, id, amount_str
        );
        let mut rdr = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .from_reader(csv.as_bytes());
        rdr.deserialize().next().unwrap().unwrap()
    }

    fn dec(unscaled: i64, scale: u32) -> Decimal {
        Decimal::new(unscaled, scale)
    }

    // --- deposit ---

    #[test]
    fn deposit_increases_available_and_total() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();

        let c = engine.client(1);
        assert_eq!(c.available, dec(100, 1));
        assert_eq!(c.total, dec(100, 1));
        assert_eq!(c.held, Decimal::ZERO);
        assert!(!c.locked);
    }

    #[test]
    fn multiple_deposits_accumulate() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("1.0"))).unwrap();
        engine.apply_tx(tx("deposit", 1, 2, Some("2.0"))).unwrap();

        let c = engine.client(1);
        assert_eq!(c.available, dec(30, 1));
        assert_eq!(c.total, dec(30, 1));
    }

    #[test]
    fn deposits_to_different_clients_tracked_independently() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("5.0"))).unwrap();
        engine.apply_tx(tx("deposit", 2, 2, Some("10.0"))).unwrap();

        assert_eq!(engine.client(1).available, dec(50, 1));
        assert_eq!(engine.client(2).available, dec(100, 1));
    }

    #[test]
    fn deposit_creates_new_client_if_not_exists() {
        let mut engine = Engine::new();
        assert!(engine.clients.is_empty());

        engine.apply_tx(tx("deposit", 42, 1, Some("1.0"))).unwrap();
        assert_eq!(engine.clients.len(), 1);
        assert_eq!(engine.client(42).id, ClientID(42));
    }

    #[test]
    fn deposit_stores_transaction_for_later_reference() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("5.0"))).unwrap();

        assert_eq!(engine.txs.len(), 1);
    }

    #[test]
    fn deposit_with_four_decimal_precision() {
        let mut engine = Engine::new();
        engine
            .apply_tx(tx("deposit", 1, 1, Some("1.2345")))
            .unwrap();

        assert_eq!(engine.client(1).available, dec(12345, 4));
        assert_eq!(engine.client(1).total, dec(12345, 4));
    }

    // --- withdrawal ---

    #[test]
    fn withdrawal_decreases_available_and_total() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine
            .apply_tx(tx("withdrawal", 1, 2, Some("4.0")))
            .unwrap();

        let c = engine.client(1);
        assert_eq!(c.available, dec(60, 1));
        assert_eq!(c.total, dec(60, 1));
    }

    #[test]
    fn withdrawal_exact_balance_succeeds() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("5.0"))).unwrap();
        engine
            .apply_tx(tx("withdrawal", 1, 2, Some("5.0")))
            .unwrap();

        let c = engine.client(1);
        assert_eq!(c.available, Decimal::ZERO);
        assert_eq!(c.total, Decimal::ZERO);
    }

    #[test]
    fn withdrawal_insufficient_funds_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("5.0"))).unwrap();

        let result = engine.apply_tx(tx("withdrawal", 1, 2, Some("10.0")));
        assert!(result.is_err());

        // balances should remain unchanged
        let c = engine.client(1);
        assert_eq!(c.available, dec(50, 1));
        assert_eq!(c.total, dec(50, 1));
    }

    #[test]
    fn withdrawal_from_empty_account_fails() {
        let mut engine = Engine::new();
        // create client with zero balance via deposit then full withdrawal
        engine.apply_tx(tx("deposit", 1, 1, Some("1.0"))).unwrap();
        engine
            .apply_tx(tx("withdrawal", 1, 2, Some("1.0")))
            .unwrap();

        let result = engine.apply_tx(tx("withdrawal", 1, 3, Some("1.0")));
        assert!(result.is_err());
    }

    #[test]
    fn withdrawal_stores_transaction() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine
            .apply_tx(tx("withdrawal", 1, 2, Some("3.0")))
            .unwrap();

        assert_eq!(engine.txs.len(), 2);
    }

    // --- dispute ---

    #[test]
    fn dispute_holds_funds_from_referenced_deposit() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();

        let c = engine.client(1);
        assert_eq!(c.available, Decimal::ZERO);
        assert_eq!(c.held, dec(100, 1));
        assert_eq!(c.total, dec(100, 1));
    }

    #[test]
    fn dispute_total_remains_unchanged() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("50.0"))).unwrap();
        let total_before = engine.client(1).total;

        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        assert_eq!(engine.client(1).total, total_before);
    }

    #[test]
    fn dispute_nonexistent_transaction_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();

        // dispute tx 99 which was never recorded
        let result = engine.apply_tx(tx("dispute", 1, 99, None));
        assert!(result.is_err());
    }

    #[test]
    fn dispute_already_disputed_transaction_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();

        let result = engine.apply_tx(tx("dispute", 1, 1, None));
        assert!(result.is_err());
    }

    #[test]
    fn dispute_does_not_store_as_transaction() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();

        // only the deposit should be stored, not the dispute
        assert_eq!(engine.txs.len(), 1);
    }

    #[test]
    fn dispute_creates_issue_entry() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();

        assert_eq!(engine.issues.len(), 1);
    }

    #[test]
    fn dispute_partial_balance() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("5.0"))).unwrap();
        engine.apply_tx(tx("deposit", 1, 2, Some("10.0"))).unwrap();
        // dispute only the first deposit of 5.0
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();

        let c = engine.client(1);
        assert_eq!(c.available, dec(100, 1)); // 10.0 still available
        assert_eq!(c.held, dec(50, 1)); // 5.0 held
        assert_eq!(c.total, dec(150, 1)); // 15.0 total unchanged
    }

    // --- resolve ---

    #[test]
    fn resolve_releases_held_funds() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("resolve", 1, 1, None)).unwrap();

        let c = engine.client(1);
        assert_eq!(c.available, dec(100, 1));
        assert_eq!(c.held, Decimal::ZERO);
        assert_eq!(c.total, dec(100, 1));
    }

    #[test]
    fn resolve_total_remains_unchanged() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        let total_before = engine.client(1).total;

        engine.apply_tx(tx("resolve", 1, 1, None)).unwrap();
        assert_eq!(engine.client(1).total, total_before);
    }

    #[test]
    fn resolve_nonexistent_transaction_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();

        let result = engine.apply_tx(tx("resolve", 1, 99, None));
        assert!(result.is_err());
    }

    #[test]
    fn resolve_without_prior_dispute_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();

        // resolve without dispute
        let result = engine.apply_tx(tx("resolve", 1, 1, None));
        assert!(result.is_err());
    }

    #[test]
    fn resolve_already_resolved_dispute_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("resolve", 1, 1, None)).unwrap();

        // second resolve should fail
        let result = engine.apply_tx(tx("resolve", 1, 1, None));
        assert!(result.is_err());
    }

    #[test]
    fn resolve_does_not_store_as_transaction() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("resolve", 1, 1, None)).unwrap();

        assert_eq!(engine.txs.len(), 1);
    }

    // --- chargeback ---

    #[test]
    fn chargeback_decreases_held_and_total() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("chargeback", 1, 1, None)).unwrap();

        let c = engine.client(1);
        assert_eq!(c.held, Decimal::ZERO);
        assert_eq!(c.total, Decimal::ZERO);
        assert_eq!(c.available, Decimal::ZERO);
    }

    #[test]
    fn chargeback_locks_account() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("chargeback", 1, 1, None)).unwrap();

        assert!(engine.client(1).locked);
    }

    #[test]
    fn chargeback_nonexistent_transaction_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();

        let result = engine.apply_tx(tx("chargeback", 1, 99, None));
        assert!(result.is_err());
    }

    #[test]
    fn chargeback_without_prior_dispute_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();

        let result = engine.apply_tx(tx("chargeback", 1, 1, None));
        assert!(result.is_err());
    }

    #[test]
    fn chargeback_already_chargedback_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("20.0"))).unwrap();
        engine.apply_tx(tx("deposit", 1, 2, Some("20.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("chargeback", 1, 1, None)).unwrap();

        // account is now locked, second chargeback should fail
        let result = engine.apply_tx(tx("chargeback", 1, 1, None));
        assert!(result.is_err());
    }

    #[test]
    fn chargeback_does_not_store_as_transaction() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("chargeback", 1, 1, None)).unwrap();

        assert_eq!(engine.txs.len(), 1);
    }

    // --- locked account after chargeback ---

    #[test]
    fn deposit_on_locked_account_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("chargeback", 1, 1, None)).unwrap();

        let result = engine.apply_tx(tx("deposit", 1, 2, Some("5.0")));
        assert!(result.is_err());
    }

    #[test]
    fn withdrawal_on_locked_account_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("20.0"))).unwrap();
        engine.apply_tx(tx("deposit", 1, 2, Some("20.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("chargeback", 1, 1, None)).unwrap();

        // client has 20.0 available but account is locked
        let result = engine.apply_tx(tx("withdrawal", 1, 3, Some("5.0")));
        assert!(result.is_err());
    }

    // --- full lifecycle scenarios ---

    #[test]
    fn full_dispute_resolve_lifecycle() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("100.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();

        // mid-dispute: available=0, held=100, total=100
        let c = engine.client(1);
        assert_eq!(c.available, Decimal::ZERO);
        assert_eq!(c.held, dec(1000, 1));
        assert_eq!(c.total, dec(1000, 1));

        engine.apply_tx(tx("resolve", 1, 1, None)).unwrap();

        // post-resolve: available=100, held=0, total=100
        let c = engine.client(1);
        assert_eq!(c.available, dec(1000, 1));
        assert_eq!(c.held, Decimal::ZERO);
        assert_eq!(c.total, dec(1000, 1));
        assert!(!c.locked);
    }

    #[test]
    fn full_dispute_chargeback_lifecycle() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("100.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("chargeback", 1, 1, None)).unwrap();

        let c = engine.client(1);
        assert_eq!(c.available, Decimal::ZERO);
        assert_eq!(c.held, Decimal::ZERO);
        assert_eq!(c.total, Decimal::ZERO);
        assert!(c.locked);
    }

    #[test]
    fn spec_example_deposits_and_withdrawals() {
        // from the PDF specification example
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("1.0"))).unwrap();
        engine.apply_tx(tx("deposit", 2, 2, Some("2.0"))).unwrap();
        engine.apply_tx(tx("deposit", 1, 3, Some("2.0"))).unwrap();
        engine
            .apply_tx(tx("withdrawal", 1, 4, Some("1.5")))
            .unwrap();
        engine
            .apply_tx(tx("withdrawal", 2, 5, Some("3.0")))
            .unwrap_err(); // insufficient funds

        let c1 = engine.client(1);
        assert_eq!(c1.available, dec(15, 1)); // 1.5
        assert_eq!(c1.held, Decimal::ZERO);
        assert_eq!(c1.total, dec(15, 1));
        assert!(!c1.locked);

        let c2 = engine.client(2);
        assert_eq!(c2.available, dec(20, 1)); // 2.0
        assert_eq!(c2.held, Decimal::ZERO);
        assert_eq!(c2.total, dec(20, 1));
        assert!(!c2.locked);
    }

    #[test]
    fn multiple_clients_independent_disputes() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("50.0"))).unwrap();
        engine.apply_tx(tx("deposit", 2, 2, Some("100.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();

        // client 1 has dispute, client 2 is unaffected
        let c1 = engine.client(1);
        assert_eq!(c1.available, Decimal::ZERO);
        assert_eq!(c1.held, dec(500, 1));

        let c2 = engine.client(2);
        assert_eq!(c2.available, dec(1000, 1));
        assert_eq!(c2.held, Decimal::ZERO);
    }

    #[test]
    fn chargeback_preserves_remaining_balance() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("30.0"))).unwrap();
        engine.apply_tx(tx("deposit", 1, 2, Some("70.0"))).unwrap();
        // dispute only the first deposit
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("chargeback", 1, 1, None)).unwrap();

        let c = engine.client(1);
        assert_eq!(c.available, dec(700, 1)); // 70.0 from second deposit
        assert_eq!(c.held, Decimal::ZERO);
        assert_eq!(c.total, dec(700, 1));
        assert!(c.locked);
    }

    #[test]
    fn deposit_then_withdrawal_then_dispute_deposit() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine
            .apply_tx(tx("withdrawal", 1, 2, Some("5.0")))
            .unwrap();
        // dispute the original deposit of 10.0 but only 5.0 available
        let result = engine.apply_tx(tx("dispute", 1, 1, None));

        // should fail: available (5.0) < disputed amount (10.0)
        assert!(result.is_err());
        // balances unchanged after failed dispute
        let c = engine.client(1);
        assert_eq!(c.available, dec(50, 1));
        assert_eq!(c.held, Decimal::ZERO);
    }

    #[test]
    fn duplicate_transaction_id_rejected() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();

        // second deposit with same tx id should be rejected
        let result = engine.apply_tx(tx("deposit", 1, 1, Some("99.0")));
        assert!(result.is_err());

        // balance unchanged — only the first deposit applied
        let c = engine.client(1);
        assert_eq!(c.available, dec(100, 1));
    }

    // --- precision ---

    #[test]
    fn four_decimal_place_precision_maintained() {
        let mut engine = Engine::new();
        engine
            .apply_tx(tx("deposit", 1, 1, Some("1.0001")))
            .unwrap();
        engine
            .apply_tx(tx("deposit", 1, 2, Some("2.9999")))
            .unwrap();

        let c = engine.client(1);
        assert_eq!(c.available, dec(40000, 4)); // 4.0000
        assert_eq!(c.total, dec(40000, 4));
    }

    #[test]
    fn precision_in_dispute_and_resolve() {
        let mut engine = Engine::new();
        engine
            .apply_tx(tx("deposit", 1, 1, Some("3.1415")))
            .unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();

        let c = engine.client(1);
        assert_eq!(c.held, dec(31415, 4));
        assert_eq!(c.available, Decimal::ZERO);

        engine.apply_tx(tx("resolve", 1, 1, None)).unwrap();
        let c = engine.client(1);
        assert_eq!(c.available, dec(31415, 4));
        assert_eq!(c.held, Decimal::ZERO);
    }

    // --- error resilience ---

    #[test]
    fn engine_processes_valid_transactions_despite_earlier_errors() {
        let mut engine = Engine::new();
        // valid deposit
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        // invalid withdrawal (insufficient funds)
        let _ = engine.apply_tx(tx("withdrawal", 1, 2, Some("50.0")));
        // valid deposit after error
        engine.apply_tx(tx("deposit", 1, 3, Some("5.0"))).unwrap();

        let c = engine.client(1);
        assert_eq!(c.available, dec(150, 1)); // 15.0
    }

    #[test]
    fn dispute_on_withdrawal_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("20.0"))).unwrap();
        engine
            .apply_tx(tx("withdrawal", 1, 2, Some("10.0")))
            .unwrap();

        // dispute the withdrawal tx — should fail, only deposits can be disputed
        let result = engine.apply_tx(tx("dispute", 1, 2, None));
        assert!(result.is_err());

        // balances unchanged
        let c = engine.client(1);
        assert_eq!(c.available, dec(100, 1));
        assert_eq!(c.held, Decimal::ZERO);
    }

    // --- cross-client dispute protection ---

    #[test]
    fn dispute_from_different_client_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();

        // client 2 tries to dispute client 1's transaction
        let result = engine.apply_tx(tx("dispute", 2, 1, None));
        assert!(result.is_err());
    }

    #[test]
    fn resolve_from_different_client_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();

        // client 2 tries to resolve client 1's dispute
        let result = engine.apply_tx(tx("resolve", 2, 1, None));
        assert!(result.is_err());
    }

    #[test]
    fn chargeback_from_different_client_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();

        // client 2 tries to chargeback client 1's dispute
        let result = engine.apply_tx(tx("chargeback", 2, 1, None));
        assert!(result.is_err());
    }

    // --- re-dispute protection ---

    #[test]
    fn re_dispute_after_resolve_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("10.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("resolve", 1, 1, None)).unwrap();

        // re-dispute the same transaction — issue still exists in Resolved state
        let result = engine.apply_tx(tx("dispute", 1, 1, None));
        assert!(result.is_err());
    }

    #[test]
    fn re_dispute_after_chargeback_fails() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("20.0"))).unwrap();
        engine.apply_tx(tx("deposit", 1, 2, Some("20.0"))).unwrap();
        engine.apply_tx(tx("dispute", 1, 1, None)).unwrap();
        engine.apply_tx(tx("chargeback", 1, 1, None)).unwrap();

        // re-dispute the same transaction — issue still exists in Chargedback state
        let result = engine.apply_tx(tx("dispute", 1, 1, None));
        assert!(result.is_err());
    }

    // --- duplicate withdrawal ID ---

    #[test]
    fn duplicate_withdrawal_id_rejected() {
        let mut engine = Engine::new();
        engine.apply_tx(tx("deposit", 1, 1, Some("20.0"))).unwrap();
        engine
            .apply_tx(tx("withdrawal", 1, 2, Some("5.0")))
            .unwrap();

        // second withdrawal with same tx id should be rejected
        let result = engine.apply_tx(tx("withdrawal", 1, 2, Some("5.0")));
        assert!(result.is_err());

        // balance reflects only the first withdrawal
        let c = engine.client(1);
        assert_eq!(c.available, dec(150, 1)); // 20.0 - 5.0 = 15.0
    }
}
