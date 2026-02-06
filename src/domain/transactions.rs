use rust_decimal::Decimal;
use serde::Deserialize;

use crate::domain::client::ClientID;

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Deserialize)]
pub struct TransactionID(u32);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransactionType {
    Deposit,
    Withdrawal,
    Dispute,
    Resolve,
    Chargeback,
}

#[derive(Debug, Deserialize)]
pub struct Transaction {
    #[serde(rename = "type")]
    _tx_type: TransactionType,
    client: ClientID,
    _tx: TransactionID,
    _amount: Option<Decimal>,
}

impl Transaction {
    pub fn client(&self) -> &ClientID {
        &self.client
    }
}
