use crate::domain::client::Client;

pub fn write_stdout(clients: &[Client]) -> anyhow::Result<()> {
    let mut wtr = csv::WriterBuilder::new()
        .has_headers(true)
        .from_writer(std::io::stdout());

    for client in clients {
        wtr.serialize(client)?;
    }

    wtr.flush()?;
    Ok(())
}
