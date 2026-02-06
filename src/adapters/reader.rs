use crate::domain::transactions::Transaction;

pub fn open_csv(path: &str) -> anyhow::Result<impl Iterator<Item = anyhow::Result<Transaction>>> {
    let rdr = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_path(path)?;

    Ok(rdr
        .into_deserialize()
        .map(|r| r.map_err(anyhow::Error::from)))
}
