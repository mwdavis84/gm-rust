fn main() -> Result<(), String> {
    let runtime = tokio::runtime::Runtime::new().map_err(|_| "Runtime unavailable")?;
    runtime.block_on(async { groupme_service::connect().await?.profile().await })?;
    println!("OAuth succeeded. GroupMe accepted the token at GET /v3/users/me.");
    Ok(())
}
