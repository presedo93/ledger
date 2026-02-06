use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Deserialize, Serialize)]
pub struct ClientID(pub u16);

#[derive(Clone, Debug, Serialize)]
pub struct Client {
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
        if self.locked {
            let id = self.id.0;
            anyhow::bail!("Account {id} is locked, cannot process {name}")
        }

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

        if self.available < amount {
            anyhow::bail!("Can't withdrawal: {} (aval) < {}", self.available, amount)
        }

        self.available -= amount;
        self.total -= amount;

        Ok(())
    }

    pub fn dispute(&mut self, amount: Decimal) -> anyhow::Result<()> {
        self.check_locked("dispute")?;

        if self.available < amount {
            anyhow::bail!("Can't dispute: {} (aval) < {}", self.available, amount)
        }

        self.available -= amount;
        self.held += amount;

        Ok(())
    }

    pub fn resolve(&mut self, amount: Decimal) -> anyhow::Result<()> {
        self.check_locked("resolve")?;

        if self.held < amount {
            anyhow::bail!("Can't resolve: {} (held) < {}", self.held, amount)
        }

        self.held -= amount;
        self.available += amount;

        Ok(())
    }

    pub fn chargeback(&mut self, amount: Decimal) -> anyhow::Result<()> {
        self.check_locked("chargeback")?;

        if self.held < amount {
            anyhow::bail!("Can't chargeback: {} (held) < {}", self.held, amount)
        }

        self.held -= amount;
        self.total -= amount;
        self.locked = true;

        Ok(())
    }
}
