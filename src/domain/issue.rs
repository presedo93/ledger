#[derive(Clone, Copy, Debug, Default)]
pub enum Issue {
    #[default]
    Disputed,
    Resolved,
    Chargedback,
}

impl Issue {
    pub fn new() -> Self {
        Self::Disputed
    }

    pub fn resolve(&mut self) -> anyhow::Result<()> {
        match self {
            Self::Disputed => *self = Self::Resolved,
            _ => anyhow::bail!("Can only resolve a disputed issue, current state: {self:?}",),
        };

        Ok(())
    }

    pub fn chargeback(&mut self) -> anyhow::Result<()> {
        match self {
            Self::Disputed => *self = Self::Chargedback,
            _ => anyhow::bail!("Can only chargeback a disputed issue, current state: {self:?}"),
        };

        Ok(())
    }
}
