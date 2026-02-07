use rust_decimal::Decimal;
use serde::Deserialize;

use crate::domain::client::ClientID;

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Deserialize)]
pub struct TransactionID(u32);

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TxType {
    Deposit,
    Withdrawal,
    Dispute,
    Resolve,
    Chargeback,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Transaction {
    #[serde(rename = "type")]
    pub tp: TxType,
    pub client: ClientID,
    #[serde(rename = "tx")]
    pub id: TransactionID,
    pub amount: Option<Decimal>,
}

impl Transaction {
    pub fn client(&self) -> &ClientID {
        &self.client
    }

    pub fn is_issue(&self) -> bool {
        matches!(
            self.tp,
            TxType::Dispute | TxType::Resolve | TxType::Chargeback
        )
    }

    pub fn amount(&self) -> anyhow::Result<Decimal> {
        if matches!(self.tp, TxType::Deposit | TxType::Withdrawal) {
            let value = self.amount.ok_or_else(|| {
                anyhow::anyhow!("Deposit and Withdrawal transactions must have an amount")
            })?;

            anyhow::ensure!(
                value > Decimal::ZERO,
                "Transaction amount must be positive, got {value}"
            );

            Ok(value)
        } else {
            anyhow::bail!("Dispute, Resolve, and Chargeback transactions must not have an amount")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deposit_tx(amount: Option<Decimal>) -> Transaction {
        Transaction {
            tp: TxType::Deposit,
            client: ClientID(1),
            id: TransactionID(100),
            amount,
        }
    }

    fn withdrawal_tx(amount: Option<Decimal>) -> Transaction {
        Transaction {
            tp: TxType::Withdrawal,
            client: ClientID(2),
            id: TransactionID(200),
            amount,
        }
    }

    fn dispute_tx() -> Transaction {
        Transaction {
            tp: TxType::Dispute,
            client: ClientID(1),
            id: TransactionID(100),
            amount: None,
        }
    }

    fn resolve_tx() -> Transaction {
        Transaction {
            tp: TxType::Resolve,
            client: ClientID(1),
            id: TransactionID(100),
            amount: None,
        }
    }

    fn chargeback_tx() -> Transaction {
        Transaction {
            tp: TxType::Chargeback,
            client: ClientID(1),
            id: TransactionID(100),
            amount: None,
        }
    }

    // --- client() ---

    #[test]
    fn client_returns_correct_id() {
        let tx = deposit_tx(Some(Decimal::new(10, 0)));
        assert_eq!(*tx.client(), ClientID(1));
    }

    // --- is_issue() ---

    #[test]
    fn deposit_is_not_issue() {
        assert!(!deposit_tx(Some(Decimal::new(10, 0))).is_issue());
    }

    #[test]
    fn withdrawal_is_not_issue() {
        assert!(!withdrawal_tx(Some(Decimal::new(5, 0))).is_issue());
    }

    #[test]
    fn dispute_is_issue() {
        assert!(dispute_tx().is_issue());
    }

    #[test]
    fn resolve_is_issue() {
        assert!(resolve_tx().is_issue());
    }

    #[test]
    fn chargeback_is_issue() {
        assert!(chargeback_tx().is_issue());
    }

    // --- amount() ---

    #[test]
    fn deposit_amount_returns_value() {
        let tx = deposit_tx(Some(Decimal::new(150, 1)));
        assert_eq!(tx.amount().unwrap(), Decimal::new(150, 1));
    }

    #[test]
    fn withdrawal_amount_returns_value() {
        let tx = withdrawal_tx(Some(Decimal::new(75, 2)));
        assert_eq!(tx.amount().unwrap(), Decimal::new(75, 2));
    }

    #[test]
    fn deposit_without_amount_fails() {
        let tx = deposit_tx(None);
        let err = tx.amount().unwrap_err();
        assert!(err.to_string().contains("must have an amount"));
    }

    #[test]
    fn withdrawal_without_amount_fails() {
        let tx = withdrawal_tx(None);
        let err = tx.amount().unwrap_err();
        assert!(err.to_string().contains("must have an amount"));
    }

    #[test]
    fn dispute_amount_fails() {
        let err = dispute_tx().amount().unwrap_err();
        assert!(err.to_string().contains("must not have an amount"));
    }

    #[test]
    fn resolve_amount_fails() {
        let err = resolve_tx().amount().unwrap_err();
        assert!(err.to_string().contains("must not have an amount"));
    }

    #[test]
    fn chargeback_amount_fails() {
        let err = chargeback_tx().amount().unwrap_err();
        assert!(err.to_string().contains("must not have an amount"));
    }

    #[test]
    fn deposit_negative_amount_fails() {
        let tx = deposit_tx(Some(Decimal::new(-10, 0)));
        let err = tx.amount().unwrap_err();
        assert!(err.to_string().contains("must be positive"));
    }

    #[test]
    fn withdrawal_negative_amount_fails() {
        let tx = withdrawal_tx(Some(Decimal::new(-5, 0)));
        let err = tx.amount().unwrap_err();
        assert!(err.to_string().contains("must be positive"));
    }

    #[test]
    fn deposit_zero_amount_fails() {
        let tx = deposit_tx(Some(Decimal::ZERO));
        let err = tx.amount().unwrap_err();
        assert!(err.to_string().contains("must be positive"));
    }

    // --- deserialization ---

    #[test]
    fn deserialize_deposit_from_csv() {
        let data = "type,client,tx,amount\ndeposit,1,1,10.5\n";
        let mut rdr = csv::Reader::from_reader(data.as_bytes());
        let tx: Transaction = rdr.deserialize().next().unwrap().unwrap();
        assert!(matches!(tx.tp, TxType::Deposit));
        assert_eq!(tx.client, ClientID(1));
        assert_eq!(tx.id, TransactionID(1));
        assert_eq!(tx.amount, Some(Decimal::new(105, 1)));
    }

    #[test]
    fn deserialize_withdrawal_from_csv() {
        let data = "type,client,tx,amount\nwithdrawal,2,5,3.0\n";
        let mut rdr = csv::Reader::from_reader(data.as_bytes());
        let tx: Transaction = rdr.deserialize().next().unwrap().unwrap();
        assert!(matches!(tx.tp, TxType::Withdrawal));
        assert_eq!(tx.client, ClientID(2));
        assert_eq!(tx.id, TransactionID(5));
        assert_eq!(tx.amount, Some(Decimal::new(30, 1)));
    }

    #[test]
    fn deserialize_dispute_without_amount_from_csv() {
        let data = "type,client,tx,amount\ndispute,1,1,\n";
        let mut rdr = csv::Reader::from_reader(data.as_bytes());
        let tx: Transaction = rdr.deserialize().next().unwrap().unwrap();
        assert!(matches!(tx.tp, TxType::Dispute));
        assert_eq!(tx.amount, None);
    }

    #[test]
    fn deserialize_resolve_from_csv() {
        let data = "type,client,tx,amount\nresolve,1,1,\n";
        let mut rdr = csv::Reader::from_reader(data.as_bytes());
        let tx: Transaction = rdr.deserialize().next().unwrap().unwrap();
        assert!(matches!(tx.tp, TxType::Resolve));
    }

    #[test]
    fn deserialize_chargeback_from_csv() {
        let data = "type,client,tx,amount\nchargeback,1,1,\n";
        let mut rdr = csv::Reader::from_reader(data.as_bytes());
        let tx: Transaction = rdr.deserialize().next().unwrap().unwrap();
        assert!(matches!(tx.tp, TxType::Chargeback));
    }

    #[test]
    fn deserialize_with_whitespace_in_headers() {
        let data = "type, client, tx, amount\ndeposit, 1, 1, 10.0\n";
        let mut rdr = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .from_reader(data.as_bytes());
        let tx: Transaction = rdr.deserialize().next().unwrap().unwrap();
        assert!(matches!(tx.tp, TxType::Deposit));
        assert_eq!(tx.client, ClientID(1));
    }

    #[test]
    fn deserialize_invalid_type_fails() {
        let data = "type,client,tx,amount\ninvalid,1,1,10.0\n";
        let mut rdr = csv::Reader::from_reader(data.as_bytes());
        let result: Result<Transaction, _> = rdr.deserialize().next().unwrap();
        assert!(result.is_err());
    }

    // --- TransactionID equality ---

    #[test]
    fn transaction_ids_are_equal_when_same_value() {
        assert_eq!(TransactionID(42), TransactionID(42));
    }

    #[test]
    fn transaction_ids_differ_when_different_value() {
        assert_ne!(TransactionID(1), TransactionID(2));
    }
}
