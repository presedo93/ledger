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
        for row in open_csv(path)? {
            let tx = row?;
            if let Err(e) = self.apply_tx(tx) {
                eprintln!("Error processing transaction: {:?}", e);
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
                let amount = tx.amount()?;
                client.deposit(amount)?;
            }
            TxType::Withdrawal => {
                let amount = tx.amount()?;
                client.withdrawal(amount)?;
            }
            TxType::Dispute => {
                let parent_tx = self.txs.get(&tx.id).ok_or_else(|| {
                    anyhow::anyhow!("Transaction {:?} not found for resolve", tx.id)
                })?;

                if self.issues.insert(parent_tx.id, Issue::new()).is_some() {
                    anyhow::bail!("Transaction {:?} is already disputed", parent_tx.id)
                }

                let amount = parent_tx.amount()?;
                client.dispute(amount)?;
            }
            TxType::Resolve => {
                let parent_tx = self.txs.get(&tx.id).ok_or_else(|| {
                    anyhow::anyhow!("Transaction {:?} not found for resolve", tx.id)
                })?;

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
}
