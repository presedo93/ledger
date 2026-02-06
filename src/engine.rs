use std::collections::HashMap;

use crate::{
    adapters::reader::open_csv,
    domain::{
        client::{Client, ClientID},
        transactions::{Transaction, TransactionID},
    },
};

#[derive(Debug, Default)]
pub struct Engine {
    _clients: HashMap<ClientID, Client>,
    _txs: HashMap<TransactionID, Transaction>,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn run(path: &str) -> anyhow::Result<()> {
        for row in open_csv(path)? {
            let row = row?;
            println!("{:?}", row);
        }

        Ok(())
    }
}
