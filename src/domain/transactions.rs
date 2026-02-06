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
            self.amount.ok_or_else(|| {
                anyhow::anyhow!("Deposit and Withdrawal transactions must have an amount")
            })
        } else {
            anyhow::bail!("Dispute, Resolve, and Chargeback transactions must not have an amount")
        }
    }
}
